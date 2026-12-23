//! Port of tests/store.test.ts: durable revisions and request replay, transaction boundaries, deletion, revision
//! summaries, project import and export, artist runs, documents from before animation support, packed revisions and
//! style inheritance, on the Store itself.
mod common;

use std::sync::{Arc, Mutex};

use common::*;
use pixelator::store::{ApplyResult, ProjectImport, Store, run_budget, run_limits_json};
use pixelator_engine::AppError;
use pixelator_engine::types::*;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

fn open(path: &str) -> Store {
    Store::open(path).expect("store")
}

trait ImportJson {
    fn import_json(&self, bundle: Value) -> Result<Project, AppError>;
}

impl ImportJson for Store {
    /// A project file as the import route reads it.
    fn import_json(&self, bundle: Value) -> Result<Project, AppError> {
        self.import_project(ProjectImport::parse(&bundle.to_string())?)
    }
}

fn request(revision_id: &str, request_id: &str, extra: Value) -> Value {
    merged(
        json!({
            "expectedRevision": revision_id, "requestId": request_id, "actor": "agent", "label": request_id,
            "editScope": { "layerIds": ["body"] },
            "operations": [{ "op": "pixels", "layerId": "body", "points": [[1, 1, 1], [2, 1, 1]] }],
        }),
        extra,
    )
}

fn setup_in(store: Store) -> (Store, Project, AssetDetail) {
    let project = store
        .create_project(json!({ "name": "Dark Fantasy" }))
        .unwrap();
    let detail = store.create_asset(json!({ "projectId": project.id, "name": "Skeleton", "type": "character", "width": 8, "height": 8 })).unwrap();
    (store, project, detail)
}

fn setup() -> (Store, Project, AssetDetail) {
    setup_in(open(":memory:"))
}

#[track_caller]
fn app_error<T>(result: Result<T, AppError>, code: &str, status: u16) -> AppError {
    let Err(error) = result else {
        panic!("expected the AppError {code}, the call succeeded")
    };
    assert_eq!(
        (error.code.as_str(), error.status),
        (code, status),
        "{error}"
    );
    error
}

/// What toEqual compares on an apply result.
fn parts(result: ApplyResult) -> (Asset, Revision, PixelDiff) {
    (result.asset, result.revision, result.diff)
}

fn detail_of(result: &ApplyResult) -> AssetDetail {
    AssetDetail {
        asset: result.asset.clone(),
        revision: result.revision.clone(),
    }
}

fn texts(db: &Connection, query: &str) -> Vec<String> {
    let mut statement = db.prepare(query).unwrap();
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn row_count(db: &Connection, query: &str) -> usize {
    let mut statement = db.prepare(query).unwrap();
    let mut rows = statement.query([]).unwrap();
    let mut count = 0;
    while rows.next().unwrap().is_some() {
        count += 1;
    }
    count
}

/// store.on('change', ...) collecting every event.
fn changes_of(store: &mut Store) -> Arc<Mutex<Vec<Value>>> {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let sink = changes.clone();
    store.on_change(Box::new(move |event| sink.lock().unwrap().push(event)));
    changes
}

fn summary_of(revision: &Revision) -> Value {
    json!({ "id": revision.id, "assetId": revision.asset_id, "parentId": revision.parent_id, "label": revision.label, "actor": revision.actor, "createdAt": revision.created_at })
}

fn bundle_of(store: &Store, project_id: &str) -> Value {
    json_of(&store.export_project(project_id).unwrap())
}

mod durable_revisions_and_request_replay {
    use super::*;

    #[test]
    fn reloads_exact_documents_history_and_requests_while_interrupting_an_unfinished_run() {
        let folder = TempDir::new("pixelator-store-");
        let path = folder.join("project.sqlite");
        let path = path.to_str().unwrap();
        let (store, project, detail) = setup_in(open(path));
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw the skeleton" })).unwrap();
        let edit = request(
            &detail.revision.id,
            "durable-paint",
            json!({ "runId": run.id }),
        );
        let painted = store.apply(&detail.asset.id, edit.clone()).unwrap();
        store
            .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
            .unwrap();
        store.record_review(&run.id, json!({ "revisionId": painted.revision.id, "observations": "The body is visible; the sword is unfinished.", "issues": ["Add sword"] })).unwrap();
        let history = store.list_revisions(&detail.asset.id).unwrap();
        let Err(failure) = Store::open(path) else {
            panic!("a second owner ran recovery")
        };
        assert_eq!(failure.code, "DATABASE_IN_USE");
        assert_eq!(store.get_run(&run.id).unwrap().status, RunStatus::Active);
        drop(store);

        let reopened = open(path);
        assert_eq!(reopened.get_project(&project.id).unwrap(), project);
        assert_eq!(
            reopened.get_asset(&detail.asset.id).unwrap(),
            detail_of(&painted)
        );
        assert_eq!(reopened.list_revisions(&detail.asset.id).unwrap(), history);
        assert_match(
            &json_of(&reopened.get_run(&run.id).unwrap()),
            &json!({ "status": "interrupted", "batchCount": 1, "reviews": [{ "revisionId": painted.revision.id, "issues": ["Add sword"] }] }),
        );
        assert_eq!(
            parts(reopened.apply(&detail.asset.id, edit).unwrap()),
            parts(painted)
        );
        assert_eq!(reopened.get_run(&run.id).unwrap().batch_count, 1);
        assert_match(
            &json_of(&reopened.resume_run(&run.id).unwrap()),
            &json!({ "status": "active", "inspectedRevisionId": ABSENT }),
        );
    }

    #[test]
    fn retrying_metadata_and_inspections_keeps_timestamps_and_list_order() {
        let (mut store, project, detail) = setup();
        let events = changes_of(&mut store);
        let id = &detail.asset.id;
        let update = json!({ "name": "Renamed", "tags": ["enemy"] });
        let asset = store.update_asset(id, update.clone()).unwrap();
        assert_eq!(store.update_asset(id, update).unwrap(), asset);
        assert_eq!(
            store
                .update_asset(id, json!({ "tags": ["enemy"] }))
                .unwrap(),
            asset
        );
        assert_eq!(events.lock().unwrap().len(), 1);

        let run = store
            .start_run(json!({ "projectId": project.id, "assetId": id, "prompt": "Check" }))
            .unwrap();
        let inspect = || {
            store
                .inspected(&run.id, id, &detail.revision.id, None)
                .unwrap()
        };
        inspect();
        store
            .start_run(json!({ "projectId": project.id, "prompt": "Next" }))
            .unwrap();
        let runs = store.list_runs().unwrap();
        inspect();
        assert_eq!(store.list_runs().unwrap(), runs);
    }

    #[test]
    fn replay_keeps_the_original_metadata_after_a_resize_and_rename() {
        let (store, _, detail) = setup();
        let id = &detail.asset.id;
        let edit = request(&detail.revision.id, "paint", json!({}));
        let first = store.apply(id, edit.clone()).unwrap();
        store
            .apply(
                id,
                request(
                    &first.revision.id,
                    "resize",
                    json!({
                        "editScope": { "layerIds": ["body"], "allowLayerChanges": true },
                        "operations": [{ "op": "resize_canvas", "width": 12, "height": 10 }]
                    }),
                ),
            )
            .unwrap();
        store
            .update_asset(id, json!({"name":"Renamed","tags":["later"]}))
            .unwrap();
        assert_eq!(parts(store.apply(id, edit.clone()).unwrap()), parts(first));

        store
            .db()
            .execute("UPDATE requests SET data=json_remove(data,'$.asset')", [])
            .unwrap();
        let legacy = store.apply(id, edit).unwrap();
        assert_eq!(
            (legacy.asset.style.width, legacy.asset.style.height),
            (8, 8)
        );
    }

    #[test]
    fn maximum_length_labels_round_trip_after_restore_including_legacy_bundles() {
        let (store, project, detail) = setup();
        let id = &detail.asset.id;
        let label = format!("{}💎{}", "x".repeat(289), "y".repeat(9));
        let painted = store
            .apply(
                id,
                request(&detail.revision.id, "long", json!({"label":label})),
            )
            .unwrap();
        let restored = store.restore(id, json!({
            "revisionId": painted.revision.id, "expectedRevision": painted.revision.id, "requestId": "restore"
        })).unwrap();
        assert_eq!(
            restored.revision.label,
            format!("Restored: {}", "x".repeat(289))
        );
        let mut bundle = bundle_of(&store, &project.id);
        store.import_json(bundle.clone()).unwrap();
        bundle["revisions"][0]["label"] = json!(format!("Restored: Restored: {label}"));
        store.import_json(bundle.clone()).unwrap();
        bundle["revisions"][0]["label"] = json!("x".repeat(301));
        app_error(store.import_json(bundle), "INVALID_INPUT", 400);
    }

    #[test]
    fn imports_projects_with_more_assets_and_revisions_than_any_fixed_limit() {
        let (store, project, detail) = setup();
        let mut bundle = bundle_of(&store, &project.id);
        let (asset, revision) = (bundle["assets"][0].clone(), bundle["revisions"][0].clone());
        let assets = (0..501).map(|index| {
            merged(
                asset.clone(),
                json!({ "id": format!("a{index}"), "headRevisionId": format!("r{index}") }),
            )
        });
        let revisions = (0..10_001).map(|index| {
            merged(
                revision.clone(),
                json!({ "id": format!("r{index}"), "assetId": format!("a{}", index % 501) }),
            )
        });
        bundle["assets"] = assets.collect();
        bundle["revisions"] = revisions.collect();
        let imported = store.import_json(bundle).unwrap();
        let copies = store.list_assets(&imported.id, None, None).unwrap();
        assert_eq!(copies.len(), 501);
        assert_eq!(
            store.get_asset(&copies[0].id).unwrap().revision.document,
            detail.revision.document
        );
        assert_eq!(store.list_revisions(&copies[0].id).unwrap().len(), 20);
    }

    #[test]
    fn replays_a_successful_request_before_checking_its_now_stale_revision_and_rejects_changed_payloads()
     {
        let (store, _, detail) = setup();
        let first_request = request(&detail.revision.id, "first", json!({}));
        let first = store
            .apply(&detail.asset.id, first_request.clone())
            .unwrap();
        let second = store
            .apply(&detail.asset.id, request(&first.revision.id, "second", json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 1, 2]] }] })))
            .unwrap();
        assert_eq!(
            parts(
                store
                    .apply(&detail.asset.id, first_request.clone())
                    .unwrap()
            ),
            parts(first)
        );
        assert_eq!(
            store.get_asset(&detail.asset.id).unwrap().revision.id,
            second.revision.id
        );
        assert_eq!(store.list_revisions(&detail.asset.id).unwrap().len(), 3);
        app_error(
            store.apply(
                &detail.asset.id,
                merged(first_request, json!({ "label": "altered payload" })),
            ),
            "IDEMPOTENCY_CONFLICT",
            409,
        );
        app_error(
            store.apply(
                &detail.asset.id,
                request(&detail.revision.id, "new-but-stale", json!({})),
            ),
            "REVISION_CONFLICT",
            409,
        );
        assert_eq!(
            store.get_asset(&detail.asset.id).unwrap().revision.id,
            second.revision.id
        );
    }
}

