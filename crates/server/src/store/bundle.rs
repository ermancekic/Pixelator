//! Project files: a project with its assets, their whole revision history and runs, as one JSON document.
use std::collections::{HashMap, HashSet};

use pixelator_engine::AppError;
use pixelator_engine::types::*;
use pixelator_engine::upgrade::upgrade_document;
use pixelator_engine::validate::validate_document;
use rusqlite::params;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use super::{
    RESTORE_PREFIX, Store, StoreResult, check_style, internal, invalid_input, new_id, now, sql,
    text_prefix,
};
use crate::contracts;

/// What an export writes.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBundle {
    pub kind: &'static str,
    pub schema_version: i64,
    pub project: Project,
    pub assets: Vec<Asset>,
    pub revisions: Vec<Revision>,
    pub runs: Vec<ArtistRun>,
}

impl ProjectBundle {
    fn new(
        project: Project,
        assets: Vec<Asset>,
        revisions: Vec<Revision>,
        runs: Vec<ArtistRun>,
    ) -> Self {
        ProjectBundle {
            kind: "pixelator-project",
            schema_version: 2,
            project,
            assets,
            revisions,
            runs,
        }
    }
}

/// A project file that was read and checked, ready to be stored.
pub struct ProjectImport {
    project: ImportProject,
    assets: Vec<Asset>,
    revisions: Vec<ImportRevision>,
    runs: Vec<ArtistRun>,
    /// Document and validation of each revision.
    documents: Vec<(PixelDocument, ValidationReport)>,
}

/// A project file whose documents are still text.
#[derive(Deserialize)]
struct RawBundle<'a> {
    #[serde(borrow)]
    revisions: Vec<RawRevision<'a>>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Deserialize)]
struct RawRevision<'a> {
    #[serde(borrow)]
    document: &'a RawValue,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Deserialize)]
struct ImportProject {
    id: String,
    name: String,
    style: ProjectStyle,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportRevision {
    id: String,
    asset_id: String,
    parent_id: Option<String>,
    label: String,
    actor: Actor,
    #[serde(default)]
    run_id: Option<String>,
    operations: Vec<Value>,
    created_at: String,
}

#[derive(Deserialize)]
struct ImportBundle {
    project: ImportProject,
    assets: Vec<Asset>,
    revisions: Vec<ImportRevision>,
    #[serde(default)]
    runs: Vec<ArtistRun>,
}

fn unreadable(error: serde_json::Error) -> AppError {
    AppError::new("INVALID_INPUT", error.to_string())
}

fn invalid<T>(message: &str) -> StoreResult<T> {
    Err(AppError::new("INVALID_IMPORT", message))
}

/// Current documents read straight into their types; other shapes go through the schema, which names what is wrong, and
/// documents from before animation support are lifted.
fn read_document(text: &str) -> StoreResult<PixelDocument> {
    if let Ok(document) = serde_json::from_str::<PixelDocument>(text)
        && document.schema_version == 2
    {
        return Ok(document);
    }
    let value = contracts::document()
        .parse(serde_json::from_str(text).map_err(unreadable)?)
        .map_err(|issues| invalid_input(&issues))?;
    serde_json::from_value(upgrade_document(value)).map_err(unreadable)
}

/// Old restores kept prepending the prefix even when the original label filled the limit.
fn shorten_restored_label(revision: &mut Map<String, Value>) {
    if let Some(Value::String(label)) = revision.get_mut("label")
        && label.starts_with(RESTORE_PREFIX)
        && label
            .trim_start_matches(RESTORE_PREFIX)
            .encode_utf16()
            .count()
            <= contracts::LABEL_LIMIT
    {
        label.truncate(text_prefix(label, contracts::LABEL_LIMIT).len());
    }
}

impl ProjectImport {
    /// Reads and checks a project file without the database. Rasters never pass through generic JSON, where a long
    /// history would take many times the memory.
    pub fn parse(text: &str) -> StoreResult<ProjectImport> {
        let RawBundle {
            revisions,
            mut rest,
        } = serde_json::from_str(text).map_err(unreadable)?;
        let mut documents = Vec::with_capacity(revisions.len());
        let mut records = Vec::with_capacity(revisions.len());
        for RawRevision { document, mut rest } in revisions {
            shorten_restored_label(&mut rest);
            let document = read_document(document.get())?;
            let validation = validate_document(&document);
            if !validation.valid {
                return invalid("The project file contains invalid raster data.");
            }
            documents.push((document, validation));
            records.push(Value::Object(rest));
        }
        rest.insert("revisions".into(), Value::Array(records));
        let bundle = contracts::project_bundle()
            .parse(Value::Object(rest))
            .map_err(|issues| invalid_input(&issues))?;
        let ImportBundle {
            project,
            assets,
            revisions,
            runs,
        } = serde_json::from_value(bundle).map_err(unreadable)?;
        let import = ProjectImport {
            project,
            assets,
            revisions,
            runs,
            documents,
        };
        import.check()?;
        Ok(import)
    }

