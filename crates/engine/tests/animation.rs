//! Frames, their durations and tags.
mod common;

use std::ptr;

use common::*;
use indexmap::IndexMap;
use pixelator_engine::document::{composite, create_document, read_indices};
use pixelator_engine::edit::{insert_frame_into_tags, remove_frame_from_tags};
use pixelator_engine::types::{
    AnimationTag, AnimationTagInput, CreateDocumentInput, EditScope, FrameInput, FrameReport,
    PixelDiff, PixelDocument, PixelFrame, Rect, TagDirection,
};
use pixelator_engine::upgrade::upgrade_document;
use pixelator_engine::validate::validate_document;
use serde_json::{Value, json};

fn animated() -> PixelDocument {
    create_document(&CreateDocumentInput {
        layers: layers(&[("body", "Body"), ("sword", "Sword")]),
        frames: frames(&[("idle_1", None), ("idle_2", Some(200)), ("idle_3", None)]),
        tags: Some(vec![AnimationTagInput {
            name: "idle".to_string(),
            from: 0,
            to: 2,
            direction: None,
            looping: None,
        }]),
        ..options(4, 2)
    })
    .unwrap()
}
fn all(doc: &PixelDocument, extra: Value) -> EditScope {
    scope(merge(
        json!({ "layerIds": layer_ids(doc), "allowFrameChanges": true }),
        extra,
    ))
}
fn tag(from: i64, to: i64) -> AnimationTag {
    AnimationTag {
        name: format!("t{from}-{to}"),
        from,
        to,
        direction: TagDirection::Forward,
        looping: true,
    }
}
fn ranges(tags: &[AnimationTag]) -> Vec<(i64, i64)> {
    tags.iter().map(|tag| (tag.from, tag.to)).collect()
}
fn timing(doc: &PixelDocument) -> Vec<(String, i64)> {
    doc.frames
        .iter()
        .map(|frame| (frame.id.clone(), frame.duration_ms))
        .collect()
}
fn timed(items: &[(&str, i64)]) -> Vec<(String, i64)> {
    items
        .iter()
        .map(|(id, duration)| (id.to_string(), *duration))
        .collect()
}

#[test]
fn lifts_a_stored_single_image_document_into_one_frame_without_changing_a_pixel() {
    let legacy = json!({
        "schemaVersion": 1, "width": 2, "height": 1, "palette": palette(), "maxColors": 3, "paletteLocked": false, "pivot": { "x": 1, "y": 1 },
        "layers": [
            { "id": "body", "name": "Body", "visible": true, "locked": false, "pixels": [1, 0] },
            { "id": "top", "name": "Top", "visible": false, "locked": true, "pixels": [0, 2] },
        ],
    });
    let upgraded = upgrade_document(legacy);
    assert_eq!(
        upgraded,
        json!({
            "schemaVersion": 2, "width": 2, "height": 1, "palette": palette(), "maxColors": 3, "paletteLocked": false, "pivot": { "x": 1, "y": 1 },
            "layers": [{ "id": "body", "name": "Body", "visible": true, "locked": false }, { "id": "top", "name": "Top", "visible": false, "locked": true }],
            "frames": [{ "id": "frame-1", "durationMs": 100, "cels": { "body": [1, 0], "top": [0, 2] } }], "tags": [],
        })
    );
    let document: PixelDocument = serde_json::from_value(upgraded.clone()).unwrap();
    assert!(validate_document(&document).valid);
    assert_eq!(upgrade_document(upgraded.clone()), upgraded);
    assert_eq!(
        ["body", "top"].map(|layer| read_indices(&document, Some(layer), None)
            .unwrap()
            .into_owned()),
        [vec![1, 0], vec![0, 2]]
    );
}