mod transaction_boundaries {
    use super::*;

    #[test]
    fn rolls_back_raster_history_and_run_bookkeeping_when_a_late_database_write_fails() {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw body" })).unwrap();
        store
            .inspected(&run.id, &detail.asset.id, &detail.revision.id, None)
            .unwrap();
        let before_run = store.get_run(&run.id).unwrap();
        let edit = request(
            &detail.revision.id,
            "late-write",
            json!({ "runId": run.id }),
        );
        store.db().execute_batch("CREATE TRIGGER fail_request BEFORE INSERT ON requests BEGIN SELECT RAISE(ABORT, 'simulated storage failure'); END;").unwrap();

        let failure = store.apply(&detail.asset.id, edit.clone()).unwrap_err();
        assert!(
            failure.to_string().contains("simulated storage failure"),
            "{failure}"
        );
        assert_eq!(store.get_asset(&detail.asset.id).unwrap(), detail);
        assert_eq!(
            store.list_revisions(&detail.asset.id).unwrap(),
            vec![detail.revision.clone()]
        );
        assert_eq!(store.get_run(&run.id).unwrap(), before_run);

        store
            .db()
            .execute_batch("DROP TRIGGER fail_request")
            .unwrap();
        let result = store.apply(&detail.asset.id, edit).unwrap();
        assert_eq!(cel(&result.revision.document, 0, 0)[9], 1);
        assert_eq!(store.get_run(&run.id).unwrap().batch_count, 1);
        assert_eq!(store.get_run(&run.id).unwrap().inspected_revision_id, None);
        assert_eq!(store.list_revisions(&detail.asset.id).unwrap().len(), 2);
    }

    #[test]
    fn does_not_leave_an_asset_or_update_a_run_when_creation_uses_another_projects_run() {
        let (store, project, _) = setup();
        let other = store
            .create_project(json!({ "name": "Another project" }))
            .unwrap();
        let run = store
            .start_run(json!({ "projectId": other.id, "prompt": "Other task" }))
            .unwrap();
        let before = store.list_assets(&project.id, None, None).unwrap();
        app_error(store.create_asset(json!({ "projectId": project.id, "name": "Must roll back", "type": "item", "runId": run.id })), "RUN_ASSET", 400);
        assert_eq!(store.list_assets(&project.id, None, None).unwrap(), before);
        assert_eq!(store.get_run(&run.id).unwrap(), run);
    }
}

mod asset_and_project_deletion {
    use super::*;

