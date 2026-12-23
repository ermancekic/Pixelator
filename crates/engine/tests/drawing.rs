//! Shapes, rows, fills and outlines, pixel by pixel.
mod common;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::types::{CreateDocumentInput, PixelDiff, PixelDocument, Rect};
use pixelator_engine::validate::validate_document;
use serde_json::{Value, json};

#[test]
fn replays_line_rectangle_ellipse_polygon_and_patch_without_changing_the_input() {
    let doc = make(8, 8);
    let before = doc.clone();
    let operations = vec![
        op(
            json!({ "op": "line", "layerId": "base", "x1": 0, "y1": 0, "x2": 7, "y2": 7, "color": 1 }),
        ),
        op(
            json!({ "op": "rect", "layerId": "base", "x": 1, "y": 1, "width": 4, "height": 3, "color": 2, "filled": false }),
        ),
        op(
            json!({ "op": "ellipse", "layerId": "base", "x": 4, "y": 0, "width": 4, "height": 5, "color": 3 }),
        ),
        op(
            json!({ "op": "polygon", "layerId": "base", "points": [[0, 5], [3, 5], [0, 7]], "color": 2 }),
        ),
        op(
            json!({ "op": "patch", "layerId": "base", "x": 6, "y": 6, "width": 2, "height": 2, "pixels": [1, 2, 3, 0] }),
        ),
    ];
    let a = run(&doc, operations.clone()).unwrap();
    let b = run(&doc, operations).unwrap();
    assert_eq!(a, b);
    assert_eq!(doc, before);
    assert_eq!(get(&a.document, 7, 7), 0);
    assert_eq!(get(&a.document, 6, 7), 3);
    assert!(a.validation.valid);
}

#[test]
fn writes_compact_rows_identically_to_patch_and_keeps_pixels_under_dot_in_over_mode() {
    let patched = run(&make(4, 4), vec![op(json!({ "op": "patch", "layerId": "base", "x": 1, "y": 1, "width": 3, "height": 2, "pixels": [1, 0, 3, 2, 2, 0] }))]).unwrap();
    let rows = run(
        &make(4, 4),
        vec![op(
            json!({ "op": "rows", "layerId": "base", "x": 1, "y": 1, "rows": ["1.3", "22."] }),
        )],
    )
    .unwrap();
    assert_eq!(rows.document, patched.document);
    assert_eq!(rows.diff, patched.diff);
    let over = run(&patched.document, vec![op(json!({ "op": "rows", "layerId": "base", "x": 1, "y": 1, "rows": ["..2", ".3."], "mode": "over" }))]).unwrap().document;
    assert_eq!(cel(&over, 0, 0)[4..12], [0, 1, 0, 2, 0, 2, 3, 0]);
    let wide_palette = std::iter::once("#00000000".to_string())
        .chain((1..=32).map(|i| format!("#0000{i:02x}")))
        .collect();
    let wide = create_document(&CreateDocumentInput {
        palette: Some(wide_palette),
        ..options(2, 1)
    })
    .unwrap();
    assert_eq!(
        *cel(
            &run(
                &wide,
                vec![op(
                    json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["aw"] })
                )]
            )
            .unwrap()
            .document,
            0,
            0
        ),
        vec![10, 32]
    );
}

