//! What a batch may change: the edit scope, locks, permissions and atomicity.
mod common;

use common::*;
use pixelator_engine::document::{composite, create_document};
use pixelator_engine::types::{CreateDocumentInput, Pivot, PixelDiff, Rect};
use serde_json::json;

#[test]
fn returns_an_independent_document_and_leaves_the_input_alone_when_a_batch_is_rejected() {
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[("base", "Base"), ("top", "Top")]),
        ..options(4, 4)
    })
    .unwrap();
    let operations = vec![op(
        json!({ "op": "rect", "layerId": "base", "x": 1, "y": 1, "width": 2, "height": 2, "color": 1 }),
    )];
    let selection =
        scope(json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }));
    let mut edited = run_in(&doc, operations.clone(), &selection)
        .unwrap()
        .document;
    assert_eq!(count(cel(&edited, 0, 0), 1), 4);
    cel_mut(&mut edited, 1, 0)[0] = 3;
    edited.palette[1] = "#00FF00".to_string();
    edited.pivot.x = 0.0;
    assert_eq!(cel(&doc, 1, 0)[0], 0);
    assert_eq!(doc.palette[1], "#FF0000");
    assert_eq!(doc.pivot.x, 2.0);
    throws(
        run_in(&doc, vec![base_points(&[[0, 0, 1]])], &selection),
        "SCOPE_VIOLATION",
    );
    throws(
        run_in(
            &doc,
            vec![base_points(&[[1, 1, 1]]), base_points(&[[9, 9, 1]])],
            &selection,
        ),
        "OUT_OF_BOUNDS",
    );
    assert!(cel(&doc, 0, 0).iter().all(|&value| value == 0));
    cel_mut(&mut doc, 0, 0)[0] = 3;
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "palette", "colors": ["#00000000", "#FF0000"] }),
            )],
            &scope(json!({ "layerIds": ["base", "top"], "allowPaletteChanges": true })),
        ),
        "INVALID_PIXELS",
    );
    cel_mut(&mut doc, 0, 0).pop();
    throws(run_in(&doc, operations, &selection), "INVALID_PIXELS");
}

#[test]
fn rejects_a_missing_palette_mapping_even_when_255_is_a_valid_index() {
    let mut doc = make(1, 1);
    cel_mut(&mut doc, 0, 0)[0] = 2;
    let ops = [
        op(json!({"op":"palette", "colors":big(1)})),
        op(json!({"op":"palette", "colors":big(255), "maxColors":255, "remap":"nearest"})),
    ];
    let edit = scope(json!({"layerIds":["base"],"allowPaletteChanges":true}));
    let error = run_in(&doc, ops.to_vec(), &edit).unwrap_err();
    assert_eq!(error.code, "INVALID_PIXELS");
    assert!(
        error
            .message
            .contains("Pixels must contain exactly one valid palette index per canvas cell.")
    );
    assert_eq!(cel(&doc, 0, 0)[0], 2);
}

#[test]
fn includes_rendered_visibility_changes_and_stored_palette_changes_in_the_pixel_diff() {
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[("base", "Base"), ("top", "Top")]),
        ..options(3, 1)
    })
    .unwrap();
    set_cel(&mut doc, 0, vec![1, 0, 1], 0);
    set_cel(&mut doc, 1, vec![2, 2, 0], 0);
    let hidden = run_in(
        &doc,
        vec![op(
            json!({ "op": "update_layer", "layerId": "top", "visible": false }),
        )],
        &scope(json!({ "layerIds": ["base", "top"], "allowLayerChanges": true })),
    )
    .unwrap();
    assert_eq!(
        hidden.diff,
        PixelDiff {
            changed_pixels: 2,
            changed_layers: strings(&["top"]),
            changed_frames: strings(&["frame-1"]),
            bounding_box: Some(Rect::new(0, 0, 2, 1))
        }
    );
    let changed = run_in(
        &doc,
        vec![op(
            json!({ "op": "palette", "colors": ["#00000000", "#ff0000", "#0000FF", "#FFFFFF"] }),
        )],
        &scope(json!({ "layerIds": ["base", "top"], "allowPaletteChanges": true })),
    )
    .unwrap();
    assert_eq!(
        composite(&changed.document, None).unwrap(),
        composite(&doc, None).unwrap()
    );
    assert_eq!(
        changed.diff,
        PixelDiff {
            changed_pixels: 2,
            changed_layers: strings(&["base"]),
            changed_frames: strings(&["frame-1"]),
            bounding_box: Some(Rect::new(0, 0, 3, 1))
        }
    );
}

#[test]
fn recolors_only_the_selected_red_armor_leaving_equal_red_eye_pixels_unchanged() {
    let initial = run(
        &make(4, 4),
        vec![base_points(&[[0, 0, 1], [1, 2, 1], [2, 2, 1]])],
    )
    .unwrap()
    .document;
    let edited = run_in(
        &initial,
        vec![op(
            json!({ "op": "replace", "layerId": "base", "from": 1, "to": 2 }),
        )],
        &scope(
            json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 2, "width": 2, "height": 1 } }),
        ),
    )
    .unwrap();
    assert_eq!(get(&edited.document, 0, 0), 1);
    assert_eq!(get(&edited.document, 1, 2), 2);
    assert_eq!(
        edited.diff,
        PixelDiff {
            changed_pixels: 2,
            changed_layers: strings(&["base"]),
            changed_frames: strings(&["frame-1"]),
            bounding_box: Some(Rect::new(1, 2, 2, 1))
        }
    );
    assert_eq!(edited.document.palette, initial.palette);
}

