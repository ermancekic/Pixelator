//! Deleting assets and projects with everything that depends on them.
use super::*;

#[test]
fn removes_asset_history_replay_requests_and_attached_runs_while_retaining_independent_variants() {
    let (mut store, project, detail) = setup();
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" }))).unwrap();
    let edit = request(
        &detail.revision.id,
        "delete-paint",
        json!({ "runId": run.id }),
    );
    let painted = store.apply(&detail.asset.id, read(edit.clone())).unwrap();
    store.restore(&detail.asset.id, read(json!({ "revisionId": detail.revision.id, "expectedRevision": painted.revision.id, "requestId": "delete-restore" }))).unwrap();
    let variant = store
        .create_variant(&detail.asset.id, "Independent variant")
        .unwrap();
    let project_run = store
        .start_run(read(
            json!({ "projectId": project.id, "prompt": "Another task" }),
        ))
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
    app_error(store.apply(&detail.asset.id, read(edit)), "NOT_FOUND", 404);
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
    store.apply(&detail.asset.id, read(edit.clone())).unwrap();
    let variant = store.create_variant(&detail.asset.id, "Variant").unwrap();
    store.start_run(read(json!({ "projectId": project.id, "assetId": variant.asset.id, "prompt": "Draw variant" }))).unwrap();
    store
        .start_run(read(
            json!({ "projectId": project.id, "prompt": "Unassigned task" }),
        ))
        .unwrap();
    let other = store
        .create_project(read(json!({ "name": "Keep project" })))
        .unwrap();
    let kept = store.create_asset(read(json!({ "projectId": other.id, "name": "Keep asset", "type": "item", "width": 8, "height": 8 }))).unwrap();
    let kept_run = store
        .start_run(read(
            json!({ "projectId": other.id, "assetId": kept.asset.id, "prompt": "Keep task" }),
        ))
        .unwrap();
    let kept_request = request(&kept.revision.id, "keep-paint", json!({}));
    let kept_result = store
        .apply(&kept.asset.id, read(kept_request.clone()))
        .unwrap();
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
        parts(store.apply(&kept.asset.id, read(kept_request)).unwrap()),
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
    app_error(store.apply(&detail.asset.id, read(edit)), "NOT_FOUND", 404);
    app_error(store.delete_project(&project.id), "NOT_FOUND", 404);
}

fn rolls_back_all_cleanup_and_emits_no_event_when_deletion_fails(target: &str) {
    let (mut store, project, detail) = setup();
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" }))).unwrap();
    let edit = request(
        &detail.revision.id,
        "retained-request",
        json!({ "runId": run.id }),
    );
    let painted = store.apply(&detail.asset.id, read(edit.clone())).unwrap();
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
        parts(store.apply(&detail.asset.id, read(edit)).unwrap()),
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
