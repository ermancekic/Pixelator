//! New assets and what they take from their project or source.
use super::*;

#[test]
fn creates_animated_assets_with_named_frames_and_tags() {
    let (store, project, _) = setup();
    let detail = store
        .create_asset(read(json!({
            "projectId": project.id, "name": "Walker", "type": "character", "width": 4, "height": 4,
            "frames": [{ "id": "walk_1", "durationMs": 120 }, { "id": "walk_2" }],
            "animationTags": [{ "name": "walk", "from": 0, "to": 1, "direction": "pingpong" }],
        })))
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
        .create_asset(read(json!({ "projectId": project.id, "name": "Bad", "type": "item", "frames": [{ "id": "a" }], "animationTags": [{ "name": "x", "from": 0, "to": 4 }] })))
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

#[test]
fn hands_palette_roles_to_assets_that_use_the_project_palette_and_keeps_the_chosen_perspective_for_every_asset_type()
 {
    let (store, project, _) = setup();
    let inherited = store
        .create_asset(read(
            json!({ "projectId": project.id, "name": "Rock", "type": "prop" }),
        ))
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
        .create_asset(read(json!({ "projectId": project.id, "name": "Gem", "type": "item", "palette": ["#00000000", "#112233", "#445566"], "paletteNames": ["", "gem dark"], "ramps": [{ "name": "gem", "indices": [1, 2] }] })))
        .unwrap();
    assert_match(
        &json_of(&own.revision.document),
        &json!({ "paletteNames": ["", "gem dark", ""], "ramps": [{ "name": "gem", "indices": [1, 2] }] }),
    );
    let bare = store.create_asset(read(json!({ "projectId": project.id, "name": "Coin", "type": "item", "palette": ["#00000000", "#FFCC00"] }))).unwrap();
    assert_eq!(bare.revision.document.palette_names, None);
    assert_eq!(bare.asset.style.palette_names, None);

    let mut style = merged(
        json_of(&project.style),
        json!({ "perspective": "top-down", "ramps": [{ "name": "night", "indices": [1, 2, 3] }] }),
    );
    style.as_object_mut().unwrap().remove("paletteNames");
    store
        .update_project(&project.id, read(json!({ "style": style })))
        .unwrap();
    let tile = store
        .create_asset(read(
            json!({ "projectId": project.id, "name": "Grass", "type": "prop" }),
        ))
        .unwrap();
    assert_eq!(tile.asset.style.perspective, Perspective::TopDown);
    assert_eq!(tile.revision.document.palette_names, None);
    assert_json_eq(
        &json_of(&tile.revision.document.ramps),
        &json!([{ "name": "night", "indices": [1, 2, 3] }]),
    );
    assert_eq!(
        store
            .create_asset(read(
                json!({ "projectId": project.id, "name": "Hero", "type": "character" })
            ))
            .unwrap()
            .asset
            .style
            .perspective,
        Perspective::TopDown
    );
    let unknown = merged(json_of(&project.style), json!({ "perspective": "bird" }));
    assert!(parse::<ProjectUpdate>(&json!({ "style": unknown })).is_err());
    let failure = store
        .update_project(
            &project.id,
            read(json!({ "style": merged(json_of(&project.style), json!({ "ramps": [{ "name": "broken", "indices": [1, 32] }, { "name": "broken", "indices": [1, 2] }] })) })),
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
            read(request(&detail.revision.id, "source", json!({}))),
        )
        .unwrap();
    let target = store.create_asset(read(json!({ "projectId": project.id, "name": "Scene", "type": "prop", "width": 12, "height": 8 }))).unwrap();
    let stamped = store
        .apply(
            &target.asset.id,
            read(json!({ "expectedRevision": target.revision.id, "requestId": "reuse", "actor": "agent", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "stamp", "layerId": "body", "sourceAssetId": detail.asset.id, "dx": 6, "dy": 2 }] })),
        )
        .unwrap();
    assert_match(
        &json_of(&stamped.diff),
        &json!({ "changedPixels": 2, "boundingBox": { "x": 7, "y": 3, "width": 2, "height": 1 } }),
    );
    let failure = store
        .apply(
            &target.asset.id,
            read(json!({ "expectedRevision": stamped.revision.id, "requestId": "missing", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "stamp", "layerId": "body", "sourceAssetId": "asset_missing" }] })),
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
        .restore(&detail.asset.id, read(json!({ "revisionId": detail.revision.id, "expectedRevision": painted.revision.id, "requestId": "undo-agent", "actor": "agent" })))
        .unwrap();
    assert_match(
        &json_of(&by_agent.revision),
        &json!({ "actor": "agent", "label": "Restored: Asset created" }),
    );
    let by_human = store.restore(&detail.asset.id, read(json!({ "revisionId": painted.revision.id, "expectedRevision": by_agent.revision.id, "requestId": "undo-human" }))).unwrap();
    assert_match(
        &json_of(&by_human.revision),
        &json!({ "actor": "human", "label": "Restored: source" }),
    );
}

#[test]
fn rejects_foreign_revision_reads_and_restores_without_changing_either_asset() {
    let (store, project, detail) = setup();
    let foreign = store
        .create_asset(read(
            json!({ "projectId": project.id, "name": "Potion", "type": "item" }),
        ))
        .unwrap();
    app_error(
        store.get_revision(&detail.asset.id, Some(foreign.revision.id.as_str())),
        "WRONG_ASSET",
        400,
    );
    app_error(
        store.restore(&detail.asset.id, read(json!({ "revisionId": foreign.revision.id, "expectedRevision": detail.revision.id, "requestId": "foreign-restore" }))),
        "WRONG_ASSET",
        400,
    );
    assert_eq!(store.get_asset(&detail.asset.id).unwrap(), detail);
    assert_eq!(store.get_asset(&foreign.asset.id).unwrap(), foreign);
}