#[test]
fn creates_named_frames_with_durations_and_normalized_tags_and_validates_every_frame() {
    let doc = animated();
    assert_eq!(
        timing(&doc),
        timed(&[("idle_1", 100), ("idle_2", 200), ("idle_3", 100)])
    );
    assert_eq!(
        doc.tags,
        vec![AnimationTag {
            name: "idle".to_string(),
            from: 0,
            to: 2,
            direction: TagDirection::Forward,
            looping: true
        }]
    );
    assert!(!ptr::eq(
        &doc.frames[0].cels["body"],
        &doc.frames[1].cels["body"]
    ));
    let tiny = |frames: Option<Vec<FrameInput>>, tags: Option<Vec<AnimationTagInput>>| {
        create_document(&CreateDocumentInput {
            width: 1,
            height: 1,
            frames,
            tags,
            ..CreateDocumentInput::default()
        })
    };
    throws(
        tiny(frames(&[("a", None), ("a", None)]), None),
        "INVALID_FRAME_ID",
    );
    throws(tiny(frames(&[("a", Some(5))]), None), "INVALID_DURATION");
    throws(
        tiny(
            frames(&[("a", None)]),
            Some(vec![AnimationTagInput {
                name: "run".to_string(),
                from: 0,
                to: 1,
                direction: None,
                looping: None,
            }]),
        ),
        "INVALID_TAGS",
    );
    let many: Vec<String> = (0..65).map(|i| format!("f{i}")).collect();
    throws(
        tiny(
            Some(
                many.iter()
                    .map(|id| FrameInput {
                        id: id.clone(),
                        duration_ms: None,
                    })
                    .collect(),
            ),
            None,
        ),
        "INVALID_FRAMES",
    );
    let mut broken = animated();
    broken.frames[1].cels.shift_remove("sword");
    let issue = &validate_document(&broken).issues[0];
    assert_eq!(
        (issue.code.as_str(), issue.frame_id.as_deref()),
        ("INVALID_CELS", Some("idle_2"))
    );
    let mut extra = animated();
    extra.frames[0]
        .cels
        .insert("cape".to_string(), vec![0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(validate_document(&extra).issues[0].code, "INVALID_CELS");
    let mut reversed = animated();
    reversed.tags[0] = AnimationTag {
        from: 2,
        to: 1,
        ..reversed.tags[0].clone()
    };
    assert_eq!(validate_document(&reversed).issues[0].code, "INVALID_TAGS");
}

#[test]
fn reports_colors_bounds_and_empty_frames_across_the_whole_animation() {
    let doc = run_in(
        &animated(),
        vec![
            points(&[[0, 0, 1]], "body", Some("idle_1")),
            points(&[[3, 1, 2]], "body", Some("idle_3")),
        ],
        &scope(json!({ "layerIds": ["body"] })),
    )
    .unwrap()
    .document;
    let report = validate_document(&doc);
    assert!(report.valid);
    assert_eq!(
        (
            report.color_count,
            report.opaque_pixels,
            report.bounding_box
        ),
        (2, 2, Some(Rect::new(0, 0, 4, 2)))
    );
    assert_eq!(
        report.frames,
        Some(vec![
            FrameReport {
                frame_id: "idle_1".to_string(),
                opaque_pixels: 1,
                bounding_box: Some(Rect::new(0, 0, 1, 1))
            },
            FrameReport {
                frame_id: "idle_2".to_string(),
                opaque_pixels: 0,
                bounding_box: None
            },
            FrameReport {
                frame_id: "idle_3".to_string(),
                opaque_pixels: 1,
                bounding_box: Some(Rect::new(3, 1, 1, 1))
            },
        ])
    );
    assert_eq!(
        report
            .issues
            .iter()
            .map(|issue| issue.code.as_str())
            .collect::<Vec<_>>(),
        vec!["EMPTY_FRAME", "ISOLATED_PIXELS"]
    );
    assert_eq!(
        read_indices(&doc, None, Some("idle_3")).unwrap().to_vec(),
        vec![0, 0, 0, 0, 0, 0, 0, 2]
    );
    assert_eq!(
        composite(&doc, Some("idle_3")).unwrap()[28..],
        [0, 0, 255, 255]
    );
    throws(composite(&doc, Some("missing")), "UNKNOWN_FRAME");
}

#[test]
fn draws_only_into_the_resolved_frame_and_proves_every_other_frame_unchanged() {
    let doc = animated();
    throws(
        run_in(
            &doc,
            vec![points(&[[0, 0, 1]], "body", None)],
            &scope(json!({ "layerIds": ["body"] })),
        ),
        "FRAME_REQUIRED",
    );
    let scoped = run_in(
        &doc,
        vec![points(&[[0, 0, 1]], "body", None)],
        &scope(json!({ "layerIds": ["body"], "frameIds": ["idle_2"] })),
    )
    .unwrap();
    assert_eq!(
        scoped
            .document
            .frames
            .iter()
            .map(|frame| frame.cels["body"][0])
            .collect::<Vec<_>>(),
        vec![0, 1, 0]
    );
    assert_eq!(
        scoped.diff,
        PixelDiff {
            changed_pixels: 1,
            changed_layers: strings(&["body"]),
            changed_frames: strings(&["idle_2"]),
            bounding_box: Some(Rect::new(0, 0, 1, 1))
        }
    );
    let explicit = run(
        &doc,
        vec![
            points(&[[1, 0, 1], [2, 0, 1]], "body", Some("idle_1")),
            points(&[[1, 1, 2]], "sword", Some("idle_3")),
        ],
    )
    .unwrap();
    assert_eq!(explicit.diff.changed_pixels, 3);
    assert_eq!(explicit.diff.changed_layers, strings(&["body", "sword"]));
    assert_eq!(explicit.diff.changed_frames, strings(&["idle_1", "idle_3"]));
    throws(
        run_in(
            &doc,
            vec![points(&[[0, 0, 1]], "body", Some("idle_3"))],
            &scope(json!({ "layerIds": ["body"], "frameIds": ["idle_1", "idle_2"] })),
        ),
        "SCOPE_VIOLATION",
    );
    throws(
        run(&doc, vec![points(&[[0, 0, 1]], "body", Some("idle_9"))]),
        "UNKNOWN_FRAME",
    );
    throws(
        run_in(
            &doc,
            vec![points(&[[0, 0, 1]], "body", None)],
            &scope(json!({ "layerIds": ["body"], "frameIds": ["idle_9"] })),
        ),
        "INVALID_SCOPE",
    );
    let filled = run_in(
        &doc,
        vec![op(json!({ "op": "fill", "layerId": "body", "frameId": "idle_2", "x": 0, "y": 0, "color": 3 }))],
        &scope(json!({ "layerIds": ["body"], "frameIds": ["idle_2"] })),
    )
    .unwrap()
    .document;
    assert_eq!(
        filled
            .frames
            .iter()
            .map(|frame| opaque(&frame.cels["body"]))
            .collect::<Vec<_>>(),
        vec![0, 8, 0]
    );
}

#[test]
fn adds_duplicates_removes_reorders_and_retimes_frames_atomically_with_explicit_permission() {
    let painted = run(
        &animated(),
        vec![points(&[[0, 0, 1]], "body", Some("idle_2"))],
    )
    .unwrap()
    .document;
    let full = all(&painted, json!({}));
    let added = run_in(
        &painted,
        vec![
            op(json!({ "op": "add_frame", "id": "attack_1", "durationMs": 80 })),
            points(&[[3, 0, 2]], "sword", Some("attack_1")),
        ],
        &full,
    )
    .unwrap();
    assert_eq!(
        frame_ids(&added.document),
        strings(&["idle_1", "idle_2", "idle_3", "attack_1"])
    );
    assert_eq!(
        added.document.frames[3],
        PixelFrame {
            id: "attack_1".to_string(),
            duration_ms: 80,
            cels: IndexMap::from([
                ("body".to_string(), vec![0, 0, 0, 0, 0, 0, 0, 0]),
                ("sword".to_string(), vec![0, 0, 0, 2, 0, 0, 0, 0])
            ]),
        }
    );
    assert_eq!(added.diff.changed_frames, strings(&["attack_1"]));
    assert_eq!(ranges(&added.document.tags[..1]), vec![(0, 3)]);
    let copied = run_in(
        &painted,
        vec![op(
            json!({ "op": "duplicate_frame", "frameId": "idle_2", "id": "idle_2b" }),
        )],
        &full,
    )
    .unwrap()
    .document;
    assert_eq!(
        timing(&copied),
        timed(&[
            ("idle_1", 100),
            ("idle_2", 200),
            ("idle_2b", 200),
            ("idle_3", 100)
        ])
    );
    assert_eq!(copied.frames[2].cels, painted.frames[1].cels);
    assert!(!ptr::eq(
        &copied.frames[2].cels["body"],
        &copied.frames[1].cels["body"]
    ));
    let reordered = run_in(
        &painted,
        vec![
            op(json!({ "op": "reorder_frames", "frameIds": ["idle_3", "idle_1", "idle_2"] })),
            op(json!({ "op": "frame_duration", "frameIds": ["idle_1", "idle_3"], "durationMs": 150 })),
        ],
        &full,
    )
    .unwrap()
    .document;
    assert_eq!(
        timing(&reordered),
        timed(&[("idle_3", 150), ("idle_1", 150), ("idle_2", 200)])
    );
    let removed = run_in(
        &painted,
        vec![op(json!({ "op": "remove_frame", "frameId": "idle_2" }))],
        &full,
    )
    .unwrap();
    assert_eq!(frame_ids(&removed.document), strings(&["idle_1", "idle_3"]));
    assert_eq!(removed.diff.changed_pixels, 1);
    assert_eq!(removed.diff.changed_frames, strings(&["idle_2", "idle_3"]));
    let add_x = || op(json!({ "op": "add_frame", "id": "x" }));
    throws(
        run_in(
            &painted,
            vec![add_x()],
            &scope(json!({ "layerIds": layer_ids(&painted) })),
        ),
        "FRAME_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(
            &painted,
            vec![add_x()],
            &scope(json!({ "layerIds": ["body"], "allowFrameChanges": true })),
        ),
        "FRAME_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(
            &painted,
            vec![add_x()],
            &all(
                &painted,
                json!({ "rect": { "x": 0, "y": 0, "width": 1, "height": 1 } }),
            ),
        ),
        "FRAME_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(
            &painted,
            vec![op(json!({ "op": "remove_frame", "frameId": "idle_2" }))],
            &all(&painted, json!({ "frameIds": ["idle_1"] })),
        ),
        "SCOPE_VIOLATION",
    );
    throws(
        run_in(
            &painted,
            vec![op(
                json!({ "op": "reorder_frames", "frameIds": ["idle_2", "idle_1", "idle_3"] }),
            )],
            &all(&painted, json!({ "frameIds": ["idle_1", "idle_2"] })),
        ),
        "SCOPE_VIOLATION",
    );
    throws(
        run_in(
            &painted,
            vec![op(
                json!({ "op": "reorder_frames", "frameIds": ["idle_2", "idle_1"] }),
            )],
            &full,
        ),
        "INVALID_FRAMES",
    );
    throws(
        run_in(
            &painted,
            vec![op(json!({ "op": "add_frame", "id": "idle_1" }))],
            &full,
        ),
        "INVALID_FRAMES",
    );
    throws(
        run_in(
            &painted,
            vec![op(json!({ "op": "add_frame", "id": "late", "index": 9 }))],
            &full,
        ),
        "INVALID_FRAMES",
    );
    throws(
        run_in(
            &painted,
            vec![op(
                json!({ "op": "frame_duration", "frameIds": ["idle_1"], "durationMs": 70000 }),
            )],
            &full,
        ),
        "INVALID_DURATION",
    );
    let single = create_document(&CreateDocumentInput {
        width: 1,
        height: 1,
        ..CreateDocumentInput::default()
    })
    .unwrap();
    throws(
        run_in(
            &single,
            vec![op(json!({ "op": "remove_frame", "frameId": "frame-1" }))],
            &all(&single, json!({})),
        ),
        "INVALID_FRAMES",
    );
    let ids: Vec<String> = (0..64).map(|i| format!("f{i}")).collect();
    let full_doc = create_document(&CreateDocumentInput {
        width: 1,
        height: 1,
        frames: Some(
            ids.iter()
                .map(|id| FrameInput {
                    id: id.clone(),
                    duration_ms: None,
                })
                .collect(),
        ),
        ..CreateDocumentInput::default()
    })
    .unwrap();
    throws(
        run_in(
            &full_doc,
            vec![op(
                json!({ "op": "duplicate_frame", "frameId": "f0", "id": "f64" }),
            )],
            &all(&full_doc, json!({})),
        ),
        "INVALID_FRAMES",
    );
    let before = painted.clone();
    throws(
        run_in(
            &painted,
            vec![add_x(), points(&[[9, 9, 1]], "body", Some("x"))],
            &full,
        ),
        "OUT_OF_BOUNDS",
    );
    assert_eq!(painted, before);
}

