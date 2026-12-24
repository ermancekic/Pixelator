//! Project files: what an import keeps, gives new IDs and refuses.
use super::*;

#[test]
fn maximum_length_labels_round_trip_after_restore_including_legacy_bundles() {
    let (store, project, detail) = setup();
    let id = &detail.asset.id;
    let label = format!("{}💎{}", "x".repeat(289), "y".repeat(9));
    let painted = store
        .apply(
            id,
            read(request(&detail.revision.id, "long", json!({"label":label}))),
        )
        .unwrap();
    let restored = store.restore(id, read(json!({
        "revisionId": painted.revision.id, "expectedRevision": painted.revision.id, "requestId": "restore"
    }))).unwrap();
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
fn round_trips_duplicate_layers_and_extended_fill_operations_without_changing_their_source() {
    let (store, project, detail) = setup();
    let result = store
        .apply(
            &detail.asset.id,
            read(request(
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
            )),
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
        .create_project(read(json!({ "name": "x".repeat(160) })))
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
            read(request(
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
            )),
        )
        .unwrap();
    store
        .apply(
            &detail.asset.id,
            read(request(
                &drawn.revision.id,
                "Longer sword",
                json!({
                    "editScope": { "layerIds": ["sword"], "rect": { "x": 3, "y": 1, "width": 3, "height": 1 } },
                    "operations": [{ "op": "pixels", "layerId": "sword", "points": [[5, 1, 3]] }],
                }),
            )),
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
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw skeleton" }))).unwrap();
    let result = store
        .apply(
            &detail.asset.id,
            read(request(
                &detail.revision.id,
                "Reviewed body",
                json!({ "runId": run.id }),
            )),
        )
        .unwrap();
    store
        .inspected(&run.id, &detail.asset.id, &result.revision.id, None)
        .unwrap();
    store.record_review(&run.id, read(json!({ "revisionId": result.revision.id, "observations": "The silhouette is visible.", "issues": [] }))).unwrap();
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
fn round_trips_quality_and_reviewer_through_a_project_export() {
    let (store, project, detail) = setup();
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Polish", "quality": "polished" }))).unwrap();
    let painted = store
        .apply(
            &detail.asset.id,
            read(request(
                &detail.revision.id,
                "paint",
                json!({ "runId": run.id }),
            )),
        )
        .unwrap();
    store
        .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
        .unwrap();
    store.record_review(&run.id, read(json!({ "revisionId": painted.revision.id, "observations": "Fresh eyes.", "issues": [], "reviewer": "independent" }))).unwrap();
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

#[test]
fn imports_version_1_project_bundles_with_legacy_documents() {
    let (store, project, detail) = setup();
    store
        .apply(
            &detail.asset.id,
            read(request(&detail.revision.id, "bundle-paint", json!({}))),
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

fn rejects_an_imported_foreign_revision_atomically(target: &str) {
    let (store, project, detail) = setup();
    let foreign = store
        .create_asset(read(
            json!({ "projectId": project.id, "name": "Potion", "type": "item" }),
        ))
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
