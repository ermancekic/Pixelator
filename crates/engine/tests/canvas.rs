//! Selection masks, canvas size, merged layers and remapped palettes.
mod common;

use common::*;
use pixelator_engine::color::nearest_color;
use pixelator_engine::document::{composite, create_document};
use pixelator_engine::operations::Operation;
use pixelator_engine::types::{CreateDocumentInput, EditScope, Pivot, PixelDocument, Rect};
use pixelator_engine::validate::validate_document;
use serde_json::{Value, json};

fn full(doc: &PixelDocument, extra: Value) -> EditScope {
    scope(merge(
        json!({ "layerIds": layer_ids(doc), "allowLayerChanges": true, "allowPaletteChanges": true, "allowFrameChanges": true }),
        extra,
    ))
}
fn layered() -> PixelDocument {
    create_document(&CreateDocumentInput {
        layers: layers(&[("a", "A"), ("b", "B"), ("c", "C")]),
        ..options(4, 4)
    })
    .unwrap()
}
fn merge_op(ids: &[&str]) -> Operation {
    op(json!({ "op": "merge_layers", "layerIds": ids }))
}
fn palette_op(colors: &[&str], extra: Value) -> Operation {
    op(merge(json!({ "op": "palette", "colors": colors }), extra))
}

#[test]
fn writes_only_masked_pixels_and_keeps_fill_replace_and_outline_inside_the_mask() {
    let doc = make(4, 4);
    let masked = scope(
        json!({ "layerIds": ["base"], "rect": { "x": 0, "y": 0, "width": 2, "height": 2 }, "mask": ["#.", "##"] }),
    );
    throws(
        run_in(&doc, vec![base_points(&[[1, 0, 1]])], &masked),
        "SCOPE_VIOLATION",
    );
    let filled = run_in(
        &doc,
        vec![op(
            json!({ "op": "fill", "layerId": "base", "x": 0, "y": 0, "color": 1 }),
        )],
        &masked,
    )
    .unwrap();
    assert_eq!(filled.diff.changed_pixels, 3);
    let d = &filled.document;
    assert_eq!(
        [get(d, 0, 0), get(d, 1, 0), get(d, 0, 1), get(d, 1, 1)],
        [1, 0, 1, 1]
    );
    let global = run_in(&doc, vec![op(json!({ "op": "fill", "layerId": "base", "x": 0, "y": 1, "color": 2, "contiguous": false }))], &masked).unwrap();
    assert_eq!(global.diff.changed_pixels, 3);
    let replaced = run_in(
        &filled.document,
        vec![op(json!({ "op": "replace", "layerId": "base", "from": 1, "to": 2 }))],
        &scope(json!({ "layerIds": ["base"], "rect": { "x": 0, "y": 0, "width": 2, "height": 2 }, "mask": ["##", ".#"] })),
    )
    .unwrap();
    let r = &replaced.document;
    assert_eq!([get(r, 0, 0), get(r, 0, 1), get(r, 1, 1)], [2, 1, 2]);
    let dot = run(&make(5, 5), vec![base_points(&[[2, 2, 1]])])
        .unwrap()
        .document;
    let outlined = run_in(
        &dot,
        vec![op(json!({ "op": "outline", "layerId": "base", "color": 2 }))],
        &scope(json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 3, "height": 1 }, "mask": ["#.#"] })),
    )
    .unwrap();
    assert_eq!(outlined.diff.changed_pixels, 2);
    throws(
        run_in(
            &doc,
            vec![base_points(&[[0, 0, 1]])],
            &scope(json!({ "layerIds": ["base"], "mask": ["#"] })),
        ),
        "INVALID_SCOPE",
    );
    throws(
        run_in(
            &doc,
            vec![base_points(&[[0, 0, 1]])],
            &scope(
                json!({ "layerIds": ["base"], "rect": { "x": 0, "y": 0, "width": 2, "height": 1 }, "mask": ["#"] }),
            ),
        ),
        "INVALID_SCOPE",
    );
}