#[test]
fn adjusts_tags_like_pixelorama_when_frames_are_inserted_or_removed() {
    let tags = vec![tag(1, 2), tag(4, 4)];
    assert_eq!(
        insert_frame_into_tags(&tags, 0),
        vec![
            AnimationTag {
                name: tags[0].name.clone(),
                ..tag(2, 3)
            },
            AnimationTag {
                name: tags[1].name.clone(),
                ..tag(5, 5)
            }
        ]
    );
    assert_eq!(
        ranges(&insert_frame_into_tags(&tags, 1)),
        vec![(2, 3), (5, 5)]
    );
    assert_eq!(
        ranges(&insert_frame_into_tags(&tags, 2)),
        vec![(1, 3), (5, 5)]
    );
    assert_eq!(
        ranges(&insert_frame_into_tags(&tags, 3)),
        vec![(1, 3), (5, 5)]
    );
    assert_eq!(
        ranges(&insert_frame_into_tags(&tags, 5)),
        vec![(1, 2), (4, 5)]
    );
    assert_eq!(
        ranges(&remove_frame_from_tags(&tags, 0)),
        vec![(0, 1), (3, 3)]
    );
    assert_eq!(
        ranges(&remove_frame_from_tags(&tags, 1)),
        vec![(1, 1), (3, 3)]
    );
    assert_eq!(ranges(&remove_frame_from_tags(&tags, 4)), vec![(1, 2)]);
    let doc = animated();
    let full = all(&doc, json!({}));
    let tagged = run_in(
        &doc,
        vec![op(json!({ "op": "set_tags", "tags": [{ "name": "start", "from": 0, "to": 0, "direction": "pingpong", "loop": false }, { "name": "end", "from": 1, "to": 2 }] }))],
        &full,
    )
    .unwrap()
    .document;
    assert_eq!(
        tagged.tags,
        vec![
            AnimationTag {
                name: "start".to_string(),
                from: 0,
                to: 0,
                direction: TagDirection::Pingpong,
                looping: false
            },
            AnimationTag {
                name: "end".to_string(),
                from: 1,
                to: 2,
                direction: TagDirection::Forward,
                looping: true
            },
        ]
    );
    let shifted = run_in(
        &tagged,
        vec![
            op(json!({ "op": "duplicate_frame", "frameId": "idle_1", "id": "idle_1b" })),
            op(json!({ "op": "remove_frame", "frameId": "idle_3" })),
        ],
        &all(&tagged, json!({})),
    )
    .unwrap()
    .document;
    assert_eq!(
        shifted
            .tags
            .iter()
            .map(|tag| (tag.name.as_str(), tag.from, tag.to))
            .collect::<Vec<_>>(),
        vec![("start", 0, 1), ("end", 2, 2)]
    );
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "set_tags", "tags": [{ "name": "a", "from": 0, "to": 0 }, { "name": "a", "from": 1, "to": 1 }] }),
            )],
            &full,
        ),
        "INVALID_TAGS",
    );
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "set_tags", "tags": [{ "name": "a", "from": 0, "to": 3 }] }),
            )],
            &full,
        ),
        "INVALID_TAGS",
    );
    throws(
        run_in(
            &doc,
            vec![op(json!({ "op": "set_tags", "tags": [] }))],
            &scope(json!({ "layerIds": ["body", "sword"] })),
        ),
        "FRAME_CHANGE_FORBIDDEN",
    );
}