    #[test]
    fn removes_asset_history_replay_requests_and_attached_runs_while_retaining_independent_variants()
     {
        let (mut store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" })).unwrap();
        let edit = request(
            &detail.revision.id,
            "delete-paint",
            json!({ "runId": run.id }),
        );
        let painted = store.apply(&detail.asset.id, edit.clone()).unwrap();
        store.restore(&detail.asset.id, json!({ "revisionId": detail.revision.id, "expectedRevision": painted.revision.id, "requestId": "delete-restore" })).unwrap();
        let variant = store
            .create_variant(&detail.asset.id, "Independent variant")
            .unwrap();
        let project_run = store
            .start_run(json!({ "projectId": project.id, "prompt": "Another task" }))
            .unwrap();
        let changes = changes_of(&mut store);

        assert_json_eq(
            &store.delete_asset(&detail.asset.id, None).unwrap(),
            &json!({ "id": detail.asset.id, "projectId": project.id }),
        );
        app_error(store.get_asset(&detail.asset.id), "NOT_FOUND", 404);
        app_error(
            store.get_revision(&detail.asset.id, Some(detail.revision.id.as_str())),
            "NOT_FOUND",
            404,
        );
        app_error(store.apply(&detail.asset.id, edit), "NOT_FOUND", 404);
        app_error(store.get_run(&run.id), "NOT_FOUND", 404);
        assert_eq!(store.get_run(&project_run.id).unwrap(), project_run);
        let retained = store.get_asset(&variant.asset.id).unwrap();
        assert_eq!(retained.asset.source_asset_id, None);
        assert_eq!(retained.revision, variant.revision);
        assert_eq!(
            texts(store.db(), "SELECT id FROM requests"),
            Vec::<String>::new()
        );
        assert_eq!(row_count(store.db(), "PRAGMA foreign_key_check"), 0);
        assert_json_eq(
            &json!(*changes.lock().unwrap()),
            &json!([{ "type": "asset-deleted", "projectId": project.id, "assetId": detail.asset.id }]),
        );
        app_error(store.delete_asset(&detail.asset.id, None), "NOT_FOUND", 404);
        assert_eq!(changes.lock().unwrap().len(), 1);
        assert_ne!(
            store
                .import_json(bundle_of(&store, &project.id))
                .unwrap()
                .id,
            project.id
        );
    }

    #[test]
    fn removes_a_whole_project_and_all_its_dependent_data_without_touching_another_project() {
        let (mut store, project, detail) = setup();
        let edit = request(&detail.revision.id, "project-delete-paint", json!({}));
        store.apply(&detail.asset.id, edit.clone()).unwrap();
        let variant = store.create_variant(&detail.asset.id, "Variant").unwrap();
        store.start_run(json!({ "projectId": project.id, "assetId": variant.asset.id, "prompt": "Draw variant" })).unwrap();
        store
            .start_run(json!({ "projectId": project.id, "prompt": "Unassigned task" }))
            .unwrap();
        let other = store
            .create_project(json!({ "name": "Keep project" }))
            .unwrap();
        let kept = store.create_asset(json!({ "projectId": other.id, "name": "Keep asset", "type": "item", "width": 8, "height": 8 })).unwrap();
        let kept_run = store
            .start_run(
                json!({ "projectId": other.id, "assetId": kept.asset.id, "prompt": "Keep task" }),
            )
            .unwrap();
        let kept_request = request(&kept.revision.id, "keep-paint", json!({}));
        let kept_result = store.apply(&kept.asset.id, kept_request.clone()).unwrap();
        let changes = changes_of(&mut store);

        assert_json_eq(
            &store.delete_project(&project.id).unwrap(),
            &json!({ "id": project.id }),
        );
        assert_eq!(store.list_projects().unwrap(), vec![other.clone()]);
        assert_eq!(
            store.list_assets(&other.id, None, None).unwrap(),
            vec![kept_result.asset.clone()]
        );
        assert_eq!(
            store.get_asset(&kept.asset.id).unwrap(),
            detail_of(&kept_result)
        );
        assert_eq!(
            parts(store.apply(&kept.asset.id, kept_request).unwrap()),
            parts(kept_result)
        );
        assert_eq!(store.list_runs().unwrap(), vec![kept_run]);
        assert_eq!(
            texts(store.db(), "SELECT id FROM requests"),
            [format!("{}:keep-paint", kept.asset.id)]
        );
        assert_eq!(
            texts(store.db(), "SELECT asset_id FROM revisions"),
            [kept.asset.id.clone(), kept.asset.id.clone()]
        );
        assert_eq!(row_count(store.db(), "PRAGMA foreign_key_check"), 0);
        assert_json_eq(
            &changes.lock().unwrap()[0],
            &json!({ "type": "project-deleted", "projectId": project.id }),
        );
        app_error(store.get_project(&project.id), "NOT_FOUND", 404);
        app_error(store.get_asset(&variant.asset.id), "NOT_FOUND", 404);
        app_error(store.apply(&detail.asset.id, edit), "NOT_FOUND", 404);
        app_error(store.delete_project(&project.id), "NOT_FOUND", 404);
    }

    fn rolls_back_all_cleanup_and_emits_no_event_when_deletion_fails(target: &str) {
        let (mut store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" })).unwrap();
        let edit = request(
            &detail.revision.id,
            "retained-request",
            json!({ "runId": run.id }),
        );
        let painted = store.apply(&detail.asset.id, edit.clone()).unwrap();
        let variant = store
            .create_variant(&detail.asset.id, "Retained variant")
            .unwrap();
        let before = bundle_of(&store, &project.id);
        let changes = changes_of(&mut store);
        let table = if target == "asset" {
            "assets"
        } else {
            "projects"
        };
        store
            .db()
            .execute_batch(&format!("CREATE TRIGGER fail_delete BEFORE DELETE ON {table} BEGIN SELECT RAISE(ABORT, 'simulated deletion failure'); END;"))
            .unwrap();

        let failure = if target == "asset" {
            store.delete_asset(&detail.asset.id, None)
        } else {
            store.delete_project(&project.id)
        }
        .unwrap_err();
        assert!(
            failure.to_string().contains("simulated deletion failure"),
            "{failure}"
        );
        assert_json_eq(&bundle_of(&store, &project.id), &before);
        assert_eq!(store.get_asset(&variant.asset.id).unwrap(), variant);
        assert!(changes.lock().unwrap().is_empty());
        assert_eq!(
            parts(store.apply(&detail.asset.id, edit).unwrap()),
            parts(painted)
        );
    }

    #[test]
    fn rolls_back_all_cleanup_and_emits_no_event_when_asset_deletion_fails() {
        rolls_back_all_cleanup_and_emits_no_event_when_deletion_fails("asset");
    }

    #[test]
    fn rolls_back_all_cleanup_and_emits_no_event_when_project_deletion_fails() {
        rolls_back_all_cleanup_and_emits_no_event_when_deletion_fails("project");
    }
}

mod revision_summaries {
    use super::*;

    #[test]
    fn lists_newest_first_metadata_and_retrieves_historical_rasters_separately() {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" })).unwrap();
        let painted = store
            .apply(
                &detail.asset.id,
                request(
                    &detail.revision.id,
                    "history-summary",
                    json!({ "runId": run.id }),
                ),
            )
            .unwrap();
        let summaries = store.list_revision_summaries(&detail.asset.id).unwrap();
        assert_json_eq(
            &json!(summaries),
            &json!([summary_of(&painted.revision), summary_of(&detail.revision)]),
        );
        assert_eq!(
            store
                .get_revision(&detail.asset.id, Some(detail.revision.id.as_str()))
                .unwrap(),
            detail.revision
        );
        app_error(store.list_revision_summaries("missing"), "NOT_FOUND", 404);
    }

    #[test]
    fn persists_compact_summaries_on_creation_edits_restore_variants_and_project_import() {
        let (store, project, detail) = setup();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "persisted-summary", json!({})),
            )
            .unwrap();
        store.restore(&detail.asset.id, json!({ "revisionId": detail.revision.id, "expectedRevision": painted.revision.id, "requestId": "summary-restore" })).unwrap();
        store
            .create_variant(&detail.asset.id, "Summary variant")
            .unwrap();
        let imported = store.import_json(bundle_of(&store, &project.id)).unwrap();
        for project_id in [&project.id, &imported.id] {
            for asset in store.list_assets(project_id, None, None).unwrap() {
                let expected = store
                    .list_revisions(&asset.id)
                    .unwrap()
                    .iter()
                    .map(summary_of)
                    .collect::<Vec<_>>();
                assert_json_eq(
                    &json!(store.list_revision_summaries(&asset.id).unwrap()),
                    &json!(expected),
                );
            }
        }
        assert_eq!(
            texts(store.db(), "SELECT id FROM revisions WHERE summary IS NULL"),
            Vec::<String>::new()
        );
        let summaries = store.list_revision_summaries(&detail.asset.id).unwrap();
        store
            .db()
            .execute(
                "UPDATE revisions SET data=? WHERE asset_id=?",
                params![
                    "raster JSON is never parsed by the history listing",
                    detail.asset.id
                ],
            )
            .unwrap();
        assert_json_eq(
            &json!(store.list_revision_summaries(&detail.asset.id).unwrap()),
            &json!(summaries),
        );
    }

