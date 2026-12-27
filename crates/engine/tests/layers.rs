//! Moving, flipping and rotating selections, and changing layers.
mod common;

use std::ptr;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::types::{CreateDocumentInput, EditScope, PixelLayer};
use serde_json::{Value, json};

fn duplicate() -> Value {
    json!({ "op": "duplicate_layer", "layerId": "base", "id": "copy", "name": "Copy" })
}

#[test]
fn duplicates_a_layer_directly_above_its_source_with_independent_pixels_and_unchanged_source_data()
{
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[("base", "Base"), ("top", "Top")]),
        ..options(2, 1)
    })
    .unwrap();
    set_cel(&mut doc, 0, vec![1, 2], 0);
    let before = doc.clone();
    let full = scope(json!({ "layerIds": ["base", "top"], "allowLayerChanges": true }));
    let copied = run_in(&doc, vec![op(duplicate())], &full).unwrap();
    assert_eq!(
        layer_ids(&copied.document),
        strings(&["base", "copy", "top"])
    );
    assert_eq!(
        copied.document.layers[1],
        PixelLayer {
            id: "copy".to_string(),
            name: "Copy".to_string(),
            ..before.layers[0].clone()
        }
    );
    assert_eq!(cel(&copied.document, 1, 0), cel(&before, 0, 0));
    assert!(!ptr::eq(
        cel(&copied.document, 1, 0),
        cel(&copied.document, 0, 0)
    ));
    let edited = run_in(
        &doc,
        vec![op(duplicate()), points(&[[0, 0, 3]], "copy", None)],
        &full,
    )
    .unwrap();
    assert_eq!(edited.document.layers[0], before.layers[0]);
    assert_eq!(*cel(&edited.document, 1, 0), vec![3, 2]);
    assert_eq!(doc, before);
}

#[test]
fn retains_hidden_and_locked_flags_when_duplicating_and_prevents_edits_to_a_locked_copy() {
    let mut doc = make(4, 4);
    cel_mut(&mut doc, 0, 0)[0] = 1;
    doc.layers[0].visible = false;
    doc.layers[0].locked = true;
    let before = doc.clone();
    let full = scope(json!({ "layerIds": ["base"], "allowLayerChanges": true }));
    let copied = run_in(&doc, vec![op(duplicate())], &full).unwrap();
    assert_eq!(
        (
            copied.document.layers[1].visible,
            copied.document.layers[1].locked
        ),
        (false, true)
    );
    assert_eq!(cel(&copied.document, 1, 0), cel(&doc, 0, 0));
    throws(
        run_in(
            &doc,
            vec![op(duplicate()), points(&[[0, 0, 2]], "copy", None)],
            &full,
        ),
        "LAYER_LOCKED",
    );
    assert_eq!(doc, before);
}

#[test]
fn requires_full_metadata_scope_a_unique_valid_id_and_room_below_the_layer_limit_to_duplicate() {
    let doc = create_document(&CreateDocumentInput {
        layers: layers(&[("base", "Base"), ("top", "Top")]),
        ..options(1, 1)
    })
    .unwrap();
    let full = json!({ "layerIds": ["base", "top"], "allowLayerChanges": true });
    throws(run(&doc, vec![op(duplicate())]), "LAYER_CHANGE_FORBIDDEN");
    throws(
        run_in(
            &doc,
            vec![op(duplicate())],
            &scope(json!({ "layerIds": ["base"], "allowLayerChanges": true })),
        ),
        "LAYER_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(
            &doc,
            vec![op(duplicate())],
            &scope(merge(
                full.clone(),
                json!({ "rect": { "x": 0, "y": 0, "width": 1, "height": 1 } }),
            )),
        ),
        "LAYER_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(
            &doc,
            vec![op(merge(duplicate(), json!({ "id": "top" })))],
            &scope(full.clone()),
        ),
        "INVALID_LAYERS",
    );
    throws(
        run_in(
            &doc,
            vec![op(merge(duplicate(), json!({ "id": "bad id" })))],
            &scope(full.clone()),
        ),
        "INVALID_LAYER",
    );
    throws(
        run_in(
            &doc,
            vec![op(merge(duplicate(), json!({ "layerId": "missing" })))],
            &scope(full),
        ),
        "UNKNOWN_LAYER",
    );
    let names: Vec<(String, String)> = (0..32)
        .map(|i| (format!("layer_{i}"), format!("Layer {i}")))
        .collect();
    let all_layers: Vec<(&str, &str)> = names
        .iter()
        .map(|(id, name)| (id.as_str(), name.as_str()))
        .collect();
    let full_doc = create_document(&CreateDocumentInput {
        layers: layers(&all_layers),
        ..options(1, 1)
    })
    .unwrap();
    throws(
        run_in(
            &full_doc,
            vec![op(merge(duplicate(), json!({ "layerId": "layer_0" })))],
            &EditScope {
                layer_ids: layer_ids(&full_doc),
                allow_layer_changes: Some(true),
                ..EditScope::default()
            },
        ),
        "INVALID_LAYERS",
    );
}

