//! The MCP tools: how one is registered, listed and called. The handlers are grouped by topic in the modules below.
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};

use pixelator_engine::AppError;
use serde::Serialize;
use serde_json::{Value, json};

use crate::contracts::{self, Input};
use crate::errors::{for_client, internal};
use crate::lock;
use crate::schema::Schema;
use crate::store::Store;
use crate::tool_text as text;

mod assets;
pub mod export;
pub mod inspect;
mod runs;

/// What a tool needs besides its input.
pub struct ToolContext<'a> {
    pub store: &'a Mutex<Store>,
    pub export_dir: PathBuf,
    /// Where the service serves downloads; None without one.
    pub base_url: Option<&'a str>,
}

impl ToolContext<'_> {
    /// The store, locked until the end of the statement or of the variable that holds it. Images and files are made
    /// after releasing it, because every other request waits for it.
    fn store(&self) -> MutexGuard<'_, Store> {
        lock(self.store)
    }
}

/// What calling a tool changes, for clients that repeat calls or ask before some of them.
#[derive(Clone, Copy, PartialEq)]
enum Effect {
    Read,
    Write,
    /// A write whose repetition with the same arguments changes nothing more, thanks to a requestId or its target state.
    Repeatable,
    /// Repeatable, but files of the same name are replaced.
    Overwrite,
}

type Run = Box<dyn Fn(&ToolContext, &Value) -> Result<Value, AppError> + Send + Sync>;

struct Tool {
    name: &'static str,
    description: &'static str,
    schema: &'static Schema,
    effect: Effect,
    /// Checks the arguments, runs the handler and answers the result as clients see it.
    run: Run,
}

/// A tool that answers JSON, once and as text, which every client passes on. No tool lists an output schema, so a second
/// copy as structuredContent would tell nothing new, and some clients hand both to the model.
fn tool<I: Input + 'static, O: Serialize + 'static>(
    name: &'static str,
    description: &'static str,
    effect: Effect,
    handler: fn(&ToolContext, I) -> Result<O, AppError>,
) -> Tool {
    let run = move |context: &ToolContext, arguments: &Value| {
        let output = handler(context, contracts::parse(arguments)?)?;
        let output = serde_json::to_value(output).map_err(internal)?;
        Ok(json!({ "content": [text_content(&output)] }))
    };
    Tool {
        name,
        description,
        schema: I::schema(),
        effect,
        run: Box::new(run),
    }
}

/// PNG images with a JSON summary.
pub struct Images {
    pub pngs: Vec<Vec<u8>>,
    pub summary: Value,
}

/// A tool that answers images, or JSON alone when there is none to show.
fn image_tool<I: Input + 'static>(
    name: &'static str,
    description: &'static str,
    effect: Effect,
    handler: fn(&ToolContext, I) -> Result<Images, AppError>,
) -> Tool {
    let run = move |context: &ToolContext, arguments: &Value| {
        use base64::Engine as _;
        use base64::engine::general_purpose::STANDARD;
        let Images { pngs, summary } = handler(context, contracts::parse(arguments)?)?;
        let mut content: Vec<Value> = pngs
            .iter()
            .map(|png| {
                json!({ "type": "image", "data": STANDARD.encode(png), "mimeType": "image/png" })
            })
            .collect();
        content.push(text_content(&summary));
        Ok(json!({ "content": content }))
    };
    Tool {
        name,
        description,
        schema: I::schema(),
        effect,
        run: Box::new(run),
    }
}

fn text_content(value: &Value) -> Value {
    json!({ "type": "text", "text": value.to_string() })
}

static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    use Effect::*;
    vec![
        tool("get_workflow", text::GET_WORKFLOW, Read, runs::get_workflow),
        tool(
            "list_projects",
            text::LIST_PROJECTS,
            Read,
            assets::list_projects,
        ),
        tool(
            "create_project",
            text::CREATE_PROJECT,
            Write,
            |context, input| context.store().create_project(input),
        ),
        tool(
            "update_project",
            text::UPDATE_PROJECT,
            Repeatable,
            assets::update_project,
        ),
        tool("find_assets", text::FIND_ASSETS, Read, assets::find_assets),
        tool(
            "update_asset",
            text::UPDATE_ASSET,
            Repeatable,
            assets::update_asset,
        ),
        tool("import_png", text::IMPORT_PNG, Write, assets::import_png),
        tool(
            "create_asset",
            text::CREATE_ASSET,
            Write,
            assets::create_asset,
        ),
        tool("get_asset", text::GET_ASSET, Read, assets::get_asset),
        image_tool(
            "apply_operations",
            text::APPLY_OPERATIONS,
            Repeatable,
            assets::apply_operations,
        ),
        tool("read_pixels", text::READ_PIXELS, Read, assets::read_pixels),
        image_tool(
            "inspect_asset",
            text::INSPECT_ASSET,
            Repeatable,
            inspect::inspect_asset,
        ),
        image_tool(
            "inspect_assets",
            text::INSPECT_ASSETS,
            Read,
            inspect::inspect_assets,
        ),
        tool(
            "validate_asset",
            text::VALIDATE_ASSET,
            Read,
            assets::validate_asset,
        ),
        tool(
            "list_revisions",
            text::LIST_REVISIONS,
            Read,
            assets::list_revisions,
        ),
        tool(
            "restore_revision",
            text::RESTORE_REVISION,
            Repeatable,
            assets::restore_revision,
        ),
        tool(
            "create_variant",
            text::CREATE_VARIANT,
            Write,
            assets::create_variant,
        ),
        tool(
            "export_asset",
            text::EXPORT_ASSET,
            Overwrite,
            export::export_asset,
        ),
        tool("start_run", text::START_RUN, Write, runs::start_run),
        tool("get_run", text::GET_RUN, Read, runs::get_run),
        tool("list_runs", text::LIST_RUNS, Read, runs::list_runs),
        tool("resume_run", text::RESUME_RUN, Write, runs::resume_run),
        tool(
            "record_review",
            text::RECORD_REVIEW,
            Write,
            runs::record_review,
        ),
        tool("finish_run", text::FINISH_RUN, Write, runs::finish_run),
        tool("cancel_run", text::CANCEL_RUN, Write, runs::cancel_run),
    ]
});

/// The answer to tools/list.
pub fn tool_list() -> Value {
    let tools = TOOLS
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": tool.schema.json_schema(),
                "annotations": {
                    "readOnlyHint": tool.effect == Effect::Read,
                    "destructiveHint": tool.effect == Effect::Overwrite,
                    "idempotentHint": tool.effect != Effect::Write,
                    "openWorldHint": false,
                },
            })
        })
        .collect::<Vec<_>>();
    json!({ "tools": tools })
}

/// The result of tools/call, which a failed tool answers too; None for an unknown tool.
pub fn call_tool(context: &ToolContext, name: &str, arguments: &Value) -> Option<Value> {
    let tool = TOOLS.iter().find(|tool| tool.name == name)?;
    Some((tool.run)(context, arguments).unwrap_or_else(error_result))
}

fn error_result(error: AppError) -> Value {
    let error = for_client(error);
    let mut out = json!({ "code": error.code, "message": error.message, "status": error.status });
    if let Some(index) = error.operation_index {
        out["operationIndex"] = json!(index);
    }
    json!({ "isError": true, "content": [text_content(&json!({ "error": out }))] })
}