#[test]
fn outlines_four_neighbor_inside_a_rect_and_around_the_visible_composite_on_another_layer() {
    let dot = run(&make(5, 5), vec![base_points(&[[2, 2, 1]])])
        .unwrap()
        .document;
    let plus = run(
        &dot,
        vec![op(
            json!({ "op": "outline", "layerId": "base", "color": 2, "corners": false }),
        )],
    )
    .unwrap()
    .document;
    assert_eq!(count(cel(&plus, 0, 0), 2), 4);
    let half = run(&dot, vec![op(json!({ "op": "outline", "layerId": "base", "color": 2, "rect": { "x": 0, "y": 0, "width": 5, "height": 2 } }))]).unwrap().document;
    assert_eq!(count(cel(&half, 0, 0), 2), 3);
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[("line", "Line"), ("art", "Art")]),
        ..options(5, 5)
    })
    .unwrap();
    doc = run(
        &doc,
        vec![
            points(&[[2, 2, 1]], "art", None),
            op(json!({ "op": "outline", "layerId": "line", "color": 3, "reference": "composite" })),
        ],
    )
    .unwrap()
    .document;
    assert_eq!(count(cel(&doc, 0, 0), 3), 8);
    assert_eq!(opaque(cel(&doc, 1, 0)), 1);
}

#[test]
fn draws_polygon_outlines_without_filling_the_interior() {
    let doc = run(&make(5, 5), vec![op(json!({ "op": "polygon", "layerId": "base", "points": [[0, 0], [4, 0], [4, 4], [0, 4]], "color": 1, "filled": false }))]).unwrap().document;
    assert_eq!(opaque(cel(&doc, 0, 0)), 16);
    assert_eq!(get(&doc, 2, 2), 0);
}

#[test]
fn merges_visible_layers_into_the_lowest_one_without_changing_the_rendered_image() {
    let mut doc = run(
        &layered(),
        vec![
            points(&[[0, 0, 1], [1, 0, 1]], "a", None),
            points(&[[1, 0, 2]], "b", None),
            points(&[[2, 0, 3]], "c", None),
        ],
    )
    .unwrap()
    .document;
    let before = composite(&doc, None).unwrap();
    let merged = run_in(&doc, vec![merge_op(&["b", "a"])], &full(&doc, json!({}))).unwrap();
    assert_eq!(layer_ids(&merged.document), strings(&["a", "c"]));
    assert_eq!(cel(&merged.document, 0, 0)[0..3], [1, 2, 0]);
    assert_eq!(composite(&merged.document, None).unwrap(), before);
    throws(
        run_in(&doc, vec![merge_op(&["a", "c"])], &full(&doc, json!({}))),
        "Visible layers between",
    );
    doc = run_in(
        &doc,
        vec![op(
            json!({ "op": "update_layer", "layerId": "b", "visible": false }),
        )],
        &full(&doc, json!({})),
    )
    .unwrap()
    .document;
    let skipping = run_in(&doc, vec![merge_op(&["a", "c"])], &full(&doc, json!({})))
        .unwrap()
        .document;
    assert_eq!(layer_ids(&skipping), strings(&["a", "b"]));
    throws(
        run_in(&doc, vec![merge_op(&["a", "b"])], &full(&doc, json!({}))),
        "Only visible layers",
    );
    throws(
        run_in(
            &doc,
            vec![merge_op(&["a", "c"])],
            &scope(json!({ "layerIds": ["a", "b", "c"] })),
        ),
        "LAYER_CHANGE_FORBIDDEN",
    );
    doc.layers[0].locked = true;
    throws(
        run_in(&doc, vec![merge_op(&["a", "c"])], &full(&doc, json!({}))),
        "LAYER_LOCKED",
    );
}

#[test]
fn merges_every_frame_of_an_animation() {
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[("a", "A"), ("b", "B")]),
        frames: frames(&[("f1", None), ("f2", None)]),
        ..options(2, 1)
    })
    .unwrap();
    doc = run(
        &doc,
        vec![
            points(&[[0, 0, 1]], "a", Some("f1")),
            points(&[[1, 0, 2]], "b", Some("f2")),
        ],
    )
    .unwrap()
    .document;
    let merged = run_in(&doc, vec![merge_op(&["a", "b"])], &full(&doc, json!({})))
        .unwrap()
        .document;
    assert_eq!(
        merged
            .frames
            .iter()
            .map(|frame| frame.cels["a"].clone())
            .collect::<Vec<_>>(),
        vec![vec![1, 0], vec![0, 2]]
    );
    assert_eq!(merged.frames[1].cels.keys().collect::<Vec<_>>(), vec!["a"]);
}