#[test]
fn moves_overlapping_rectangles_from_a_stable_source_snapshot_and_clears_the_source() {
    let doc = run(&make(4, 4), vec![base_points(&[[0, 0, 1], [1, 0, 2]])])
        .unwrap()
        .document;
    let area = json!({ "x": 0, "y": 0, "width": 2, "height": 1 });
    let moved = run(
        &doc,
        vec![op(
            json!({ "op": "move", "layerId": "base", "dx": 1, "dy": 0, "rect": area }),
        )],
    )
    .unwrap()
    .document;
    assert_eq!(cel(&moved, 0, 0)[0..4], [0, 1, 2, 0]);
    let copied = run(
        &doc,
        vec![op(
            json!({ "op": "copy", "layerId": "base", "dx": 0, "dy": 1, "rect": area }),
        )],
    )
    .unwrap()
    .document;
    assert_eq!(cel(&copied, 0, 0)[0..6], [1, 2, 0, 0, 1, 2]);
}

#[test]
fn rejects_clipped_opaque_transforms_atomically_but_permits_discarded_transparent_padding() {
    let doc = run(&make(4, 4), vec![base_points(&[[3, 0, 1]])])
        .unwrap()
        .document;
    let before = doc.clone();
    for name in ["move", "copy"] {
        throws(
            run(
                &doc,
                vec![op(
                    json!({ "op": name, "layerId": "base", "dx": 1, "dy": 0 }),
                )],
            ),
            "OUT_OF_BOUNDS",
        );
    }
    assert_eq!(doc, before);
    let small = run(&make(4, 4), vec![base_points(&[[0, 0, 1]])])
        .unwrap()
        .document;
    assert_eq!(
        get(
            &run(
                &small,
                vec![op(
                    json!({ "op": "move", "layerId": "base", "dx": 1, "dy": 0 })
                )]
            )
            .unwrap()
            .document,
            1,
            0
        ),
        1
    );
}