    /// Every reference inside the file must point to something in it that belongs together.
    fn check(&self) -> StoreResult<()> {
        let assets: HashSet<&str> = self.assets.iter().map(|asset| asset.id.as_str()).collect();
        let revisions: HashMap<&str, &ImportRevision> = self
            .revisions
            .iter()
            .map(|revision| (revision.id.as_str(), revision))
            .collect();
        let runs: HashMap<&str, &ArtistRun> =
            self.runs.iter().map(|run| (run.id.as_str(), run)).collect();
        if assets.len() != self.assets.len()
            || revisions.len() != self.revisions.len()
            || runs.len() != self.runs.len()
        {
            return invalid("Duplicate asset, revision or run IDs.");
        }
        let revision_of = |id: &str, asset_id: &str| {
            revisions
                .get(id)
                .is_some_and(|revision| revision.asset_id == asset_id)
        };
        check_style(&self.project.style)?;
        for asset in &self.assets {
            if asset.project_id != self.project.id
                || !revision_of(&asset.head_revision_id, &asset.id)
            {
                return invalid("An asset has no valid head revision.");
            }
            check_style(&asset.style)?;
        }
        for revision in &self.revisions {
            if !assets.contains(revision.asset_id.as_str())
                || revision
                    .parent_id
                    .as_ref()
                    .is_some_and(|parent| !revision_of(parent, &revision.asset_id))
            {
                return invalid("Invalid revision assignment.");
            }
            if revision.run_id.as_ref().is_some_and(|id| {
                runs.get(id.as_str())
                    .is_none_or(|run| run.asset_id.as_ref() != Some(&revision.asset_id))
            }) {
                return invalid("A revision references an invalid run.");
            }
        }
        let mut checked: HashSet<&str> = HashSet::new();
        for revision in &self.revisions {
            let mut path: HashSet<&str> = HashSet::new();
            let mut cursor = Some(revision.id.as_str());
            while let Some(id) = cursor.filter(|id| !checked.contains(id)) {
                if !path.insert(id) {
                    return invalid("The revision history contains a cycle.");
                }
                cursor = revisions[id].parent_id.as_deref();
            }
            checked.extend(path);
        }
        for run in &self.runs {
            if run.project_id != self.project.id
                || run
                    .asset_id
                    .as_ref()
                    .is_some_and(|id| !assets.contains(id.as_str()))
            {
                return invalid("A run references an invalid project or asset.");
            }
            let mut seen = run
                .reviews
                .iter()
                .map(|review| &review.revision_id)
                .chain(&run.inspected_revision_id);
            if !seen.all(|id| {
                run.asset_id
                    .as_ref()
                    .is_some_and(|asset_id| revision_of(id, asset_id))
            }) {
                return invalid("A run reviews an invalid revision.");
            }
        }
        Ok(())
    }
}

impl Store {
    pub fn export_project(&self, id: &str) -> StoreResult<ProjectBundle> {
        let assets = self.list_assets(id, None, None)?;
        let mut revisions = Vec::new();
        for asset in &assets {
            revisions.extend(self.list_revisions(&asset.id)?);
        }
        let mut runs = self.list_runs()?;
        runs.retain(|run| run.project_id == id);
        Ok(ProjectBundle::new(
            self.get_project(id)?,
            assets,
            revisions,
            runs,
        ))
    }

