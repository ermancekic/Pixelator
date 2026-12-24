//! The requests that change projects, assets, revisions and runs, as the store takes them.
use pixelator_engine::operations::Operation;
use pixelator_engine::rules::{MAX_FRAMES, MAX_LAYERS, MAX_OPERATIONS, MAX_TAGS};
use pixelator_engine::types::*;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::operations::{edit_scope, operation};
use super::*;

/// The longest label of a revision.
pub const LABEL_LIMIT: usize = 300;

#[derive(Clone, Debug, Deserialize)]
pub struct ProjectInput {
    pub name: String,
    pub preset: Option<PixelStyle>,
}
input!(
    ProjectInput,
    object(vec![("name", name()), ("preset", preset().optional())])
);

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProjectUpdate {
    pub name: Option<String>,
    pub style: Option<ProjectStyle>,
}
input!(
    ProjectUpdate,
    object(vec![
        ("name", name().optional()),
        ("style", project_style().optional()),
    ])
);

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAssetInput {
    pub project_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: AssetType,
    pub tags: Option<Vec<String>>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub palette: Option<Vec<String>>,
    pub max_colors: Option<i64>,
    pub palette_names: Option<Vec<String>>,
    pub ramps: Option<Vec<ColorRamp>>,
    pub layers: Option<Vec<LayerInput>>,
    pub frames: Option<Vec<FrameInput>>,
    pub animation_tags: Option<Vec<AnimationTagInput>>,
    pub tile_width: Option<i64>,
    pub tile_height: Option<i64>,
    pub source_asset_id: Option<String>,
    pub run_id: Option<String>,
}
input!(
    CreateAssetInput,
    object(vec![
        ("projectId", id()),
        ("name", name()),
        ("type", asset_type()),
        ("tags", asset_tags().optional()),
        ("width", size().optional()),
        ("height", size().optional()),
        ("palette", palette().optional()),
        ("maxColors", int(1..=MAX_COLORS).optional()),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
        (
            "layers",
            list(object(vec![("id", id()), ("name", name())]), 1..=MAX_LAYERS).optional(),
        ),
        (
            "frames",
            list(
                object(vec![("id", id()), ("durationMs", duration_ms().optional()),]),
                1..=MAX_FRAMES,
            )
            .optional(),
        ),
        ("animationTags", list(tag_input(), ..=MAX_TAGS).optional()),
        ("tileWidth", size().optional()),
        ("tileHeight", size().optional()),
        ("sourceAssetId", id().optional()),
        ("runId", id().optional()),
    ])
);

impl CreateAssetInput {
    /// An asset that takes everything else from its project.
    pub fn new(project_id: String, name: String, kind: AssetType) -> Self {
        CreateAssetInput {
            project_id,
            name,
            kind,
            tags: None,
            width: None,
            height: None,
            palette: None,
            max_colors: None,
            palette_names: None,
            ramps: None,
            layers: None,
            frames: None,
            animation_tags: None,
            tile_width: None,
            tile_height: None,
            source_asset_id: None,
            run_id: None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct AssetUpdate {
    pub name: Option<String>,
    pub tags: Option<Vec<String>>,
}
input!(
    AssetUpdate,
    object(vec![
        ("name", name().optional()),
        ("tags", asset_tags().optional()),
    ])
);

/// The operations of a batch: as the engine runs them, and as the request spelled them, which the history keeps.
#[derive(Clone, Debug)]
pub struct Batch {
    pub operations: Vec<Operation>,
    pub json: Vec<Value>,
}

impl<'de> Deserialize<'de> for Batch {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Vec::<Value>::deserialize(deserializer)?;
        let operations = json
            .iter()
            .map(Operation::deserialize)
            .collect::<Result<_, _>>()
            .map_err(D::Error::custom)?;
        Ok(Batch { operations, json })
    }
}

impl Serialize for Batch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.json.serialize(serializer)
    }
}

fn actor() -> Schema {
    choice(["human", "agent"])
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRequest {
    pub expected_revision: String,
    pub request_id: String,
    pub label: Option<String>,
    pub actor: Option<Actor>,
    pub run_id: Option<String>,
    pub edit_scope: EditScope,
    pub operations: Batch,
}
input!(
    ApplyRequest,
    object(vec![
        ("expectedRevision", id()),
        ("requestId", id()),
        ("label", text(..=LABEL_LIMIT).optional()),
        ("actor", actor().optional()),
        ("runId", id().optional()),
        ("editScope", edit_scope()),
        ("operations", list(operation(), 1..=MAX_OPERATIONS)),
    ])
);

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRequest {
    pub revision_id: String,
    pub expected_revision: String,
    pub request_id: String,
    pub label: Option<String>,
    pub actor: Option<Actor>,
}
input!(
    RestoreRequest,
    object(vec![
        ("revisionId", id()),
        ("expectedRevision", id()),
        ("requestId", id()),
        ("label", text(..=LABEL_LIMIT).optional()),
        ("actor", actor().optional()),
    ])
);

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInput {
    pub project_id: String,
    pub asset_id: Option<String>,
    pub prompt: String,
    pub quality: Option<RunQuality>,
}
input!(
    RunInput,
    object(vec![
        ("projectId", id()),
        ("assetId", id().optional()),
        ("prompt", trimmed(1..=12000)),
        (
            "quality",
            choice(["draft", "standard", "polished"]).optional().describe("Review and batch budget: draft (quick sketch), standard (default) or polished (more correction rounds, no time target)."),
        ),
    ])
);

pub fn run_status() -> Schema {
    choice([
        "active",
        "completed",
        "needs_review",
        "cancelled",
        "interrupted",
    ])
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewInput {
    pub revision_id: String,
    pub observations: String,
    pub issues: Vec<String>,
    pub reviewer: Option<Reviewer>,
}
input!(
    ReviewInput,
    object(vec![
        ("revisionId", id()),
        ("observations", trimmed(1..=6000)),
        ("issues", list(text(..=1000), ..=30)),
        (
            "reviewer",
            choice(["self", "independent"]).optional().describe("independent when a separate agent that saw only the image and the task wrote these observations."),
        ),
    ])
);