    #[test]
    fn atomically_migrates_a_legacy_database_backfills_summaries_once_and_preserves_revision_data_across_reopen()
     {
        let (_store, project, detail) = setup();
        let folder = TempDir::new("pixelator-store-");
        let path = folder.join("legacy.sqlite");
        {
            let legacy = Connection::open(&path).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE projects (id TEXT PRIMARY KEY, data TEXT NOT NULL);
      CREATE TABLE assets (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id), data TEXT NOT NULL);
      CREATE TABLE revisions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id), data TEXT NOT NULL);
      PRAGMA user_version=1;",
                )
                .unwrap();
            legacy
                .execute(
                    "INSERT INTO projects(id,data) VALUES(?,?)",
                    params![project.id, serde_json::to_string(&project).unwrap()],
                )
                .unwrap();
            legacy
                .execute(
                    "INSERT INTO assets(id,project_id,data) VALUES(?,?,?)",
                    params![
                        detail.asset.id,
                        project.id,
                        serde_json::to_string(&detail.asset).unwrap()
                    ],
                )
                .unwrap();
            legacy
                .execute(
                    "INSERT INTO revisions(id,asset_id,data) VALUES(?,?,?)",
                    params![detail.revision.id, detail.asset.id, "invalid JSON"],
                )
                .unwrap();
        }
        let path = path.to_str().unwrap();

        let Err(failure) = Store::open(path) else {
            panic!("the migration of invalid JSON succeeded")
        };
        assert!(failure.to_string().contains("malformed JSON"), "{failure}");
        {
            let failed = Connection::open(path).unwrap();
            assert_eq!(
                texts(&failed, "SELECT name FROM pragma_table_info('revisions')"),
                ["id", "asset_id", "data"]
            );
            assert_eq!(
                failed
                    .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                    .unwrap(),
                1
            );
            failed
                .execute(
                    "UPDATE revisions SET data=?",
                    [serde_json::to_string(&detail.revision).unwrap()],
                )
                .unwrap();
        }

        let migrated = open(path);
        assert_eq!(migrated.get_asset(&detail.asset.id).unwrap(), detail);
        assert_json_eq(
            &json!(migrated.list_revision_summaries(&detail.asset.id).unwrap()),
            &json!([summary_of(&detail.revision)]),
        );
        assert_eq!(
            migrated
                .db()
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            2
        );
        let row = |store: &Store| -> (Option<String>, rusqlite::types::Value) {
            store
                .db()
                .query_row("SELECT summary,data FROM revisions", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .unwrap()
        };
        let persisted = row(&migrated);
        drop(migrated);
        let reopened = open(path);
        assert_eq!(row(&reopened), persisted);
        assert_json_eq(
            &json!(reopened.list_revision_summaries(&detail.asset.id).unwrap()),
            &json!([summary_of(&detail.revision)]),
        );
    }
}

mod project_portability_and_revision_ownership {
    use super::*;

    #[test]
    fn round_trips_duplicate_layers_and_extended_fill_operations_without_changing_their_source() {
        let (store, project, detail) = setup();
        let result = store
            .apply(
                &detail.asset.id,
                request(
                    &detail.revision.id,
                    "layer-copy-and-fill",
                    json!({
                        "editScope": { "layerIds": ["body"], "allowLayerChanges": true },
                        "operations": [
                            { "op": "pixels", "layerId": "body", "points": [[1, 1, 1], [2, 1, 1]] },
                            { "op": "duplicate_layer", "layerId": "body", "id": "copy", "name": "Body variation" },
                            { "op": "fill", "layerId": "copy", "x": 0, "y": 0, "color": 2, "reference": "composite", "contiguous": false },
                        ],
                    }),
                ),
            )
            .unwrap();
        assert_eq!(
            cel(&result.revision.document, 0, 0)
                .iter()
                .copied()
                .filter(|&color| color != 0)
                .collect::<Vec<_>>(),
            [1, 1]
        );
        assert_eq!(
            cel(&result.revision.document, 1, 0)
                .iter()
                .filter(|&&color| color == 2)
                .count(),
            62
        );
        let imported = store.import_json(bundle_of(&store, &project.id)).unwrap();
        let copy = store
            .list_assets(&imported.id, None, None)
            .unwrap()
            .remove(0);
        let revision = store.get_asset(&copy.id).unwrap().revision;
        assert_eq!(revision.document, result.revision.document);
        assert_eq!(revision.operations, result.revision.operations);
    }

    #[test]
    fn can_repeatedly_import_a_project_whose_original_name_has_the_maximum_length() {
        let store = open(":memory:");
        let mut project = store
            .create_project(json!({ "name": "x".repeat(160) }))
            .unwrap();
        for _ in 0..3 {
            let previous_id = project.id.clone();
            project = store.import_json(bundle_of(&store, &previous_id)).unwrap();
            assert_ne!(project.id, previous_id);
            assert!(
                project.name.encode_utf16().count() <= 160,
                "{}",
                project.name
            );
            assert!(project.name.ends_with(" (Import)"), "{}", project.name);
            assert_eq!(store.get_project(&project.id).unwrap(), project);
        }
        assert_eq!(store.list_projects().unwrap().len(), 4);
    }