#[test]
fn pads_crops_and_shifts_every_layer_and_frame_moving_the_pivot() {
    let mut doc = create_document(&CreateDocumentInput {
        frames: frames(&[("f1", None), ("f2", None)]),
        ..options(3, 2)
    })
    .unwrap();
    doc = run(
        &doc,
        vec![
            points(&[[0, 0, 1], [2, 1, 2]], "base", Some("f1")),
            points(&[[1, 1, 3]], "base", Some("f2")),
        ],
    )
    .unwrap()
    .document;
    let resize = |width: i64, height: i64, offset: Option<(i64, i64)>| {
        let mut value = json!({ "op": "resize_canvas", "width": width, "height": height });
        if let Some((x, y)) = offset {
            value = merge(value, json!({ "offsetX": x, "offsetY": y }));
        }
        op(value)
    };
    let padded = run_in(
        &doc,
        vec![resize(5, 4, Some((1, 1)))],
        &full(&doc, json!({})),
    )
    .unwrap();
    assert_eq!(
        (
            padded.document.width,
            padded.document.height,
            padded.document.pivot
        ),
        (5, 4, Pivot { x: 2.5, y: 2.0 })
    );
    assert_eq!(padded.document.frames[0].cels["base"][5 + 1], 1);
    assert_eq!(padded.document.frames[0].cels["base"][2 * 5 + 3], 2);
    assert_eq!(padded.document.frames[1].cels["base"][2 * 5 + 2], 3);
    assert_eq!(padded.diff.changed_pixels, 40);
    assert_eq!(padded.diff.changed_frames, strings(&["f1", "f2"]));
    assert_eq!(padded.diff.bounding_box, Some(Rect::new(0, 0, 5, 4)));
    let cropped = run_in(
        &doc,
        vec![resize(2, 1, Some((-1, -1)))],
        &full(&doc, json!({})),
    )
    .unwrap()
    .document;
    assert_eq!(
        cropped
            .frames
            .iter()
            .map(|frame| frame.cels["base"].clone())
            .collect::<Vec<_>>(),
        vec![vec![0, 2], vec![3, 0]]
    );
    assert_eq!(cropped.pivot, Pivot { x: 0.5, y: 0.0 });
    assert!(validate_document(&cropped).valid);
    let drawn = run_in(
        &doc,
        vec![resize(6, 2, None), points(&[[5, 1, 1]], "base", Some("f2"))],
        &full(&doc, json!({})),
    )
    .unwrap()
    .document;
    assert_eq!(drawn.frames[1].cels["base"][11], 1);
    throws(
        run_in(
            &doc,
            vec![resize(2, 2, None)],
            &scope(json!({ "layerIds": ["base"] })),
        ),
        "LAYER_CHANGE_FORBIDDEN",
    );
    throws(
        run_in(&doc, vec![resize(0, 2, None)], &full(&doc, json!({}))),
        "INVALID_SIZE",
    );
    doc.layers[0].locked = true;
    throws(
        run_in(&doc, vec![resize(2, 2, None)], &full(&doc, json!({}))),
        "LAYER_LOCKED",
    );
    assert_eq!(
        run_in(&doc, vec![resize(4, 2, None)], &full(&doc, json!({})))
            .unwrap()
            .document
            .width,
        4
    );
}