#[test]
fn stamps_regions_across_frames_and_layers_in_over_and_replace_mode() {
    let mut doc = animated();
    doc = run(
        &doc,
        vec![
            op(json!({ "op": "rows", "layerId": "body", "frameId": "idle_1", "x": 0, "y": 0, "rows": ["12..", ".3.."] })),
            op(json!({ "op": "rows", "layerId": "sword", "frameId": "idle_2", "x": 0, "y": 0, "rows": ["....", "2222"] })),
        ],
    )
    .unwrap()
    .document;
    let sword_in_idle_2 = scope(json!({ "layerIds": ["sword"], "frameIds": ["idle_2"] }));
    let stamp = json!({ "op": "stamp", "layerId": "sword", "frameId": "idle_2", "sourceLayerId": "body", "sourceFrameId": "idle_1", "rect": { "x": 0, "y": 0, "width": 2, "height": 2 }, "dx": 1 });
    let over = run_in(
        &doc,
        vec![op(merge(stamp.clone(), json!({ "dy": 0 })))],
        &sword_in_idle_2,
    )
    .unwrap();
    assert_eq!(
        over.document.frames[1].cels["sword"],
        vec![0, 1, 2, 0, 2, 2, 3, 2]
    );
    assert_eq!(over.document.frames[0], doc.frames[0]);
    assert_eq!(
        (
            over.diff.changed_frames.clone(),
            over.diff.changed_layers.clone()
        ),
        (strings(&["idle_2"]), strings(&["sword"]))
    );
    let replace = run_in(
        &doc,
        vec![op(merge(stamp, json!({ "mode": "replace" })))],
        &sword_in_idle_2,
    )
    .unwrap()
    .document;
    assert_eq!(
        replace.frames[1].cels["sword"],
        vec![0, 1, 2, 0, 2, 0, 3, 2]
    );
    let in_place = run_in(
        &doc,
        vec![op(json!({ "op": "stamp", "layerId": "body", "frameId": "idle_3", "sourceFrameId": "idle_1" }))],
        &scope(json!({ "layerIds": ["body"], "frameIds": ["idle_3"] })),
    )
    .unwrap()
    .document;
    assert_eq!(in_place.frames[2].cels["body"], doc.frames[0].cels["body"]);
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "stamp", "layerId": "body", "frameId": "idle_3", "sourceFrameId": "idle_1", "dx": 3 }),
            )],
            &scope(json!({ "layerIds": ["body"] })),
        ),
        "OUT_OF_BOUNDS",
    );
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "stamp", "layerId": "body", "frameId": "idle_3", "sourceFrameId": "idle_1" }),
            )],
            &scope(json!({ "layerIds": ["body"], "frameIds": ["idle_1"] })),
        ),
        "SCOPE_VIOLATION",
    );
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "stamp", "layerId": "body", "frameId": "idle_3", "sourceLayerId": "cape" }),
            )],
            &scope(json!({ "layerIds": ["body"] })),
        ),
        "UNKNOWN_LAYER",
    );
}