    #[test]
    fn round_trips_exact_layered_rasters_newest_first_history_lineage_and_source_variants_with_new_ids()
     {
        let (store, project, detail) = setup();
        let drawn = store
            .apply(
                &detail.asset.id,
                request(
                    &detail.revision.id,
                    "Draw body and weapon",
                    json!({
                        "editScope": { "layerIds": ["body"], "allowLayerChanges": true },
                        "operations": [
                            { "op": "pixels", "layerId": "body", "points": [[1, 1, 1], [2, 1, 2]] },
                            { "op": "add_layer", "id": "sword", "name": "Sword" },
                            { "op": "pixels", "layerId": "sword", "points": [[3, 1, 3], [4, 1, 3]] },
                        ],
                    }),
                ),
            )
            .unwrap();
        store
            .apply(
                &detail.asset.id,
                request(
                    &drawn.revision.id,
                    "Longer sword",
                    json!({
                        "editScope": { "layerIds": ["sword"], "rect": { "x": 3, "y": 1, "width": 3, "height": 1 } },
                        "operations": [{ "op": "pixels", "layerId": "sword", "points": [[5, 1, 3]] }],
                    }),
                ),
            )
            .unwrap();
        store
            .create_variant(&detail.asset.id, "Skeleton Elite")
            .unwrap();
        let bundle = store.export_project(&project.id).unwrap();
        let imported = store.import_json(json_of(&bundle)).unwrap();
        assert_ne!(imported.id, project.id);
        assert_eq!(imported.style, project.style);
        let copies = store.list_assets(&imported.id, None, None).unwrap();
        assert_eq!(copies.len(), 2);
        let history = |revisions: &[Revision]| {
            revisions
                .iter()
                .map(|revision| {
                    (
                        revision.document.clone(),
                        revision.label.clone(),
                        revision.operations.clone(),
                        revision.actor,
                        revision.created_at.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        for original in &bundle.assets {
            let copy = copies
                .iter()
                .find(|asset| asset.name == original.name)
                .unwrap();
            assert_ne!(copy.id, original.id);
            assert_eq!(copy.style, original.style);
            let before = store.list_revisions(&original.id).unwrap();
            let after = store.list_revisions(&copy.id).unwrap();
            assert_eq!(history(&after), history(&before));
            assert_eq!(after[0].id, copy.head_revision_id);
            let mut parents = after[1..]
                .iter()
                .map(|revision| Some(revision.id.clone()))
                .collect::<Vec<_>>();
            parents.push(None);
            assert_eq!(
                after
                    .iter()
                    .map(|revision| revision.parent_id.clone())
                    .collect::<Vec<_>>(),
                parents
            );
        }
        let named = |name: &str| copies.iter().find(|asset| asset.name == name).unwrap();
        assert_eq!(
            named("Skeleton Elite").source_asset_id.as_deref(),
            Some(named("Skeleton").id.as_str())
        );
    }

    #[test]
    fn retains_completed_artist_runs_and_remaps_their_reviewed_revision_ids_on_project_import() {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" })).unwrap();
        let result = store
            .apply(
                &detail.asset.id,
                request(
                    &detail.revision.id,
                    "Reviewed body",
                    json!({ "runId": run.id }),
                ),
            )
            .unwrap();
        store
            .inspected(&run.id, &detail.asset.id, &result.revision.id, None)
            .unwrap();
        store.record_review(&run.id, json!({ "revisionId": result.revision.id, "observations": "The silhouette is visible.", "issues": [] })).unwrap();
        store.finish_run(&run.id, RunStatus::Completed).unwrap();
        let imported = store.import_json(bundle_of(&store, &project.id)).unwrap();
        let copy = store
            .list_assets(&imported.id, None, None)
            .unwrap()
            .remove(0);
        let imported_runs = store.export_project(&imported.id).unwrap().runs;
        assert_eq!(imported_runs.len(), 1);
        let imported_run = &imported_runs[0];
        assert_ne!(imported_run.id, run.id);
        assert_match(
            &json_of(imported_run),
            &json!({
                "projectId": imported.id, "assetId": copy.id, "prompt": run.prompt, "status": "completed", "batchCount": 1,
                "inspectedRevisionId": copy.head_revision_id,
                "reviews": [{ "revisionId": copy.head_revision_id, "observations": "The silhouette is visible.", "issues": [] }],
            }),
        );
        assert_eq!(
            store
                .get_asset(&copy.id)
                .unwrap()
                .revision
                .run_id
                .as_deref(),
            Some(imported_run.id.as_str())
        );
    }

    #[test]
    fn rejects_foreign_revision_reads_and_restores_without_changing_either_asset() {
        let (store, project, detail) = setup();
        let foreign = store
            .create_asset(json!({ "projectId": project.id, "name": "Potion", "type": "item" }))
            .unwrap();
        app_error(
            store.get_revision(&detail.asset.id, Some(foreign.revision.id.as_str())),
            "WRONG_ASSET",
            400,
        );
        app_error(
            store.restore(&detail.asset.id, json!({ "revisionId": foreign.revision.id, "expectedRevision": detail.revision.id, "requestId": "foreign-restore" })),
            "WRONG_ASSET",
            400,
        );
        assert_eq!(store.get_asset(&detail.asset.id).unwrap(), detail);
        assert_eq!(store.get_asset(&foreign.asset.id).unwrap(), foreign);
    }

    fn rejects_an_imported_foreign_revision_atomically(target: &str) {
        let (store, project, detail) = setup();
        let foreign = store
            .create_asset(json!({ "projectId": project.id, "name": "Potion", "type": "item" }))
            .unwrap();
        let mut bundle = store.export_project(&project.id).unwrap();
        if target == "head" {
            bundle
                .assets
                .iter_mut()
                .find(|asset| asset.id == detail.asset.id)
                .unwrap()
                .head_revision_id = foreign.revision.id.clone();
        } else {
            bundle
                .revisions
                .iter_mut()
                .find(|revision| revision.id == detail.revision.id)
                .unwrap()
                .parent_id = Some(foreign.revision.id.clone());
        }
        app_error(store.import_json(json_of(&bundle)), "INVALID_IMPORT", 400);
        assert_eq!(store.list_projects().unwrap(), vec![project]);
        assert_eq!(store.get_asset(&detail.asset.id).unwrap(), detail);
    }

    #[test]
    fn rejects_an_imported_foreign_head_revision_atomically() {
        rejects_an_imported_foreign_revision_atomically("head");
    }

    #[test]
    fn rejects_an_imported_foreign_parent_revision_atomically() {
        rejects_an_imported_foreign_revision_atomically("parent");
    }
}

mod inspection_and_artist_run_completion {
    use super::*;

    #[test]
    fn requires_inspection_of_the_actual_current_revision_and_invalidates_review_after_a_manual_edit()
     {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw and review" })).unwrap();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "paint", json!({ "runId": run.id })),
            )
            .unwrap();
        let review = json!({ "revisionId": painted.revision.id, "observations": "Body is readable.", "issues": [] });
        app_error(
            store.record_review(&run.id, review.clone()),
            "INSPECTION_REQUIRED",
            400,
        );
        app_error(
            store.inspected(&run.id, &detail.asset.id, &detail.revision.id, None),
            "REVISION_CONFLICT",
            409,
        );
        store
            .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
            .unwrap();
        store.record_review(&run.id, review.clone()).unwrap();
        let changed = store
            .apply(
                &detail.asset.id,
                request(
                    &painted.revision.id,
                    "manual-edit",
                    json!({ "actor": "human" }),
                ),
            )
            .unwrap();
        app_error(
            store.record_review(&run.id, review.clone()),
            "INSPECTION_REQUIRED",
            400,
        );
        app_error(
            store.finish_run(&run.id, RunStatus::Completed),
            "REVIEW_REQUIRED",
            400,
        );
        store
            .inspected(&run.id, &detail.asset.id, &changed.revision.id, None)
            .unwrap();
        store
            .record_review(
                &run.id,
                merged(review, json!({ "revisionId": changed.revision.id })),
            )
            .unwrap();
        assert_eq!(
            store
                .finish_run(&run.id, RunStatus::Completed)
                .unwrap()
                .status,
            RunStatus::Completed
        );
    }

    #[test]
    fn allows_only_needs_review_when_the_final_visual_review_has_unresolved_issues() {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw body" })).unwrap();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "paint", json!({ "runId": run.id })),
            )
            .unwrap();
        store
            .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
            .unwrap();
        store
            .record_review(&run.id, json!({ "revisionId": painted.revision.id, "observations": "The body is present but equipment is missing.", "issues": ["Missing sword"] }))
            .unwrap();
        app_error(
            store.finish_run(&run.id, RunStatus::Completed),
            "NEEDS_REVIEW",
            400,
        );
        assert_eq!(
            store
                .finish_run(&run.id, RunStatus::NeedsReview)
                .unwrap()
                .status,
            RunStatus::NeedsReview
        );
    }

    #[test]
    fn does_not_complete_a_technically_valid_but_empty_asset() {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Empty draft" })).unwrap();
        store
            .inspected(&run.id, &detail.asset.id, &detail.revision.id, None)
            .unwrap();
        store.record_review(&run.id, json!({ "revisionId": detail.revision.id, "observations": "The canvas is transparent.", "issues": [] })).unwrap();
        app_error(
            store.finish_run(&run.id, RunStatus::Completed),
            "NEEDS_REVIEW",
            400,
        );
        assert_eq!(
            store
                .finish_run(&run.id, RunStatus::NeedsReview)
                .unwrap()
                .status,
            RunStatus::NeedsReview
        );
    }
}

mod documents_stored_before_animation_support {
    use super::*;

    /// The document as version 1 stored it: the first frame's rasters on the layers, no frames or tags.
    fn downgrade(document: &PixelDocument) -> Value {
        let mut value = json_of(document);
        let object = value.as_object_mut().unwrap();
        object.remove("frames");
        object.remove("tags");
        object.insert("schemaVersion".into(), json!(1));
        let layers = document
            .layers
            .iter()
            .map(|layer| {
                merged(
                    json_of(layer),
                    json!({ "pixels": document.frames[0].cels[layer.id.as_str()] }),
                )
            })
            .collect::<Vec<_>>();
        object.insert("layers".into(), json!(layers));
        value
    }

    #[test]
    fn reads_legacy_revisions_and_replayed_responses_as_single_frame_documents_and_keeps_editing_them()
     {
        let (store, _, detail) = setup();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "legacy-paint", json!({})),
            )
            .unwrap();
        for revision in [&detail.revision, &painted.revision] {
            let legacy = merged(
                json_of(revision),
                json!({ "document": downgrade(&revision.document) }),
            );
            store
                .db()
                .execute(
                    "UPDATE revisions SET data=? WHERE id=?",
                    params![legacy.to_string(), revision.id],
                )
                .unwrap();
        }
        let stored = texts(
            store.db(),
            "SELECT data FROM requests WHERE id LIKE '%:legacy-paint'",
        );
        assert_json_eq(
            &serde_json::from_str(&stored[0]).unwrap(),
            &json!({ "revisionId": painted.revision.id, "asset": painted.asset, "diff": json_of(&painted.diff) }),
        );
        // Requests saved before compact replay records held the whole response, including a version 1 document.
        let legacy_response = json!({
            "asset": json_of(&painted.asset),
            "revision": merged(json_of(&painted.revision), json!({ "document": downgrade(&painted.revision.document) })),
            "diff": json_of(&painted.diff),
        });
        store
            .db()
            .execute(
                "UPDATE requests SET data=? WHERE id LIKE '%:legacy-paint'",
                [legacy_response.to_string()],
            )
            .unwrap();
        let raw: String = store
            .db()
            .query_row(
                "SELECT data FROM revisions WHERE id=?",
                [&painted.revision.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&raw).unwrap()["document"]["schemaVersion"],
            1
        );

        assert_eq!(
            store.get_asset(&detail.asset.id).unwrap().revision,
            painted.revision
        );
        assert_eq!(
            store.list_revisions(&detail.asset.id).unwrap(),
            vec![painted.revision.clone(), detail.revision.clone()]
        );
        assert_eq!(
            parts(
                store
                    .apply(
                        &detail.asset.id,
                        request(&detail.revision.id, "legacy-paint", json!({}))
                    )
                    .unwrap()
            ),
            parts(painted.clone())
        );
        let next = store
            .apply(&detail.asset.id, request(&painted.revision.id, "after-legacy", json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 3, 2]] }] })))
            .unwrap();
        assert_eq!(next.revision.document.schema_version, 2);
        assert_eq!(cel(&next.revision.document, 0, 0)[3 * 8 + 3], 2);
        assert_eq!(cel(&next.revision.document, 0, 0)[9], 1);
        let restored = store
            .restore(&detail.asset.id, json!({ "revisionId": detail.revision.id, "expectedRevision": next.revision.id, "requestId": "restore-legacy" }))
            .unwrap();
        assert_eq!(restored.revision.document, detail.revision.document);
    }

    #[test]
    fn imports_version_1_project_bundles_with_legacy_documents() {
        let (store, project, detail) = setup();
        store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "bundle-paint", json!({})),
            )
            .unwrap();
        let bundle = store.export_project(&project.id).unwrap();
        let revisions = bundle
            .revisions
            .iter()
            .map(|revision| {
                merged(
                    json_of(revision),
                    json!({ "document": downgrade(&revision.document) }),
                )
            })
            .collect::<Vec<_>>();
        let legacy = merged(
            json_of(&bundle),
            json!({ "schemaVersion": 1, "revisions": revisions }),
        );
        let imported = store.import_json(legacy).unwrap();
        let copy = store
            .list_assets(&imported.id, None, None)
            .unwrap()
            .remove(0);
        assert_eq!(
            store.get_asset(&copy.id).unwrap().revision.document,
            store.get_asset(&detail.asset.id).unwrap().revision.document
        );
        assert_eq!(
            store
                .list_revisions(&copy.id)
                .unwrap()
                .iter()
                .map(|revision| revision.document.schema_version)
                .collect::<Vec<_>>(),
            [2, 2]
        );
    }

    #[test]
    fn creates_animated_assets_with_named_frames_and_tags() {
        let (store, project, _) = setup();
        let detail = store
            .create_asset(json!({
                "projectId": project.id, "name": "Walker", "type": "character", "width": 4, "height": 4,
                "frames": [{ "id": "walk_1", "durationMs": 120 }, { "id": "walk_2" }],
                "animationTags": [{ "name": "walk", "from": 0, "to": 1, "direction": "pingpong" }],
            }))
            .unwrap();
        assert_eq!(
            detail
                .revision
                .document
                .frames
                .iter()
                .map(|frame| (frame.id.as_str(), frame.duration_ms))
                .collect::<Vec<_>>(),
            [("walk_1", 120), ("walk_2", 100)]
        );
        assert_json_eq(
            &json_of(&detail.revision.document.tags),
            &json!([{ "name": "walk", "from": 0, "to": 1, "direction": "pingpong", "loop": true }]),
        );
        let failure = store
            .create_asset(json!({ "projectId": project.id, "name": "Bad", "type": "item", "frames": [{ "id": "a" }], "animationTags": [{ "name": "x", "from": 0, "to": 4 }] }))
            .unwrap_err();
        assert!(failure.to_string().contains("INVALID_TAGS"), "{failure}");
        let variant = store
            .create_variant(&detail.asset.id, "Walker copy")
            .unwrap();
        assert_eq!(
            variant.revision.document.frames,
            detail.revision.document.frames
        );
    }
}