#[test]
fn rejects_changes_outside_scope_even_when_a_top_layer_hides_them() {
    let doc = create_document(&CreateDocumentInput {
        layers: layers(&[("body", "Body"), ("cover", "Cover")]),
        ..options(3, 3)
    })
    .unwrap();
    let covered = run(&doc, vec![points(&[[2, 2, 2]], "cover", None)])
        .unwrap()
        .document;
    throws(
        run_in(
            &covered,
            vec![points(&[[2, 2, 1]], "body", None)],
            &scope(
                json!({ "layerIds": ["body"], "rect": { "x": 0, "y": 0, "width": 1, "height": 1 } }),
            ),
        ),
        "SCOPE_VIOLATION",
    );
    throws(
        run_in(
            &covered,
            vec![points(&[[0, 0, 1]], "cover", None)],
            &scope(json!({ "layerIds": ["body"] })),
        ),
        "SCOPE_VIOLATION",
    );
    let hidden = run_in(
        &covered,
        vec![points(&[[2, 2, 1]], "body", None)],
        &scope(json!({ "layerIds": ["body"] })),
    )
    .unwrap();
    assert_eq!(
        composite(&hidden.document, None).unwrap(),
        composite(&covered, None).unwrap()
    );
    assert_eq!(hidden.diff.changed_pixels, 1);
    assert_eq!(hidden.diff.changed_layers, strings(&["body"]));
}

#[test]
fn does_not_mutate_the_input_when_a_later_operation_fails() {
    let doc = make(4, 4);
    let before = doc.clone();
    throws(
        run(
            &doc,
            vec![base_points(&[[0, 0, 1]]), base_points(&[[9, 9, 1]])],
        ),
        "OUT_OF_BOUNDS",
    );
    assert_eq!(doc, before);
    throws(run(&doc, vec![base_points(&[]); 513]), "INVALID_BATCH");
}

#[test]
fn enforces_locks_while_allowing_an_explicit_full_scope_unlock() {
    let mut doc = make(4, 4);
    doc.layers[0].locked = true;
    throws(run(&doc, vec![base_points(&[[0, 0, 1]])]), "LAYER_LOCKED");
    let unlocked = run_in(
        &doc,
        vec![
            op(json!({ "op": "update_layer", "layerId": "base", "locked": false })),
            base_points(&[[0, 0, 1]]),
        ],
        &scope(json!({ "layerIds": ["base"], "allowLayerChanges": true })),
    )
    .unwrap();
    assert_eq!(get(&unlocked.document, 0, 0), 1);
}

#[test]
fn requires_full_explicit_permission_for_palette_and_metadata_changes() {
    let mut doc = make(4, 4);
    doc.palette_locked = false;
    let colors = strings(&["#00000000", "#00FF00", "#0000FF", "#FFFFFF"]);
    let palette_op = op(json!({ "op": "palette", "colors": colors }));
    throws(
        run(&doc, vec![palette_op.clone()]),
        "PALETTE_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(
            &doc,
            vec![palette_op.clone()],
            &scope(
                json!({ "layerIds": ["base"], "rect": { "x": 0, "y": 0, "width": 1, "height": 1 }, "allowPaletteChanges": true }),
            ),
        ),
        "PALETTE_CHANGE_FORBIDDEN",
    );
    let mut locked = make(4, 4);
    locked.palette_locked = true;
    throws(
        run_in(
            &locked,
            vec![palette_op.clone()],
            &scope(json!({ "layerIds": ["base"], "allowPaletteChanges": true })),
        ),
        "PALETTE_LOCKED",
    );
    assert_eq!(
        run_in(
            &doc,
            vec![palette_op],
            &scope(json!({ "layerIds": ["base"], "allowPaletteChanges": true }))
        )
        .unwrap()
        .document
        .palette,
        colors
    );
    let pivot = |x: i64, y: i64| op(json!({ "op": "pivot", "x": x, "y": y }));
    let metadata = scope(json!({ "layerIds": ["base"], "allowLayerChanges": true }));
    throws(run(&doc, vec![pivot(2, 4)]), "LAYER_CHANGE_FORBIDDEN");
    assert_eq!(
        run_in(&doc, vec![pivot(2, 4)], &metadata)
            .unwrap()
            .document
            .pivot,
        Pivot { x: 2.0, y: 4.0 }
    );
    throws(run_in(&doc, vec![pivot(5, 4)], &metadata), "INVALID_PIVOT");
}

#[test]
fn protects_a_locked_hidden_layer_from_global_palette_recoloring() {
    let mut doc = run(&make(4, 4), vec![base_points(&[[0, 0, 1]])])
        .unwrap()
        .document;
    doc.layers[0].locked = true;
    doc.layers[0].visible = false;
    let colors = scope(json!({ "layerIds": ["base"], "allowPaletteChanges": true }));
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "palette", "colors": ["#00000000", "#00FF00", "#0000FF", "#FFFFFF"] }),
            )],
            &colors,
        ),
        "LAYER_LOCKED",
    );
    assert!(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "palette", "colors": ["#00000000", "#FF0000", "#00FF00", "#FFFFFF"] })
            )],
            &colors
        )
        .unwrap()
        .validation
        .valid
    );
}
