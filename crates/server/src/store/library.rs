//! Projects and their assets.
use pixelator_engine::AppError;
use pixelator_engine::document::create_document;
use pixelator_engine::presets::{style_input, style_preset};
use pixelator_engine::types::*;
use pixelator_engine::validate::validate_document;
use rusqlite::params;
use serde_json::{Value, json};

use super::{Store, StoreResult, new_id, now, sql};
use crate::contracts::{AssetUpdate, CreateAssetInput, ProjectInput, ProjectUpdate};
use crate::errors::internal;

/// A document from a project or asset style, which proves the style can hold an asset.
pub(super) fn check_style(style: &ProjectStyle) -> StoreResult<()> {
    create_document(&style_input(style)).map(|_| ())
}

fn is_blank(document: &PixelDocument) -> bool {
    document.frames.iter().all(|frame| {
        frame
            .cels
            .values()
            .all(|pixels| pixels.iter().all(|&index| index == 0))
    })
}

/// The empty canvas of a new asset, with the project's style where the input leaves something open.
/// The history entry of an asset that starts empty or as a copy.
const CREATED: &str = "Asset created";

fn new_document(style: &ProjectStyle, input: &CreateAssetInput) -> StoreResult<PixelDocument> {
    let width = input.width.unwrap_or(style.width);
    let height = input.height.unwrap_or(style.height);
    let character = input.kind == AssetType::Character;
    let base = LayerInput {
        id: "body".into(),
        name: if character { "Body" } else { "Base" }.into(),
    };
    // Role names and ramps belong to a palette; an asset with its own palette starts without the project's.
    let inherited = input.palette.is_none().then_some(style);
    create_document(&CreateDocumentInput {
        width,
        height,
        palette: input
            .palette
            .clone()
            .or_else(|| Some(style.palette.clone())),
        max_colors: Some(input.max_colors.unwrap_or(style.max_colors)),
        palette_locked: Some(style.palette_locked),
        palette_names: input
            .palette_names
            .clone()
            .or_else(|| inherited?.palette_names.clone()),
        ramps: input.ramps.clone().or_else(|| inherited?.ramps.clone()),
        layers: input.layers.clone().or_else(|| Some(vec![base])),
        frames: input.frames.clone(),
        tags: input.animation_tags.clone(),
        pivot: Some(Pivot {
            x: width as f64 / 2.0,
            y: height as f64 / if character { 1.0 } else { 2.0 },
        }),
        tile_size: input.tile_width.zip(input.tile_height),
    })
}

/// The style a new asset keeps, with what its document decides.
fn asset_style(project: &ProjectStyle, kind: AssetType, document: &PixelDocument) -> ProjectStyle {
    // Side and front views describe characters; other assets of such a project face the viewer. Top-down,
    // three-quarter and isometric apply to everything.
    let perspective = match project.perspective {
        Perspective::Side if kind != AssetType::Character => Perspective::Front,
        other => other,
    };
    ProjectStyle {
        width: document.width,
        height: document.height,
        palette: document.palette.clone(),
        max_colors: document.max_colors,
        perspective,
        palette_names: document.palette_names.clone(),
        ramps: document.ramps.clone(),
        ..project.clone()
    }
}

/// Whether a palette only holds colors a project allows: any color, or with a locked palette those of the project.
fn palette_allowed(style: &ProjectStyle, palette: &[String]) -> bool {
    let known = |color: &String| {
        style
            .palette
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(color))
    };
    !style.palette_locked || palette.iter().skip(1).all(known)
}

impl Store {
    pub fn list_projects(&self) -> StoreResult<Vec<Project>> {
        self.query_texts("SELECT data FROM projects ORDER BY rowid", None)?
            .iter()
            .map(|text| serde_json::from_str(text).map_err(internal))
            .collect()
    }

    pub fn get_project(&self, id: &str) -> StoreResult<Project> {
        self.read("projects", id)
    }