mod packed_revision_storage {
    use super::*;

    fn kind(store: &Store, id: &str) -> String {
        store
            .db()
            .query_row(
                "SELECT typeof(data) AS kind FROM revisions WHERE id=?",
                [id],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn stores_revisions_compressed_and_reads_them_back_exactly_after_a_restart() {
        let folder = TempDir::new("pixelator-store-");
        let path = folder.join("pixelator.sqlite");
        let path = path.to_str().unwrap();
        let (store, _, detail) = setup_in(open(path));
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "packed", json!({})),
            )
            .unwrap();
        assert_eq!(
            [
                kind(&store, &detail.revision.id),
                kind(&store, &painted.revision.id)
            ],
            ["blob", "blob"]
        );
        drop(store);
        let reopened = open(path);
        assert_eq!(
            reopened.get_asset(&detail.asset.id).unwrap().revision,
            painted.revision
        );
        assert_eq!(
            reopened.list_revisions(&detail.asset.id).unwrap(),
            vec![painted.revision.clone(), detail.revision.clone()]
        );
        assert_eq!(
            reopened
                .export_asset(&detail.asset.id)
                .unwrap()
                .revisions
                .len(),
            2
        );
    }

    #[test]
    fn keeps_reading_plain_text_revisions_and_packs_them_on_request_without_changing_their_content()
    {
        let (store, _, detail) = setup();
        let frames = (0..4)
            .map(|index| json!({ "id": format!("f{index}") }))
            .collect::<Vec<_>>();
        let big = store.create_asset(json!({ "projectId": detail.asset.project_id, "name": "Banner", "type": "prop", "width": 256, "height": 128, "frames": frames })).unwrap();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "plain", json!({})),
            )
            .unwrap();
        let revisions = [
            detail.revision.clone(),
            painted.revision.clone(),
            big.revision.clone(),
        ];
        for revision in &revisions {
            store
                .db()
                .execute(
                    "UPDATE revisions SET data=? WHERE id=?",
                    params![serde_json::to_string(revision).unwrap(), revision.id],
                )
                .unwrap();
        }
        assert_eq!(
            revisions
                .iter()
                .map(|revision| kind(&store, &revision.id))
                .collect::<Vec<_>>(),
            ["text", "text", "text"]
        );
        assert_eq!(
            store.get_asset(&detail.asset.id).unwrap().revision,
            painted.revision
        );
        let (packed, bytes_before, bytes_after) = store.compact().unwrap();
        assert_eq!(packed, 3);
        assert!(
            (bytes_after as f64) < bytes_before as f64 / 4.0,
            "{bytes_after} of {bytes_before} bytes"
        );
        assert_eq!(
            revisions
                .iter()
                .map(|revision| kind(&store, &revision.id))
                .collect::<Vec<_>>(),
            ["blob", "blob", "blob"]
        );
        assert_eq!(
            store.list_revisions(&detail.asset.id).unwrap(),
            vec![painted.revision.clone(), detail.revision.clone()]
        );
        assert_eq!(
            store.get_asset(&big.asset.id).unwrap().revision,
            big.revision
        );
        assert_eq!(store.compact().unwrap().0, 0);
        let after = store
            .apply(&detail.asset.id, request(&painted.revision.id, "after-compact", json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 3, 2]] }] })))
            .unwrap();
        assert_eq!(
            after.revision.parent_id.as_deref(),
            Some(painted.revision.id.as_str())
        );
    }
}