#[test]
fn flips_a_selection_and_rotates_clockwise_at_its_origin_into_swapped_dimensions() {
    let doc = run(&make(4, 4), vec![op(json!({ "op": "patch", "layerId": "base", "x": 0, "y": 0, "width": 2, "height": 3, "pixels": [1, 2, 3, 0, 2, 1] }))]).unwrap().document;
    let area = json!({ "x": 0, "y": 0, "width": 2, "height": 3 });
    let transformed = |operation: Value| {
        run(
            &doc,
            vec![op(merge(
                operation,
                json!({ "layerId": "base", "rect": area }),
            ))],
        )
        .unwrap()
        .document
    };
    let rotated = transformed(json!({ "op": "rotate", "turns": 1 }));
    assert_eq!(cel(&rotated, 0, 0)[0..4], [2, 3, 1, 0]);
    assert_eq!(cel(&rotated, 0, 0)[4..8], [1, 0, 2, 0]);
    assert_eq!(cel(&rotated, 0, 0)[8..12], [0, 0, 0, 0]);
    let flipped = transformed(json!({ "op": "flip", "axis": "x" }));
    assert_eq!(cel(&flipped, 0, 0)[0..4], [2, 1, 0, 0]);
    let half_turn = transformed(json!({ "op": "rotate", "turns": 2 }));
    assert_eq!(cel(&half_turn, 0, 0)[0..4], [1, 2, 0, 0]);
    assert_eq!(cel(&half_turn, 0, 0)[4..8], [0, 3, 0, 0]);
    let counter_clockwise = transformed(json!({ "op": "rotate", "turns": 3 }));
    assert_eq!(cel(&counter_clockwise, 0, 0)[0..4], [2, 0, 1, 0]);
    assert_eq!(cel(&counter_clockwise, 0, 0)[4..8], [1, 3, 2, 0]);
    let vertical_flip = transformed(json!({ "op": "flip", "axis": "y" }));
    assert_eq!(cel(&vertical_flip, 0, 0)[0..4], [2, 1, 0, 0]);
}

#[test]
fn mirrors_one_half_onto_the_other_and_keeps_the_middle_of_an_odd_size() {
    let doc = run(&make(4, 4), vec![op(json!({ "op": "patch", "layerId": "base", "x": 0, "y": 0, "width": 4, "height": 3, "pixels": [1, 2, 3, 0, 2, 2, 0, 0, 0, 0, 3, 1] }))]).unwrap().document;
    let mirrored = |from: &str, area: Value| {
        let operation = json!({ "op": "mirror", "layerId": "base", "from": from, "rect": area });
        let result = run(&doc, vec![op(operation)]).unwrap();
        cel(&result.document, 0, 0)[0..12].to_vec()
    };
    let rows = json!({ "x": 0, "y": 0, "width": 4, "height": 3 });
    assert_eq!(
        mirrored("left", rows.clone()),
        [1, 2, 2, 1, 2, 2, 2, 2, 0, 0, 0, 0]
    );
    assert_eq!(
        mirrored("right", rows.clone()),
        [0, 3, 3, 0, 0, 0, 0, 0, 1, 3, 3, 1]
    );
    assert_eq!(
        mirrored("top", rows.clone()),
        [1, 2, 3, 0, 2, 2, 0, 0, 1, 2, 3, 0]
    );
    assert_eq!(
        mirrored("bottom", rows),
        [0, 0, 3, 1, 2, 2, 0, 0, 0, 0, 3, 1]
    );
    // Three columns: the second one is the axis.
    let odd = json!({ "x": 0, "y": 0, "width": 3, "height": 1 });
    assert_eq!(mirrored("left", odd)[0..4], [1, 2, 1, 0]);
}

#[test]
fn adds_edits_reorders_and_removes_layers_using_one_full_scope_batch() {
    let result = run_in(
        &make(4, 4),
        vec![
            op(json!({ "op": "add_layer", "id": "sword", "name": "Sword" })),
            points(&[[2, 2, 1]], "sword", None),
            op(json!({ "op": "update_layer", "layerId": "sword", "name": "Weapon", "visible": false })),
            op(json!({ "op": "reorder_layers", "layerIds": ["sword", "base"] })),
            op(json!({ "op": "remove_layer", "layerId": "base" })),
        ],
        &scope(json!({ "layerIds": ["base"], "allowLayerChanges": true })),
    )
    .unwrap();
    assert_eq!(layer_ids(&result.document), strings(&["sword"]));
    assert_eq!(
        (
            result.document.layers[0].name.as_str(),
            result.document.layers[0].visible
        ),
        ("Weapon", false)
    );
    assert_eq!(result.validation.opaque_pixels, 0);
    throws(
        run_in(
            &make(4, 4),
            vec![op(json!({ "op": "remove_layer", "layerId": "base" }))],
            &scope(json!({ "layerIds": ["base"], "allowLayerChanges": true })),
        ),
        "INVALID_LAYERS",
    );
}