#[test]
fn writes_indices_above_32_with_hex_rows_dots_or_00_as_transparency() {
    let doc = create_document(&CreateDocumentInput {
        palette: Some(big(255)),
        ..options(3, 2)
    })
    .unwrap();
    let hex = run(&doc, vec![op(json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["ff2101", "..00A0"], "encoding": "hex" }))]).unwrap().document;
    assert_eq!(*cel(&hex, 0, 0), vec![255, 33, 1, 0, 0, 160]);
    let over = run(&hex, vec![op(json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["..0280", "7f...."], "encoding": "hex", "mode": "over" }))]).unwrap().document;
    assert_eq!(*cel(&over, 0, 0), vec![255, 2, 128, 127, 0, 160]);
    let report = validate_document(&over);
    assert!(report.valid);
    assert_eq!(report.color_count, 5);
    throws(
        run(
            &doc,
            vec![op(
                json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["fff"], "encoding": "hex" }),
            )],
        ),
        "INVALID_ROWS",
    );
    throws(
        run(
            &doc,
            vec![op(
                json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["g1"], "encoding": "hex" }),
            )],
        ),
        "INVALID_ROWS",
    );
    let forty = create_document(&CreateDocumentInput {
        palette: Some(big(40)),
        ..options(2, 1)
    })
    .unwrap();
    throws(
        run(
            &forty,
            vec![op(
                json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["29"], "encoding": "hex" }),
            )],
        ),
        "INVALID_COLOR",
    );
}

#[test]
fn rejects_malformed_unknown_out_of_palette_or_clipped_rows_atomically() {
    let rows = |x: i64, rows: Value| {
        op(json!({ "op": "rows", "layerId": "base", "x": x, "y": 0, "rows": rows }))
    };
    throws(
        run(&make(4, 4), vec![rows(0, json!(["11", "1"]))]),
        "INVALID_ROWS",
    );
    throws(
        run(&make(4, 4), vec![rows(0, json!(["1A"]))]),
        "INVALID_ROWS",
    );
    throws(run(&make(4, 4), vec![rows(0, json!([]))]), "INVALID_ROWS");
    throws(
        run(&make(4, 4), vec![rows(0, json!(["4"]))]),
        "INVALID_COLOR",
    );
    throws(
        run(&make(4, 4), vec![rows(3, json!(["11"]))]),
        "INVALID_RECT",
    );
    throws(
        run_in(
            &make(4, 4),
            vec![rows(0, json!(["1"]))],
            &scope(
                json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 1, "height": 1 } }),
            ),
        ),
        "SCOPE_VIOLATION",
    );
}

#[test]
fn uses_exact_bresenham_pixels_for_a_line() {
    let doc = run(&make(4, 4), vec![op(json!({ "op": "line", "layerId": "base", "x1": 0, "y1": 0, "x2": 3, "y2": 3, "color": 1 }))]).unwrap().document;
    assert_eq!(
        *cel(&doc, 0, 0),
        vec![1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
    );
}

#[test]
fn fills_four_connected_cells_only_including_a_selection_boundary() {
    let initial =
        run(&make(3, 3), vec![op(json!({ "op": "patch", "layerId": "base", "x": 0, "y": 0, "width": 3, "height": 3, "pixels": [0, 1, 0, 1, 0, 1, 0, 1, 0] }))]).unwrap().document;
    let filled = run(
        &initial,
        vec![op(
            json!({ "op": "fill", "layerId": "base", "x": 0, "y": 0, "color": 2 }),
        )],
    )
    .unwrap()
    .document;
    assert_eq!(get(&filled, 0, 0), 2);
    assert_eq!(get(&filled, 1, 1), 0);
    let selected = run_in(
        &make(4, 4),
        vec![op(
            json!({ "op": "fill", "layerId": "base", "x": 1, "y": 1, "color": 2 }),
        )],
        &scope(
            json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }),
        ),
    )
    .unwrap();
    assert_eq!(selected.diff.changed_pixels, 4);
    assert_eq!(get(&selected.document, 0, 0), 0);
}

#[test]
fn fills_a_million_pixel_document_with_exact_diagnostics_and_an_independent_result() {
    let doc = make(1024, 1024);
    let filled = run(
        &doc,
        vec![op(
            json!({ "op": "fill", "layerId": "base", "x": 1023, "y": 1023, "color": 2 }),
        )],
    )
    .unwrap();
    assert_eq!(
        filled.diff,
        PixelDiff {
            changed_pixels: 1024 * 1024,
            changed_layers: strings(&["base"]),
            changed_frames: strings(&["frame-1"]),
            bounding_box: Some(Rect::new(0, 0, 1024, 1024)),
        }
    );
    let report = &filled.validation;
    assert!(report.valid);
    assert_eq!(
        (
            report.color_count,
            report.opaque_pixels,
            report.isolated_pixels
        ),
        (1, 1024 * 1024, 0)
    );
    assert!(cel(&filled.document, 0, 0).iter().all(|&value| value == 2));
    assert!(cel(&doc, 0, 0).iter().all(|&value| value == 0));
}