mod run_quality_review_budget_and_partial_inspections {
    use super::*;

    #[test]
    fn sizes_the_review_and_batch_budget_by_the_requested_quality() {
        let (store, project, detail) = setup();
        assert_match(
            &run_limits_json(),
            &json!({ "draft": { "reviews": 2, "batches": 40 }, "standard": { "reviews": 4, "batches": 120, "targetMinutes": 10 }, "polished": { "reviews": 8, "batches": 400, "targetMinutes": null } }),
        );
        let standard = store
            .start_run(
                json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Default" }),
            )
            .unwrap();
        assert_eq!(standard.quality, None);
        assert_json_eq(
            &run_budget(&standard),
            &json!({ "quality": "standard", "reviews": { "used": 0, "max": 4 }, "batches": { "used": 0, "max": 120 }, "targetMinutes": 10 }),
        );
        store
            .finish_run(&standard.id, RunStatus::Cancelled)
            .unwrap();
        assert!(
            store
                .start_run(
                    json!({ "projectId": project.id, "prompt": "Bad", "quality": "perfect" })
                )
                .is_err()
        );

        let draft = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Quick sketch", "quality": "draft" })).unwrap();
        let mut head = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "draft-1", json!({ "runId": draft.id })),
            )
            .unwrap();
        let review = |head: &ApplyResult| {
            store.inspected(&draft.id, &detail.asset.id, &head.revision.id, None)?;
            store.record_review(&draft.id, json!({ "revisionId": head.revision.id, "observations": "Looked at it.", "issues": [], "reviewer": "independent" }))
        };
        review(&head).unwrap();
        head = store
            .apply(&detail.asset.id, request(&head.revision.id, "draft-2", json!({ "runId": draft.id, "operations": [{ "op": "pixels", "layerId": "body", "points": [[4, 4, 2]] }] })))
            .unwrap();
        assert_eq!(
            review(&head)
                .unwrap()
                .reviews
                .iter()
                .map(|item| item.reviewer)
                .collect::<Vec<_>>(),
            [Some(Reviewer::Independent), Some(Reviewer::Independent)]
        );
        let failure = review(&head).unwrap_err();
        assert_eq!(
            (failure.code.as_str(), failure.message.as_str()),
            (
                "RUN_LIMIT",
                "At most one first review and 1 correction rounds for a draft run."
            )
        );
        app_error(
            store.apply(
                &detail.asset.id,
                request(&head.revision.id, "draft-3", json!({ "runId": draft.id })),
            ),
            "RUN_LIMIT",
            400,
        );
        assert_match(
            &json_of(&store.finish_run(&draft.id, RunStatus::Completed).unwrap()),
            &json!({ "status": "completed", "quality": "draft" }),
        );

        let polished = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Best result", "quality": "polished" })).unwrap();
        for round in 0..5 {
            head = store
                .apply(
                    &detail.asset.id,
                    request(&head.revision.id, &format!("polish-{round}"), json!({ "runId": polished.id, "operations": [{ "op": "pixels", "layerId": "body", "points": [[round, 6, 1]] }] })),
                )
                .unwrap();
            store
                .inspected(&polished.id, &detail.asset.id, &head.revision.id, None)
                .unwrap();
            store.record_review(&polished.id, json!({ "revisionId": head.revision.id, "observations": format!("Round {round}."), "issues": [] })).unwrap();
        }
        assert_match(
            &run_budget(&store.get_run(&polished.id).unwrap()),
            &json!({ "quality": "polished", "reviews": { "used": 5, "max": 8 }, "batches": { "used": 5, "max": 400 } }),
        );
    }

    #[test]
    fn adds_up_the_frames_inspected_for_one_revision_and_starts_over_after_an_edit() {
        let (store, project, _) = setup();
        let run = store
            .start_run(json!({ "projectId": project.id, "prompt": "Long animation" }))
            .unwrap();
        let created = store
            .create_asset(json!({ "projectId": project.id, "runId": run.id, "name": "Walk", "type": "character", "width": 4, "height": 4, "frames": [{ "id": "a" }, { "id": "b" }, { "id": "c" }] }))
            .unwrap();
        let drawn = store
            .apply(
                &created.asset.id,
                json!({ "expectedRevision": created.revision.id, "requestId": "walk", "runId": run.id, "actor": "agent", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "pixels", "layerId": "body", "frameIds": "all", "points": [[1, 1, 1]] }] }),
            )
            .unwrap();
        let inspected = |revision_id: &str, frame_ids: Option<&[&str]>| {
            let frame_ids = frame_ids.map(strings);
            let seen = store
                .inspected(
                    &run.id,
                    &created.asset.id,
                    revision_id,
                    frame_ids.as_deref(),
                )
                .unwrap();
            (seen.inspected_frame_ids, seen.missing_frame_ids)
        };
        assert_eq!(
            inspected(&drawn.revision.id, Some(&["c"])),
            (strings(&["c"]), strings(&["a", "b"]))
        );
        assert_eq!(
            inspected(&drawn.revision.id, Some(&["a", "c"])),
            (strings(&["a", "c"]), strings(&["b"]))
        );
        store.record_review(&run.id, json!({ "revisionId": drawn.revision.id, "observations": "Two of three frames.", "issues": [] })).unwrap();
        app_error(
            store.finish_run(&run.id, RunStatus::Completed),
            "REVIEW_REQUIRED",
            400,
        );
        assert_eq!(
            inspected(&drawn.revision.id, Some(&["b"])),
            (strings(&["a", "b", "c"]), Vec::new())
        );
        let edited = store
            .apply(
                &created.asset.id,
                json!({ "expectedRevision": drawn.revision.id, "requestId": "walk-2", "runId": run.id, "actor": "agent", "editScope": { "layerIds": ["body"], "frameIds": ["a"] }, "operations": [{ "op": "pixels", "layerId": "body", "points": [[2, 2, 1]] }] }),
            )
            .unwrap();
        assert_eq!(store.get_run(&run.id).unwrap().inspected_frame_ids, None);
        assert_eq!(
            inspected(&edited.revision.id, Some(&["a"])),
            (strings(&["a"]), strings(&["b", "c"]))
        );
        assert_eq!(
            inspected(&edited.revision.id, None),
            (strings(&["a", "b", "c"]), Vec::new())
        );
        store.record_review(&run.id, json!({ "revisionId": edited.revision.id, "observations": "All frames.", "issues": [] })).unwrap();
        assert_eq!(
            store
                .finish_run(&run.id, RunStatus::Completed)
                .unwrap()
                .status,
            RunStatus::Completed
        );
    }

    #[test]
    fn round_trips_quality_and_reviewer_through_a_project_export() {
        let (store, project, detail) = setup();
        let run = store.start_run(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Polish", "quality": "polished" })).unwrap();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "paint", json!({ "runId": run.id })),
            )
            .unwrap();
        store
            .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
            .unwrap();
        store.record_review(&run.id, json!({ "revisionId": painted.revision.id, "observations": "Fresh eyes.", "issues": [], "reviewer": "independent" })).unwrap();
        store.finish_run(&run.id, RunStatus::Completed).unwrap();
        let text = serde_json::to_string(&store.export_project(&project.id).unwrap()).unwrap();
        let imported = store
            .import_json(serde_json::from_str(&text).unwrap())
            .unwrap();
        let run = store
            .list_runs()
            .unwrap()
            .into_iter()
            .find(|item| item.project_id == imported.id)
            .unwrap();
        assert_match(
            &json_of(&run),
            &json!({ "quality": "polished", "status": "completed", "reviews": [{ "reviewer": "independent" }] }),
        );
    }
}