    /// Every project with its asset count, latest change and up to four most recently changed assets, in one query.
    pub fn project_overview(&self) -> StoreResult<Vec<ProjectOverview>> {
        let previews = 4;
        let rows = {
            let mut statement = sql(self.db.prepare_cached(
                "SELECT project_id AS projectId, json_extract(data,'$.id') AS id, json_extract(data,'$.name') AS name, json_extract(data,'$.headRevisionId') AS headRevisionId, json_extract(data,'$.updatedAt') AS updatedAt FROM assets ORDER BY updatedAt DESC, rowid DESC",
            ))?;
            let mapped = sql(statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            }))?;
            mapped
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(internal)?
        };
        Ok(self
            .list_projects()?
            .into_iter()
            .map(|project| {
                let assets = rows
                    .iter()
                    .filter(|row| row.0 == project.id)
                    .collect::<Vec<_>>();
                ProjectOverview {
                    asset_count: assets.len(),
                    updated_at: assets
                        .first()
                        .map(|row| row.4.clone())
                        .unwrap_or_else(|| project.created_at.clone()),
                    previews: assets
                        .iter()
                        .take(previews)
                        .map(|row| AssetPreview {
                            id: row.1.clone(),
                            name: row.2.clone(),
                            head_revision_id: row.3.clone(),
                        })
                        .collect(),
                    project,
                }
            })
            .collect())
    }

    pub fn create_project(&self, input: ProjectInput) -> StoreResult<Project> {
        let project = Project {
            id: new_id("project"),
            name: input.name,
            style: style_preset(input.preset.unwrap_or(PixelStyle::SixteenBit)),
            created_at: now(),
        };
        let text = serde_json::to_string(&project).map_err(internal)?;
        sql(self.db.execute(
            "INSERT INTO projects(id,data) VALUES(?,?)",
            params![project.id, text],
        ))?;
        self.changed("project", &project.id, None);
        Ok(project)
    }

    pub fn update_project(&self, id: &str, changes: ProjectUpdate) -> StoreResult<Project> {
        let result = self.transaction(|store| {
            let mut project = store.get_project(id)?;
            if let Some(name) = changes.name {
                project.name = name;
            }
            if let Some(style) = changes.style {
                project.style = style;
            }
            check_style(&project.style)?;
            let text = serde_json::to_string(&project).map_err(internal)?;
            sql(store
                .db
                .execute("UPDATE projects SET data=? WHERE id=?", params![text, id]))?;
            Ok(project)
        })?;
        self.changed("project", id, None);
        Ok(result)
    }

    pub fn delete_project(&self, id: &str) -> StoreResult<Value> {
        self.transaction(|store| {
            store.get_project(id)?;
            sql(store.db.execute(
                "UPDATE assets SET data=json_remove(data,'$.sourceAssetId') WHERE json_extract(data,'$.sourceAssetId') IN (SELECT id FROM assets WHERE project_id=?)",
                [id],
            ))?;
            sql(store.db.execute("DELETE FROM requests WHERE substr(id,1,instr(id,':')-1) IN (SELECT id FROM assets WHERE project_id=?)", [id]))?;
            sql(store.db.execute("DELETE FROM runs WHERE json_extract(data,'$.projectId')=?", [id]))?;
            sql(store.db.execute("DELETE FROM revisions WHERE asset_id IN (SELECT id FROM assets WHERE project_id=?)", [id]))?;
            sql(store.db.execute("DELETE FROM assets WHERE project_id=?", [id]))?;
            sql(store.db.execute("DELETE FROM projects WHERE id=?", [id]))?;
            Ok(())
        })?;
        self.changed("project-deleted", id, None);
        Ok(json!({ "id": id }))
    }

    /// The assets of a project, newest first, of one type and with every word of q in name, tags or preset.
    pub fn list_assets(
        &self,
        project_id: &str,
        q: Option<&str>,
        kind: Option<AssetType>,
    ) -> StoreResult<Vec<Asset>> {
        self.get_project(project_id)?;
        let query = q.unwrap_or("").to_lowercase();
        let words = query.split_whitespace().collect::<Vec<_>>();
        let mut assets = Vec::new();
        for text in self.query_texts(
            "SELECT data FROM assets WHERE project_id=? ORDER BY rowid DESC",
            Some(project_id),
        )? {
            let asset: Asset = serde_json::from_str(&text).map_err(internal)?;
            let haystack = format!(
                "{} {} {}",
                asset.name,
                asset.tags.join(" "),
                asset.style.preset.as_str()
            )
            .to_lowercase();
            if kind.is_none_or(|kind| asset.kind == kind)
                && words.iter().all(|word| haystack.contains(word))
            {
                assets.push(asset);
            }
        }
        Ok(assets)
    }

    /// An asset without its current revision, which takes much longer to read.
    pub(crate) fn asset_metadata(&self, id: &str) -> StoreResult<Asset> {
        self.read("assets", id)
    }

    pub fn get_asset(&self, id: &str) -> StoreResult<AssetDetail> {
        let asset = self.asset_metadata(id)?;
        let revision = self.get_revision(id, Some(&asset.head_revision_id))?;
        Ok(AssetDetail { asset, revision })
    }

    pub fn delete_asset(&self, id: &str, expected_name: Option<&str>) -> StoreResult<Value> {
        let asset = self.transaction(|store| {
            let asset = store.asset_metadata(id)?;
            if expected_name.is_some_and(|name| name != asset.name) {
                return Err(AppError::with_status("ASSET_RENAMED", "The asset has been renamed. Check its name before deleting it.", 409));
            }
            sql(store.db.execute("UPDATE assets SET data=json_remove(data,'$.sourceAssetId') WHERE json_extract(data,'$.sourceAssetId')=?", [id]))?;
            sql(store.db.execute("DELETE FROM requests WHERE substr(id,1,instr(id,':')-1)=?", [id]))?;
            sql(store.db.execute("DELETE FROM runs WHERE json_extract(data,'$.assetId')=?", [id]))?;
            sql(store.db.execute("DELETE FROM revisions WHERE asset_id=?", [id]))?;
            sql(store.db.execute("DELETE FROM assets WHERE id=?", [id]))?;
            Ok(asset)
        })?;
        self.changed("asset-deleted", &asset.project_id, Some(id));
        Ok(json!({ "id": id, "projectId": asset.project_id }))
    }

    /// Renames or retags an asset; metadata only, so no revision is added.
    pub fn update_asset(&self, id: &str, changes: AssetUpdate) -> StoreResult<Asset> {
        if changes.name.is_none() && changes.tags.is_none() {
            return Err(AppError::new(
                "NOTHING_TO_UPDATE",
                "Give a new name or tags.",
            ));
        }
        let (asset, changed) = self.transaction(|store| {
            let mut asset = store.asset_metadata(id)?;
            if changes.name.as_ref().is_none_or(|name| name == &asset.name)
                && changes.tags.as_ref().is_none_or(|tags| tags == &asset.tags)
            {
                return Ok((asset, false));
            }
            if let Some(name) = changes.name {
                asset.name = name;
            }
            if let Some(tags) = changes.tags {
                asset.tags = tags;
            }
            asset.updated_at = now();
            store.put_asset(&asset)?;
            Ok((asset, true))
        })?;
        if changed {
            self.changed("asset", &asset.project_id, Some(id));
        }
        Ok(asset)
    }

    pub(super) fn put_asset(&self, asset: &Asset) -> StoreResult<()> {
        let text = serde_json::to_string(asset).map_err(internal)?;
        sql(self
            .db
            .prepare_cached("UPDATE assets SET data=? WHERE id=?")
            .and_then(|mut statement| statement.execute(params![text, asset.id])))?;
        Ok(())
    }

    fn insert_asset(
        &self,
        input: &CreateAssetInput,
        document: Option<PixelDocument>,
        actor: Actor,
        label: &str,
    ) -> StoreResult<AssetDetail> {
        let project = self.get_project(&input.project_id)?;
        if let Some(source) = &input.source_asset_id {
            self.asset_metadata(source)?;
        }
        if let Some(palette) = &input.palette
            && !palette_allowed(&project.style, palette)
        {
            return Err(AppError::new(
                "PALETTE_LOCKED",
                "Colors must be part of the locked project palette.",
            ));
        }
        if input.tile_width.is_some() != input.tile_height.is_some() {
            return Err(AppError::new(
                "INVALID_TILESET",
                "tileWidth and tileHeight go together.",
            ));
        }
        let document = match document {
            Some(document) => document,
            None => new_document(&project.style, input)?,
        };
        let validation = validate_document(&document);
        if !validation.valid {
            let message = validation
                .issues
                .iter()
                .filter(|issue| issue.severity == Severity::Error)
                .map(|issue| issue.message.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            return Err(AppError::new("INVALID_DOCUMENT", message));
        }
        let timestamp = now();
        let asset = Asset {
            id: new_id("asset"),
            project_id: input.project_id.clone(),
            name: input.name.clone(),
            kind: input.kind,
            tags: input.tags.clone().unwrap_or_default(),
            head_revision_id: new_id("rev"),
            source_asset_id: input.source_asset_id.clone(),
            style: asset_style(&project.style, input.kind, &document),
            created_at: timestamp.clone(),
            updated_at: timestamp.clone(),
        };
        let revision = Revision {
            id: asset.head_revision_id.clone(),
            asset_id: asset.id.clone(),
            parent_id: None,
            document,
            label: label.into(),
            actor,
            run_id: input.run_id.clone(),
            operations: Vec::new(),
            validation,
            created_at: timestamp.clone(),
        };
        let text = serde_json::to_string(&asset).map_err(internal)?;
        sql(self.db.execute(
            "INSERT INTO assets(id,project_id,data) VALUES(?,?,?)",
            params![asset.id, asset.project_id, text],
        ))?;
        self.insert_revision(&revision)?;
        if let Some(run_id) = &input.run_id {
            let run = self.require_active_run(run_id)?;
            if run.project_id != project.id
                || run.asset_id.as_ref().is_some_and(|id| *id != asset.id)
            {
                return Err(AppError::new(
                    "RUN_ASSET",
                    "The run belongs to another project or asset.",
                ));
            }
            self.put_run(&ArtistRun {
                asset_id: Some(asset.id.clone()),
                updated_at: timestamp,
                ..run
            })?;
        }
        Ok(AssetDetail { asset, revision })
    }

    pub fn create_asset(&self, input: CreateAssetInput) -> StoreResult<AssetDetail> {
        if input.source_asset_id.is_some() {
            return Err(AppError::new(
                "USE_VARIANT",
                "Use create_variant for copies.",
            ));
        }
        let actor = if input.run_id.is_some() {
            Actor::Agent
        } else {
            Actor::Human
        };
        let result = self.transaction(|store| store.insert_asset(&input, None, actor, CREATED))?;
        self.changed("asset", &result.asset.project_id, Some(&result.asset.id));
        Ok(result)
    }

    /// Stores a document made from a file as a new asset, as far as its colors fit the project. label names the import in
    /// the history.
    pub fn import_document(
        &self,
        input: CreateAssetInput,
        mut document: PixelDocument,
        label: &str,
    ) -> StoreResult<AssetDetail> {
        let project = self.get_project(&input.project_id)?;
        if project.style.palette_locked && is_blank(&document) {
            document.palette = project.style.palette.clone();
            document.max_colors = project.style.max_colors;
            document.palette_locked = true;
        }
        if document.max_colors > project.style.max_colors
            || !palette_allowed(&project.style, &document.palette)
        {
            return Err(AppError::new(
                "PALETTE_LIMIT",
                "The image does not match the project color rules.",
            ));
        }
        let result = self.transaction(|store| {
            store.insert_asset(&input, Some(document), Actor::Import, label)
        })?;
        self.changed("asset", &result.asset.project_id, Some(&result.asset.id));
        Ok(result)
    }

    /// Copies the current state of an asset into a new one that names its source.
    pub fn create_variant(&self, asset_id: &str, name: &str) -> StoreResult<AssetDetail> {
        let base = self.get_asset(asset_id)?;
        let source = base.asset;
        let input = CreateAssetInput {
            tags: Some(source.tags),
            source_asset_id: Some(source.id),
            ..CreateAssetInput::new(source.project_id, name.into(), source.kind)
        };
        let result = self.transaction(|store| {
            let mut detail =
                store.insert_asset(&input, Some(base.revision.document), Actor::Human, CREATED)?;
            detail.asset.style = source.style;
            store.put_asset(&detail.asset)?;
            Ok(detail)
        })?;
        self.changed("asset", &result.asset.project_id, Some(&result.asset.id));
        Ok(result)
    }
}