#[test]
fn fills_disconnected_equal_indices_globally_within_the_selection() {
    let doc = run(
        &make(5, 1),
        vec![base_points(&[[0, 0, 1], [2, 0, 1], [4, 0, 1]])],
    )
    .unwrap()
    .document;
    let selected = run_in(
        &doc,
        vec![op(json!({ "op": "fill", "layerId": "base", "x": 2, "y": 0, "color": 2, "contiguous": false }))],
        &scope(json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 0, "width": 4, "height": 1 } })),
    )
    .unwrap();
    assert_eq!(*cel(&selected.document, 0, 0), vec![1, 0, 2, 0, 2]);
    assert_eq!(*cel(&doc, 0, 0), vec![1, 0, 1, 0, 1]);
    assert_eq!(selected.diff.changed_pixels, 2);
}

#[test]
fn fills_a_blank_layer_inside_a_separate_visible_outline_without_changing_the_reference_layer() {
    let doc = create_document(&CreateDocumentInput {
        layers: layers(&[("color", "Color"), ("outline", "Outline")]),
        ..options(5, 3)
    })
    .unwrap();
    let outlined =
        run(&doc, vec![op(json!({ "op": "rect", "layerId": "outline", "x": 0, "y": 0, "width": 5, "height": 3, "color": 1, "filled": false }))]).unwrap().document;
    let before = outlined.clone();
    let color_scope = scope(json!({ "layerIds": ["color"] }));
    let filled =
        run_in(&outlined, vec![op(json!({ "op": "fill", "layerId": "color", "x": 1, "y": 1, "color": 2, "reference": "composite" }))], &color_scope).unwrap();
    assert_eq!(
        *cel(&filled.document, 0, 0),
        vec![0, 0, 0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(filled.document.layers[1], before.layers[1]);
    assert_eq!(cel(&filled.document, 1, 0), cel(&before, 1, 0));
    assert_eq!(outlined, before);
    assert_eq!(filled.diff.changed_layers, strings(&["color"]));
    assert_eq!(
        run_in(
            &outlined,
            vec![op(
                json!({ "op": "fill", "layerId": "color", "x": 1, "y": 1, "color": 2 })
            )],
            &color_scope
        )
        .unwrap()
        .diff
        .changed_pixels,
        15
    );
}

#[test]
fn samples_topmost_visible_indices_through_transparency_even_when_paint_matches_the_sampled_color()
{
    let mut doc = create_document(&CreateDocumentInput {
        layers: layers(&[
            ("background", "Background"),
            ("paint", "Paint"),
            ("cover", "Cover"),
            ("hidden", "Hidden"),
        ]),
        ..options(4, 1)
    })
    .unwrap();
    set_cel(&mut doc, 0, vec![1, 1, 1, 1], 0);
    set_cel(&mut doc, 2, vec![0, 2, 0, 2], 0);
    set_cel(&mut doc, 3, vec![3, 3, 3, 3], 0);
    doc.layers[3].visible = false;
    let operation = json!({ "op": "fill", "layerId": "paint", "x": 0, "y": 0, "color": 1, "reference": "composite" });
    let paint = scope(json!({ "layerIds": ["paint"] }));
    assert_eq!(
        *cel(
            &run_in(&doc, vec![op(operation.clone())], &paint)
                .unwrap()
                .document,
            1,
            0
        ),
        vec![1, 0, 0, 0]
    );
    let global = run_in(
        &doc,
        vec![op(merge(operation.clone(), json!({ "contiguous": false })))],
        &paint,
    )
    .unwrap();
    assert_eq!(*cel(&global.document, 1, 0), vec![1, 0, 1, 0]);
    assert_eq!(global.document.layers, doc.layers);
    let others = |doc: &PixelDocument| {
        doc.frames[0]
            .cels
            .iter()
            .filter(|(id, _)| *id != "paint")
            .map(|(id, pixels)| (id.clone(), pixels.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(others(&global.document), others(&doc));
    let selected = run_in(
        &doc,
        vec![op(merge(operation, json!({ "x": 2, "contiguous": false })))],
        &scope(
            json!({ "layerIds": ["paint"], "rect": { "x": 1, "y": 0, "width": 3, "height": 1 } }),
        ),
    )
    .unwrap();
    assert_eq!(*cel(&selected.document, 1, 0), vec![0, 0, 1, 0]);
}

#[test]
fn keeps_composite_flood_traversal_inside_the_edit_rectangle_and_respects_target_locks() {
    let mut doc = make(4, 4);
    let operation = op(
        json!({ "op": "fill", "layerId": "base", "x": 1, "y": 1, "color": 2, "reference": "composite" }),
    );
    let selected = run_in(
        &doc,
        vec![operation.clone()],
        &scope(
            json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }),
        ),
    )
    .unwrap();
    assert_eq!(selected.diff.changed_pixels, 4);
    assert_eq!(selected.diff.bounding_box, Some(Rect::new(1, 1, 2, 2)));
    throws(
        run_in(
            &doc,
            vec![operation.clone()],
            &scope(
                json!({ "layerIds": ["base"], "rect": { "x": 0, "y": 0, "width": 1, "height": 1 } }),
            ),
        ),
        "SCOPE_VIOLATION",
    );
    doc.layers[0].locked = true;
    throws(run(&doc, vec![operation]), "LAYER_LOCKED");
}

#[test]
fn adds_exactly_one_eight_neighbor_outline_without_expanding_the_source_repeatedly() {
    let doc = run(
        &make(5, 5),
        vec![
            base_points(&[[2, 2, 1]]),
            op(json!({ "op": "outline", "layerId": "base", "color": 2 })),
        ],
    )
    .unwrap()
    .document;
    assert_eq!(count(cel(&doc, 0, 0), 2), 8);
    assert_eq!(get(&doc, 2, 2), 1);
    assert_eq!(get(&doc, 0, 0), 0);
}

#[test]
fn rejects_unsafe_fractional_off_canvas_or_malformed_point_patch_operations() {
    throws(
        run(&make(4, 4), vec![base_points(&[[4, 0, 1]])]),
        "OUT_OF_BOUNDS",
    );
    throws(
        run(&make(4, 4), vec![base_points(&[[0, 0, 9]])]),
        "INVALID_COLOR",
    );
    throws(
        run(
            &make(4, 4),
            vec![base_points(&[[MAX_SAFE_INTEGER + 1, 0, 1]])],
        ),
        "INVALID_COORDINATE",
    );
    throws(run(&make(4, 4), vec![base_points(&[])]), "INVALID_POINTS");
    throws(
        run(
            &make(4, 4),
            vec![op(
                json!({ "op": "line", "layerId": "base", "x1": 0, "y1": 0, "x2": MAX_SAFE_INTEGER, "y2": 0, "color": 0 }),
            )],
        ),
        "OUT_OF_BOUNDS",
    );
    throws(
        run(
            &make(4, 4),
            vec![op(
                json!({ "op": "patch", "layerId": "base", "x": 0, "y": 0, "width": 2, "height": 2, "pixels": [1] }),
            )],
        ),
        "INVALID_PATCH",
    );
    throws(
        run(
            &make(4, 4),
            vec![op(
                json!({ "op": "patch", "layerId": "base", "x": 0, "y": 0, "width": 1, "height": 1, "pixels": [9] }),
            )],
        ),
        "INVALID_COLOR",
    );
    // reference "unknown", contiguous 1 and the op "explode" are rejected when the typed operation is read.
}