mod project_style_inheritance_and_restores_by_agents {
    use super::*;

    #[test]
    fn hands_palette_roles_to_assets_that_use_the_project_palette_and_keeps_the_chosen_perspective_for_every_asset_type()
     {
        let (store, project, _) = setup();
        let inherited = store
            .create_asset(json!({ "projectId": project.id, "name": "Rock", "type": "prop" }))
            .unwrap();
        assert_eq!(
            inherited.revision.document.palette_names,
            project.style.palette_names
        );
        assert_eq!(inherited.revision.document.ramps, project.style.ramps);
        assert_match(
            &json_of(&inherited.asset.style),
            &json!({ "perspective": "front", "paletteNames": project.style.palette_names }),
        );
        let own = store
            .create_asset(json!({ "projectId": project.id, "name": "Gem", "type": "item", "palette": ["#00000000", "#112233", "#445566"], "paletteNames": ["", "gem dark"], "ramps": [{ "name": "gem", "indices": [1, 2] }] }))
            .unwrap();
        assert_match(
            &json_of(&own.revision.document),
            &json!({ "paletteNames": ["", "gem dark", ""], "ramps": [{ "name": "gem", "indices": [1, 2] }] }),
        );
        let bare = store.create_asset(json!({ "projectId": project.id, "name": "Coin", "type": "item", "palette": ["#00000000", "#FFCC00"] })).unwrap();
        assert_eq!(bare.revision.document.palette_names, None);
        assert_eq!(bare.asset.style.palette_names, None);

        let mut style = merged(
            json_of(&project.style),
            json!({ "perspective": "top-down", "ramps": [{ "name": "night", "indices": [1, 2, 3] }] }),
        );
        style.as_object_mut().unwrap().remove("paletteNames");
        store
            .update_project(&project.id, json!({ "style": style }))
            .unwrap();
        let tile = store
            .create_asset(json!({ "projectId": project.id, "name": "Grass", "type": "prop" }))
            .unwrap();
        assert_eq!(tile.asset.style.perspective, Perspective::TopDown);
        assert_eq!(tile.revision.document.palette_names, None);
        assert_json_eq(
            &json_of(&tile.revision.document.ramps),
            &json!([{ "name": "night", "indices": [1, 2, 3] }]),
        );
        assert_eq!(
            store
                .create_asset(
                    json!({ "projectId": project.id, "name": "Hero", "type": "character" })
                )
                .unwrap()
                .asset
                .style
                .perspective,
            Perspective::TopDown
        );
        assert!(store.update_project(&project.id, json!({ "style": merged(json_of(&project.style), json!({ "perspective": "bird" })) })).is_err());
        let failure = store
            .update_project(
                &project.id,
                json!({ "style": merged(json_of(&project.style), json!({ "ramps": [{ "name": "broken", "indices": [1, 32] }, { "name": "broken", "indices": [1, 2] }] })) }),
            )
            .unwrap_err();
        assert!(
            failure.to_string().contains("INVALID_PALETTE_NAMES"),
            "{failure}"
        );
        let variant = store
            .create_variant(&inherited.asset.id, "Mossy rock")
            .unwrap();
        assert_eq!(
            variant.revision.document.palette_names,
            inherited.revision.document.palette_names
        );
    }

    #[test]
    fn copies_a_region_from_another_stored_asset_and_records_who_restored_a_revision() {
        let (store, project, detail) = setup();
        let painted = store
            .apply(
                &detail.asset.id,
                request(&detail.revision.id, "source", json!({})),
            )
            .unwrap();
        let target = store.create_asset(json!({ "projectId": project.id, "name": "Scene", "type": "prop", "width": 12, "height": 8 })).unwrap();
        let stamped = store
            .apply(
                &target.asset.id,
                json!({ "expectedRevision": target.revision.id, "requestId": "reuse", "actor": "agent", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "stamp", "layerId": "body", "sourceAssetId": detail.asset.id, "dx": 6, "dy": 2 }] }),
            )
            .unwrap();
        assert_match(
            &json_of(&stamped.diff),
            &json!({ "changedPixels": 2, "boundingBox": { "x": 7, "y": 3, "width": 2, "height": 1 } }),
        );
        let failure = store
            .apply(
                &target.asset.id,
                json!({ "expectedRevision": stamped.revision.id, "requestId": "missing", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "stamp", "layerId": "body", "sourceAssetId": "asset_missing" }] }),
            )
            .unwrap_err();
        assert_eq!(
            (
                failure.code.as_str(),
                failure.status,
                failure.operation_index
            ),
            ("NOT_FOUND", 404, Some(0))
        );
        assert!(
            failure.message.contains("operations[0] (stamp)"),
            "{failure}"
        );
        assert_eq!(
            store.get_asset(&target.asset.id).unwrap().revision.id,
            stamped.revision.id
        );

        let by_agent = store
            .restore(&detail.asset.id, json!({ "revisionId": detail.revision.id, "expectedRevision": painted.revision.id, "requestId": "undo-agent", "actor": "agent" }))
            .unwrap();
        assert_match(
            &json_of(&by_agent.revision),
            &json!({ "actor": "agent", "label": "Restored: Asset created" }),
        );
        let by_human = store.restore(&detail.asset.id, json!({ "revisionId": painted.revision.id, "expectedRevision": by_agent.revision.id, "requestId": "undo-human" })).unwrap();
        assert_match(
            &json_of(&by_human.revision),
            &json!({ "actor": "human", "label": "Restored: source" }),
        );
    }
}
