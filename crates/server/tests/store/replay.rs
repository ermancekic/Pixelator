//! Repeated requests, and writes that fail halfway.
use super::*;

#[test]
fn reloads_exact_documents_history_and_requests_while_interrupting_an_unfinished_run() {
    let folder = TempDir::new("pixelator-store-");
    let path = folder.join("project.sqlite");
    let path = path.to_str().unwrap();
    let (store, project, detail) = setup_in(open(path));
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw the skeleton" }))).unwrap();
    let edit = request(
        &detail.revision.id,
        "durable-paint",
        json!({ "runId": run.id }),
    );
    let painted = store.apply(&detail.asset.id, read(edit.clone())).unwrap();
    store
        .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
        .unwrap();
    store.record_review(&run.id, read(json!({ "revisionId": painted.revision.id, "observations": "The body is visible; the sword is unfinished.", "issues": ["Add sword"] }))).unwrap();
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
        parts(reopened.apply(&detail.asset.id, read(edit)).unwrap()),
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
    let asset = store.update_asset(id, read(update.clone())).unwrap();
    assert_eq!(store.update_asset(id, read(update)).unwrap(), asset);
    assert_eq!(
        store
            .update_asset(id, read(json!({ "tags": ["enemy"] })))
            .unwrap(),
        asset
    );
    assert_eq!(events.lock().unwrap().len(), 1);

    let run = store
        .start_run(read(
            json!({ "projectId": project.id, "assetId": id, "prompt": "Check" }),
        ))
        .unwrap();
    let inspect = || {
        store
            .inspected(&run.id, id, &detail.revision.id, None)
            .unwrap()
    };
    inspect();
    store
        .start_run(read(json!({ "projectId": project.id, "prompt": "Next" })))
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
    let first = store.apply(id, read(edit.clone())).unwrap();
    store
        .apply(
            id,
            read(request(
                &first.revision.id,
                "resize",
                json!({
                    "editScope": { "layerIds": ["body"], "allowLayerChanges": true },
                    "operations": [{ "op": "resize_canvas", "width": 12, "height": 10 }]
                }),
            )),
        )
        .unwrap();
    store
        .update_asset(id, read(json!({"name":"Renamed","tags":["later"]})))
        .unwrap();
    assert_eq!(
        parts(store.apply(id, read(edit.clone())).unwrap()),
        parts(first)
    );

    store
        .db()
        .execute("UPDATE requests SET data=json_remove(data,'$.asset')", [])
        .unwrap();
    let legacy = store.apply(id, read(edit)).unwrap();
    assert_eq!(
        (legacy.asset.style.width, legacy.asset.style.height),
        (8, 8)
    );
}

#[test]
fn replays_a_successful_request_before_checking_its_now_stale_revision_and_rejects_changed_payloads()
 {
    let (store, _, detail) = setup();
    let first_request = request(&detail.revision.id, "first", json!({}));
    let first = store
        .apply(&detail.asset.id, read(first_request.clone()))
        .unwrap();
    let second = store
        .apply(&detail.asset.id, read(request(&first.revision.id, "second", json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 1, 2]] }] }))))
        .unwrap();
    assert_eq!(
        parts(
            store
                .apply(&detail.asset.id, read(first_request.clone()))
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
            read(merged(first_request, json!({ "label": "altered payload" }))),
        ),
        "IDEMPOTENCY_CONFLICT",
        409,
    );
    app_error(
        store.apply(
            &detail.asset.id,
            read(request(&detail.revision.id, "new-but-stale", json!({}))),
        ),
        "REVISION_CONFLICT",
        409,
    );
    assert_eq!(
        store.get_asset(&detail.asset.id).unwrap().revision.id,
        second.revision.id
    );
}

#[test]
fn rolls_back_raster_history_and_run_bookkeeping_when_a_late_database_write_fails() {
    let (store, project, detail) = setup();
    let run = store
        .start_run(read(
            json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw body" }),
        ))
        .unwrap();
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

    let failure = store
        .apply(&detail.asset.id, read(edit.clone()))
        .unwrap_err();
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
    let result = store.apply(&detail.asset.id, read(edit)).unwrap();
    assert_eq!(cel(&result.revision.document, 0, 0)[9], 1);
    assert_eq!(store.get_run(&run.id).unwrap().batch_count, 1);
    assert_eq!(store.get_run(&run.id).unwrap().inspected_revision_id, None);
    assert_eq!(store.list_revisions(&detail.asset.id).unwrap().len(), 2);
}

#[test]
fn does_not_leave_an_asset_or_update_a_run_when_creation_uses_another_projects_run() {
    let (store, project, _) = setup();
    let other = store
        .create_project(read(json!({ "name": "Another project" })))
        .unwrap();
    let run = store
        .start_run(read(
            json!({ "projectId": other.id, "prompt": "Other task" }),
        ))
        .unwrap();
    let before = store.list_assets(&project.id, None, None).unwrap();
    app_error(store.create_asset(read(json!({ "projectId": project.id, "name": "Must roll back", "type": "item", "runId": run.id }))), "RUN_ASSET", 400);
    assert_eq!(store.list_assets(&project.id, None, None).unwrap(), before);
    assert_eq!(store.get_run(&run.id).unwrap(), run);
}

#[test]
fn forgets_all_but_the_latest_requests_of_an_asset_without_applying_an_old_one_again() {
    let (store, project, detail) = setup();
    let id = &detail.asset.id;
    let other = store
        .create_asset(read(
            json!({ "projectId": project.id, "name": "Other", "type": "item", "width": 8, "height": 8 }),
        ))
        .unwrap();
    let layer = &other.revision.document.layers[0].id;
    let kept = request(
        &other.revision.id,
        "kept",
        json!({ "editScope": { "layerIds": [layer] }, "operations": [{ "op": "pixels", "layerId": layer, "points": [[0, 0, 1]] }] }),
    );
    let kept_result = store.apply(&other.asset.id, read(kept.clone())).unwrap();
    let first = request(&detail.revision.id, "paint-0", json!({}));
    let mut head = store.apply(id, read(first.clone())).unwrap().revision.id;
    let mut last = Value::Null;
    for i in 1..=100 {
        last = request(
            &head,
            &format!("paint-{i}"),
            json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 3, i % 2 + 1]] }] }),
        );
        head = store.apply(id, read(last.clone())).unwrap().revision.id;
    }
    assert_eq!(row_count(store.db(), "SELECT id FROM requests"), 101);
    app_error(store.apply(id, read(first)), "REVISION_CONFLICT", 409);
    assert_eq!(store.apply(id, read(last)).unwrap().revision.id, head);
    assert_eq!(store.get_asset(id).unwrap().revision.id, head);
    // Another asset keeps its own.
    assert_eq!(
        parts(store.apply(&other.asset.id, read(kept)).unwrap()),
        parts(kept_result)
    );
}