    pub fn export_asset(&self, asset_id: &str) -> StoreResult<ProjectBundle> {
        let asset = self.asset_metadata(asset_id)?;
        let mut runs = self.list_runs()?;
        runs.retain(|run| run.asset_id.as_deref() == Some(asset_id));
        let project = self.get_project(&asset.project_id)?;
        let revisions = self.list_revisions(asset_id)?;
        Ok(ProjectBundle::new(project, vec![asset], revisions, runs))
    }

    /// Stores a project file as a new project; everything in it gets new IDs.
    pub fn import_project(&self, import: ProjectImport) -> StoreResult<Project> {
        fn renamed<'a>(
            ids: impl Iterator<Item = &'a String>,
            prefix: &str,
        ) -> HashMap<String, String> {
            ids.map(|id| (id.clone(), new_id(prefix))).collect()
        }
        let assets = renamed(import.assets.iter().map(|asset| &asset.id), "asset");
        let revisions = renamed(import.revisions.iter().map(|revision| &revision.id), "rev");
        let runs = renamed(import.runs.iter().map(|run| &run.id), "run");
        let project = Project {
            id: new_id("project"),
            name: format!("{} (Import)", text_prefix(&import.project.name, 151)),
            style: import.project.style,
            created_at: now(),
        };
        self.transaction(|store| {
            let text = serde_json::to_string(&project).map_err(internal)?;
            sql(store.db.execute(
                "INSERT INTO projects(id,data) VALUES(?,?)",
                params![project.id, text],
            ))?;
            // Lists are newest first and read by rowid, so the oldest entry goes in first.
            for source in import.assets.into_iter().rev() {
                let asset = Asset {
                    id: assets[&source.id].clone(),
                    project_id: project.id.clone(),
                    head_revision_id: revisions[&source.head_revision_id].clone(),
                    source_asset_id: source
                        .source_asset_id
                        .and_then(|id| assets.get(&id).cloned()),
                    ..source
                };
                let text = serde_json::to_string(&asset).map_err(internal)?;
                sql(store.db.execute(
                    "INSERT INTO assets(id,project_id,data) VALUES(?,?,?)",
                    params![asset.id, project.id, text],
                ))?;
            }
            for (source, (document, validation)) in
                import.revisions.into_iter().zip(import.documents).rev()
            {
                store.insert_revision(&Revision {
                    id: revisions[&source.id].clone(),
                    asset_id: assets[&source.asset_id].clone(),
                    parent_id: source.parent_id.map(|id| revisions[&id].clone()),
                    document,
                    label: source.label,
                    actor: source.actor,
                    run_id: source.run_id.map(|id| runs[&id].clone()),
                    operations: source.operations,
                    validation,
                    created_at: source.created_at,
                })?;
            }
            for source in import.runs.into_iter().rev() {
                store.put_run(&ArtistRun {
                    id: runs[&source.id].clone(),
                    project_id: project.id.clone(),
                    asset_id: source.asset_id.map(|id| assets[&id].clone()),
                    status: match source.status {
                        RunStatus::Active => RunStatus::Interrupted,
                        status => status,
                    },
                    inspected_revision_id: source
                        .inspected_revision_id
                        .map(|id| revisions[&id].clone()),
                    reviews: source
                        .reviews
                        .into_iter()
                        .map(|review| Review {
                            revision_id: revisions[&review.revision_id].clone(),
                            ..review
                        })
                        .collect(),
                    ..source
                })?;
            }
            Ok(())
        })?;
        self.changed("project", &project.id, None);
        Ok(project)
    }
}