#[test]
fn remaps_pixels_to_the_nearest_colors_of_a_new_palette_and_keeps_locked_layers_exact() {
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[("a", "A"), ("b", "B")]),
        ..options(3, 1)
    })
    .unwrap();
    doc = run(
        &doc,
        vec![points(&[[0, 0, 1], [1, 0, 2], [2, 0, 3]], "a", None)],
    )
    .unwrap()
    .document;
    let nearest = json!({ "remap": "nearest" });
    let remapped = run_in(
        &doc,
        vec![palette_op(
            &["#00000000", "#F0F0F0", "#EE1010"],
            nearest.clone(),
        )],
        &full(&doc, json!({})),
    )
    .unwrap()
    .document;
    assert_eq!(*cel(&remapped, 0, 0), vec![2, 2, 1]);
    throws(
        run_in(
            &doc,
            vec![palette_op(&["#00000000", "#F0F0F0", "#EE1010"], json!({}))],
            &full(&doc, json!({})),
        ),
        "INVALID_PIXELS",
    );
    doc.layers[0].locked = true;
    throws(
        run_in(
            &doc,
            vec![palette_op(
                &["#00000000", "#F0F0F0", "#EE1010"],
                nearest.clone(),
            )],
            &full(&doc, json!({})),
        ),
        "LAYER_LOCKED",
    );
    let reordered = run_in(
        &doc,
        vec![palette_op(
            &["#00000000", "#FFFFFF", "#0000FF", "#FF0000"],
            nearest,
        )],
        &full(&doc, json!({})),
    )
    .unwrap()
    .document;
    assert_eq!(*cel(&reordered, 0, 0), vec![3, 2, 1]);
}

#[test]
fn finds_the_perceptually_nearest_opaque_palette_color() {
    assert_eq!(nearest_color("#FE0101", &palette()), 1);
    assert_eq!(
        nearest_color("#000000", &["#00000000", "#101010", "#FFFFFF"]),
        1
    );
}

#[test]
fn raises_and_lowers_the_color_budget_together_with_the_palette() {
    let doc = run(&make(4, 4), vec![base_points(&[[0, 0, 1], [1, 0, 3]])])
        .unwrap()
        .document;
    assert_eq!(doc.max_colors, 3);
    let grown: Vec<String> = palette()
        .into_iter()
        .chain(strings(&["#00FF00", "#FFFF00"]))
        .collect();
    let budget = |colors: &[String], max_colors: Option<i64>| {
        let mut value = json!({ "op": "palette", "colors": colors });
        if let Some(max_colors) = max_colors {
            value = merge(value, json!({ "maxColors": max_colors }));
        }
        op(value)
    };
    throws(
        run_in(&doc, vec![budget(&grown, None)], &full(&doc, json!({}))),
        "INVALID_PALETTE",
    );
    let raised = run_in(&doc, vec![budget(&grown, Some(24))], &full(&doc, json!({}))).unwrap();
    assert_eq!(
        (raised.document.max_colors, &raised.document.palette),
        (24, &grown)
    );
    assert_eq!(cel(&raised.document, 0, 0), cel(&doc, 0, 0));
    assert_eq!(raised.diff.changed_pixels, 0);
    assert_eq!(
        run_in(
            &raised.document,
            vec![budget(&grown, Some(5))],
            &full(&doc, json!({}))
        )
        .unwrap()
        .document
        .max_colors,
        5
    );
    throws(
        run_in(
            &raised.document,
            vec![budget(&grown, Some(4))],
            &full(&doc, json!({})),
        ),
        "INVALID_PALETTE",
    );
    let wide = run_in(
        &doc,
        vec![budget(&big(200), Some(255))],
        &full(&doc, json!({})),
    )
    .unwrap()
    .document;
    assert_eq!((wide.max_colors, wide.palette), (255, big(200)));
    throws(
        run_in(
            &doc,
            vec![budget(&palette(), Some(256))],
            &full(&doc, json!({})),
        ),
        "INVALID_COLOR_LIMIT",
    );
    throws(
        run_in(
            &doc,
            vec![budget(&grown, Some(24))],
            &scope(json!({ "layerIds": ["base"] })),
        ),
        "PALETTE_CHANGE_FORBIDDEN",
    );
    let locked = PixelDocument {
        palette_locked: true,
        ..doc.clone()
    };
    throws(
        run_in(
            &locked,
            vec![budget(&palette(), Some(24))],
            &full(&locked, json!({})),
        ),
        "PALETTE_LOCKED",
    );
}