#[test]
fn applies_layer_structure_and_palette_rules_to_every_frame() {
    let doc = run(
        &animated(),
        vec![points(&[[0, 0, 1]], "sword", Some("idle_3"))],
    )
    .unwrap()
    .document;
    let layered = run_in(
        &doc,
        vec![
            op(json!({ "op": "duplicate_layer", "layerId": "sword", "id": "sword_copy", "name": "Copy" })),
            op(json!({ "op": "add_layer", "id": "fx", "name": "FX" })),
            op(json!({ "op": "remove_layer", "layerId": "body" })),
        ],
        &scope(json!({ "layerIds": ["body", "sword"], "allowLayerChanges": true })),
    )
    .unwrap()
    .document;
    for frame in &layered.frames {
        let mut keys: Vec<&str> = frame.cels.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, vec!["fx", "sword", "sword_copy"]);
    }
    assert_eq!(
        layered.frames[2].cels["sword_copy"],
        doc.frames[2].cels["sword"]
    );
    throws(
        run_in(
            &doc,
            vec![op(json!({ "op": "add_layer", "id": "fx", "name": "FX" }))],
            &scope(
                json!({ "layerIds": ["body", "sword"], "frameIds": ["idle_1"], "allowLayerChanges": true }),
            ),
        ),
        "LAYER_CHANGE_FORBIDDEN",
    );
    let recolor =
        || op(json!({ "op": "palette", "colors": ["#00000000", "#00FF00", "#0000FF", "#FFFFFF"] }));
    let mut locked = doc.clone();
    locked.layers[1].locked = true;
    throws(
        run_in(
            &locked,
            vec![recolor()],
            &scope(json!({ "layerIds": ["body", "sword"], "allowPaletteChanges": true })),
        ),
        "LAYER_LOCKED",
    );
    throws(
        run_in(
            &doc,
            vec![recolor()],
            &scope(
                json!({ "layerIds": ["body", "sword"], "frameIds": ["idle_1"], "allowPaletteChanges": true }),
            ),
        ),
        "PALETTE_CHANGE_FORBIDDEN",
    );
    let recolored = run_in(
        &doc,
        vec![recolor()],
        &scope(json!({ "layerIds": ["body", "sword"], "allowPaletteChanges": true })),
    )
    .unwrap();
    assert_eq!(recolored.diff.changed_pixels, 1);
    assert_eq!(recolored.diff.changed_frames, strings(&["idle_3"]));
}
