//! How revisions are stored: summaries, packing, and databases of older versions.
use super::*;

#[test]
fn lists_newest_first_metadata_and_retrieves_historical_rasters_separately() {
    let (store, project, detail) = setup();
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" }))).unwrap();
    let painted = store
        .apply(
            &detail.asset.id,
            read(request(
                &detail.revision.id,
                "history-summary",
                json!({ "runId": run.id }),
            )),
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
            read(request(&detail.revision.id, "persisted-summary", json!({}))),
        )
        .unwrap();
    store.restore(&detail.asset.id, read(json!({ "revisionId": detail.revision.id, "expectedRevision": painted.revision.id, "requestId": "summary-restore" }))).unwrap();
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
            read(request(&detail.revision.id, "packed", json!({}))),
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
fn keeps_reading_plain_text_revisions_and_packs_them_on_request_without_changing_their_content() {
    let (store, _, detail) = setup();
    let frames = (0..4)
        .map(|index| json!({ "id": format!("f{index}") }))
        .collect::<Vec<_>>();
    let big = store.create_asset(read(json!({ "projectId": detail.asset.project_id, "name": "Banner", "type": "prop", "width": 256, "height": 128, "frames": frames }))).unwrap();
    let painted = store
        .apply(
            &detail.asset.id,
            read(request(&detail.revision.id, "plain", json!({}))),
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
        .apply(&detail.asset.id, read(request(&painted.revision.id, "after-compact", json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 3, 2]] }] }))))
        .unwrap();
    assert_eq!(
        after.revision.parent_id.as_deref(),
        Some(painted.revision.id.as_str())
    );
}

#[test]
fn reads_legacy_revisions_and_replayed_responses_as_single_frame_documents_and_keeps_editing_them()
{
    let (store, _, detail) = setup();
    let painted = store
        .apply(
            &detail.asset.id,
            read(request(&detail.revision.id, "legacy-paint", json!({}))),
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
                    read(request(&detail.revision.id, "legacy-paint", json!({})))
                )
                .unwrap()
        ),
        parts(painted.clone())
    );
    let next = store
        .apply(&detail.asset.id, read(request(&painted.revision.id, "after-legacy", json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[3, 3, 2]] }] }))))
        .unwrap();
    assert_eq!(next.revision.document.schema_version, 2);
    assert_eq!(cel(&next.revision.document, 0, 0)[3 * 8 + 3], 2);
    assert_eq!(cel(&next.revision.document, 0, 0)[9], 1);
    let restored = store
        .restore(&detail.asset.id, read(json!({ "revisionId": detail.revision.id, "expectedRevision": next.revision.id, "requestId": "restore-legacy" })))
        .unwrap();
    assert_eq!(restored.revision.document, detail.revision.document);
}
