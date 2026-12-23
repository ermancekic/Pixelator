//! Port of tests/engine.test.ts (with the helpers of tests/helpers.ts). TypeScript cases that pass values the Rust
//! types cannot hold (fractions, NaN, holes in arrays, unknown enum strings, null documents) are left out or replaced
//! by the nearest typed input; each place says so.
use std::ptr;

use indexmap::IndexMap;
use pixelator_engine::engine::*;
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::types::*;
use serde_json::{Value, json};

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}
fn palette() -> Vec<String> {
    strings(&["#00000000", "#FF0000", "#0000FF", "#FFFFFF"])
}
/// Options with the test palette.
fn options(width: i64, height: i64) -> CreateDocumentInput {
    CreateDocumentInput {
        width,
        height,
        palette: Some(palette()),
        ..CreateDocumentInput::default()
    }
}
fn layers(items: &[(&str, &str)]) -> Option<Vec<LayerInput>> {
    Some(
        items
            .iter()
            .map(|(id, name)| LayerInput {
                id: id.to_string(),
                name: name.to_string(),
            })
            .collect(),
    )
}
fn frames(items: &[(&str, Option<i64>)]) -> Option<Vec<FrameInput>> {
    Some(
        items
            .iter()
            .map(|(id, duration_ms)| FrameInput {
                id: id.to_string(),
                duration_ms: *duration_ms,
            })
            .collect(),
    )
}
fn make(width: i64, height: i64) -> PixelDocument {
    create_document(&options(width, height)).unwrap()
}
/// Transparency plus count distinct opaque colors.
fn big(count: usize) -> Vec<String> {
    std::iter::once("#00000000".to_string())
        .chain((1..=count).map(|i| format!("#{i:06x}")))
        .collect()
}
fn op(value: Value) -> Operation {
    serde_json::from_value(value).expect("a valid operation")
}
fn scope(value: Value) -> EditScope {
    serde_json::from_value(value).expect("a valid edit scope")
}
/// Adds the fields of extra to value.
fn merge(mut value: Value, extra: Value) -> Value {
    if let (Value::Object(fields), Value::Object(extra)) = (&mut value, extra) {
        fields.extend(extra);
    }
    value
}
fn layer_ids(doc: &PixelDocument) -> Vec<String> {
    doc.layers.iter().map(|layer| layer.id.clone()).collect()
}
fn frame_ids(doc: &PixelDocument) -> Vec<String> {
    doc.frames.iter().map(|frame| frame.id.clone()).collect()
}
fn run(doc: &PixelDocument, operations: Vec<Operation>) -> AppResult<AppliedOperations> {
    apply_operations(
        doc,
        &operations,
        &EditScope {
            layer_ids: layer_ids(doc),
            ..EditScope::default()
        },
        None,
    )
}
fn run_in(
    doc: &PixelDocument,
    operations: Vec<Operation>,
    scope: &EditScope,
) -> AppResult<AppliedOperations> {
    apply_operations(doc, &operations, scope, None)
}
fn points(data: &[[i64; 3]], layer_id: &str, frame_id: Option<&str>) -> Operation {
    let mut value = json!({ "op": "pixels", "layerId": layer_id, "points": data });
    if let Some(frame_id) = frame_id {
        value = merge(value, json!({ "frameId": frame_id }));
    }
    op(value)
}
fn base_points(data: &[[i64; 3]]) -> Operation {
    points(data, "base", None)
}
/// Raster of a layer in a frame, addressed by position in the document's lists.
fn cel(doc: &PixelDocument, layer: usize, frame: usize) -> &Vec<u8> {
    &doc.frames[frame].cels[doc.layers[layer].id.as_str()]
}
fn cel_mut(doc: &mut PixelDocument, layer: usize, frame: usize) -> &mut Vec<u8> {
    let id = doc.layers[layer].id.clone();
    doc.frames[frame].cels.get_mut(&id).unwrap()
}
fn set_cel(doc: &mut PixelDocument, layer: usize, pixels: Vec<u8>, frame: usize) {
    *cel_mut(doc, layer, frame) = pixels;
}
fn get(doc: &PixelDocument, x: i64, y: i64) -> u8 {
    cel(doc, 0, 0)[(y * doc.width + x) as usize]
}
fn count(pixels: &[u8], value: u8) -> usize {
    pixels.iter().filter(|&&pixel| pixel == value).count()
}
fn opaque(pixels: &[u8]) -> usize {
    pixels.iter().filter(|&&pixel| pixel != 0).count()
}
/// expect(...).toThrow(text): the error's "CODE: message" contains text.
#[track_caller]
fn throws<T: std::fmt::Debug>(result: AppResult<T>, text: &str) {
    match result {
        Ok(value) => panic!("expected an error containing {text:?}, got {value:?}"),
        Err(error) => assert!(
            error.to_string().contains(text),
            "{error} does not contain {text:?}"
        ),
    }
}

mod pixel_document_validation_and_composition {
    use super::*;

    #[test]
    fn creates_independent_transparent_rasters_and_valid_style_presets() {
        let mut a = make(4, 4);
        let b = make(4, 4);
        cel_mut(&mut a, 0, 0)[0] = 1;
        assert_eq!(get(&b, 0, 0), 0);
        assert_eq!(b.pivot, Pivot { x: 2.0, y: 2.0 });
        assert_eq!(composite(&b, None).unwrap(), vec![0; 64]);
        assert_eq!(DEFAULT_PALETTE.len(), 17);
        for (_, style) in style_presets() {
            assert!(validate_document(&create_document(&style_input(&style)).unwrap()).valid);
        }
        assert_eq!(style_preset(PixelStyle::OneBit).max_colors, 2);
        assert_eq!(style_preset(PixelStyle::GameBoy).max_colors, 4);
    }

    #[test]
    fn rejects_invalid_canvas_dimension() {
        // TypeScript also tried 2.5, NaN and Infinity, which an i64 cannot hold.
        for width in [0, -1, MAX_SAFE_INTEGER + 1] {
            throws(
                create_document(&CreateDocumentInput {
                    width,
                    height: 4,
                    ..CreateDocumentInput::default()
                }),
                "INVALID_SIZE",
            );
        }
    }

    #[test]
    fn limits_a_canvas_to_4096_by_4096_pixels_in_any_shape() {
        let create = |width, height| {
            create_document(&CreateDocumentInput {
                width,
                height,
                ..CreateDocumentInput::default()
            })
        };
        assert!(create(4096 * 4096, 1).is_ok());
        throws(create(4096 * 4096 + 1, 1), "INVALID_SIZE");
        throws(create(4096, 4097), "INVALID_SIZE");
    }

    #[test]
    fn rejects_an_unsafe_total_pixel_count_before_allocating_the_raster() {
        throws(
            create_document(&CreateDocumentInput {
                width: MAX_SAFE_INTEGER,
                height: 2,
                ..CreateDocumentInput::default()
            }),
            "INVALID_SIZE",
        );
    }

    #[test]
    fn draws_and_moves_pixels_beyond_the_old_canvas_coordinate_and_point_count_limits() {
        let doc = make(5000, 2);
        let line: Vec<[i64; 3]> = (0..5000).map(|x| [x, 0, 1]).collect();
        let painted = run(&doc, vec![base_points(&line)]).unwrap();
        assert_eq!(painted.diff.changed_pixels, 5000);
        let moved = run(
            &painted.document,
            vec![op(json!({ "op": "move", "layerId": "base", "dx": -4999, "dy": 1, "rect": { "x": 4999, "y": 0, "width": 1, "height": 1 } }))],
        )
        .unwrap();
        assert_eq!(get(&moved.document, 0, 1), 1);
        assert_eq!(get(&moved.document, 4999, 0), 0);
        assert!(moved.validation.valid);
    }

    #[test]
    fn enforces_binary_alpha_palette_budget_and_exact_raster_lengths() {
        throws(
            create_document(&CreateDocumentInput {
                palette: Some(strings(&["#00000000", "#FF000080"])),
                ..options(4, 4)
            }),
            "INVALID_PALETTE",
        );
        throws(
            create_document(&CreateDocumentInput {
                max_colors: Some(2),
                ..options(4, 4)
            }),
            "INVALID_PALETTE",
        );
        throws(
            create_document(&CreateDocumentInput {
                width: 4,
                height: 4,
                max_colors: Some(256),
                ..CreateDocumentInput::default()
            }),
            "INVALID_COLOR_LIMIT",
        );
        assert_eq!(
            create_document(&CreateDocumentInput {
                palette: Some(big(255)),
                ..options(4, 4)
            })
            .unwrap()
            .max_colors,
            255
        );
        assert!(
            create_document(&CreateDocumentInput {
                palette: Some(big(256)),
                ..options(4, 4)
            })
            .is_err()
        );
        let mut doc = make(4, 4);
        cel_mut(&mut doc, 0, 0).pop();
        assert_eq!(validate_document(&doc).issues[0].code, "INVALID_PIXELS");
        throws(composite(&doc, None), "INVALID_PIXELS");
    }

    #[test]
    fn rejects_malformed_and_sparse_documents_instead_of_throwing_incidental_errors() {
        // TypeScript also validated null and a raster with a hole; typed documents have neither, so an index outside
        // the palette stands in for the hole.
        let mut doc = make(4, 4);
        cel_mut(&mut doc, 0, 0)[0] = 9;
        assert_eq!(validate_document(&doc).issues[0].code, "INVALID_PIXELS");
        throws(
            create_document(&CreateDocumentInput {
                palette: Some(strings(&["#00000000", "#FFFFFF", "#ffffff"])),
                ..options(4, 4)
            }),
            "INVALID_PALETTE",
        );
        throws(
            create_document(&CreateDocumentInput {
                width: 4,
                height: 4,
                layers: layers(&[("base", "A"), ("base", "B")]),
                ..CreateDocumentInput::default()
            }),
            "INVALID_LAYER_ID",
        );
    }

    #[test]
    fn composites_topmost_visible_opaque_pixels_and_reports_bounding_box() {
        let mut doc = create_document(&CreateDocumentInput {
            layers: layers(&[("body", "Body"), ("sword", "Sword")]),
            ..options(4, 4)
        })
        .unwrap();
        doc = run(
            &doc,
            vec![
                points(&[[1, 1, 1]], "body", None),
                points(&[[1, 1, 2]], "sword", None),
            ],
        )
        .unwrap()
        .document;
        assert_eq!(composite(&doc, None).unwrap()[20..24], [0, 0, 255, 255]);
        let report = validate_document(&doc);
        assert_eq!(
            (
                report.color_count,
                report.opaque_pixels,
                report.bounding_box,
                report.isolated_pixels
            ),
            (1, 1, Some(Rect::new(1, 1, 1, 1)), 1)
        );
        let removed = run_in(
            &doc,
            vec![op(json!({ "op": "remove_layer", "layerId": "sword" }))],
            &scope(json!({ "layerIds": ["body", "sword"], "allowLayerChanges": true })),
        )
        .unwrap()
        .document;
        assert_eq!(composite(&removed, None).unwrap()[20..24], [255, 0, 0, 255]);
    }

    #[test]
    fn counts_diagonal_neighbors_without_wrapping_across_canvas_edges() {
        let mut doc = make(5, 3);
        set_cel(
            &mut doc,
            0,
            vec![0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 3, 0, 0, 0],
            0,
        );
        let report = validate_document(&doc);
        assert!(report.valid);
        assert_eq!(
            (
                report.color_count,
                report.opaque_pixels,
                report.isolated_pixels
            ),
            (3, 3, 1)
        );
        assert_eq!(report.bounding_box, Some(Rect::new(0, 0, 5, 3)));
    }
}

mod deterministic_drawing {
    use super::*;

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
        // TypeScript also passed encoding "wide", which the typed operation rejects when it is read.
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
        // TypeScript also passed mode "under", which the typed operation rejects when it is read.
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
            vec![op(json!({ "op": "fill", "layerId": "base", "x": 1, "y": 1, "color": 2 }))],
            &scope(json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } })),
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
    fn fills_a_blank_layer_inside_a_separate_visible_outline_without_changing_the_reference_layer()
    {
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
            &scope(json!({ "layerIds": ["paint"], "rect": { "x": 1, "y": 0, "width": 3, "height": 1 } })),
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
        let selected = run_in(&doc, vec![operation.clone()], &scope(json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }))).unwrap();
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
        // TypeScript also passed the coordinate 0.5, which an i64 cannot hold.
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
        // TypeScript passed a hole (new Array(1)); an index outside the palette stands in for it.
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
}

mod local_edit_guarantees_and_atomicity {
    use super::*;

    #[test]
    fn previews_the_same_raster_while_retaining_validation_scope_and_atomicity() {
        let mut doc = create_document(&CreateDocumentInput {
            layers: layers(&[("base", "Base"), ("top", "Top")]),
            ..options(4, 4)
        })
        .unwrap();
        let operations = vec![op(
            json!({ "op": "rect", "layerId": "base", "x": 1, "y": 1, "width": 2, "height": 2, "color": 1 }),
        )];
        let selection = scope(
            json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }),
        );
        let mut preview = preview_operations(&doc, &operations, &selection).unwrap();
        assert_eq!(
            preview,
            run_in(&doc, operations.clone(), &selection)
                .unwrap()
                .document
        );
        cel_mut(&mut preview, 1, 0)[0] = 3;
        preview.palette[1] = "#00FF00".to_string();
        preview.pivot.x = 0.0;
        assert_eq!(cel(&doc, 1, 0)[0], 0);
        assert_eq!(doc.palette[1], "#FF0000");
        assert_eq!(doc.pivot.x, 2.0);
        throws(
            preview_operations(&doc, &[base_points(&[[0, 0, 1]])], &selection),
            "SCOPE_VIOLATION",
        );
        throws(
            preview_operations(
                &doc,
                &[base_points(&[[1, 1, 1]]), base_points(&[[9, 9, 1]])],
                &selection,
            ),
            "OUT_OF_BOUNDS",
        );
        assert!(cel(&doc, 0, 0).iter().all(|&value| value == 0));
        cel_mut(&mut doc, 0, 0)[0] = 3;
        throws(
            preview_operations(
                &doc,
                &[op(
                    json!({ "op": "palette", "colors": ["#00000000", "#FF0000"] }),
                )],
                &scope(json!({ "layerIds": ["base", "top"], "allowPaletteChanges": true })),
            ),
            "INVALID_PIXELS",
        );
        // TypeScript deleted the pixel, leaving a hole; a raster one pixel short stands in for it.
        cel_mut(&mut doc, 0, 0).pop();
        throws(
            preview_operations(&doc, &operations, &selection),
            "INVALID_PIXELS",
        );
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
            vec![op(json!({ "op": "palette", "colors": ["#00000000", "#ff0000", "#0000FF", "#FFFFFF"] }))],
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
            vec![op(json!({ "op": "replace", "layerId": "base", "from": 1, "to": 2 }))],
            &scope(json!({ "layerIds": ["base"], "rect": { "x": 1, "y": 2, "width": 2, "height": 1 } })),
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
        assert!(run_in(&doc, vec![op(json!({ "op": "palette", "colors": ["#00000000", "#FF0000", "#00FF00", "#FFFFFF"] }))], &colors).unwrap().validation.valid);
    }
}

mod selection_transforms_and_layer_operations {
    use super::*;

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
    fn requires_full_metadata_scope_a_unique_valid_id_and_room_below_the_layer_limit_to_duplicate()
    {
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
}

mod animation_frames_and_tags {
    use super::*;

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
            frame_view(&document, None)
                .unwrap()
                .layers
                .iter()
                .map(|layer| layer.pixels.to_vec())
                .collect::<Vec<_>>(),
            vec![vec![1, 0], vec![0, 2]]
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
        // TypeScript also passed mode "under", which the typed operation rejects when it is read.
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
        let recolor = || {
            op(json!({ "op": "palette", "colors": ["#00000000", "#00FF00", "#0000FF", "#FFFFFF"] }))
        };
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
}

mod selection_masks_canvas_size_merging_and_palette_remapping {
    use super::*;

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
        doc = run(&doc, vec![points(&[[2, 2, 1]], "art", None), op(json!({ "op": "outline", "layerId": "line", "color": 3, "reference": "composite" }))]).unwrap().document;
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
}

mod tilesets {
    use super::*;

    fn full(doc: &PixelDocument) -> EditScope {
        EditScope {
            layer_ids: layer_ids(doc),
            allow_layer_changes: Some(true),
            ..EditScope::default()
        }
    }
    fn tiled(columns: i64, rows: i64, size: i64) -> PixelDocument {
        create_document(&CreateDocumentInput {
            tile_size: Some((size, size)),
            ..options(columns * size, rows * size)
        })
        .unwrap()
    }
    fn tiles_of(doc: &PixelDocument) -> Vec<TileInfo> {
        doc.tileset.as_ref().expect("a tile grid").tiles.clone()
    }
    fn named_tile(id: i64, name: &str) -> TileInfo {
        TileInfo {
            name: Some(name.to_string()),
            ..TileInfo::bare(id)
        }
    }

    #[test]
    fn sets_validates_and_removes_a_tile_grid_with_terrains_and_per_tile_metadata() {
        let doc = make(8, 4);
        throws(
            run_in(
                &doc,
                vec![op(
                    json!({ "op": "tileset", "tileWidth": 3, "tileHeight": 4 }),
                )],
                &full(&doc),
            ),
            "TILE_GRID",
        );
        throws(
            run_in(
                &doc,
                vec![op(
                    json!({ "op": "tileset", "tileWidth": 4, "tileHeight": 4 }),
                )],
                &scope(json!({ "layerIds": ["base"] })),
            ),
            "LAYER_CHANGE_FORBIDDEN",
        );
        let mut next = run_in(
            &doc,
            vec![op(json!({ "op": "tileset", "tileWidth": 4, "tileHeight": 4, "terrainMode": "edge", "terrains": [{ "name": "Weg", "color": "#aa5500" }] }))],
            &full(&doc),
        )
        .unwrap()
        .document;
        assert_eq!(
            next.tileset,
            Some(Tileset {
                tile_width: 4,
                tile_height: 4,
                terrain_mode: TerrainMode::Edge,
                terrains: vec![TerrainType {
                    name: "Weg".to_string(),
                    color: "#AA5500".to_string()
                }],
                tiles: vec![],
            })
        );
        next = run_in(
            &next,
            vec![op(json!({ "op": "tile_properties", "tiles": [{ "id": 1, "name": "Weg", "type": "ground", "probability": 0.5, "collision": [{ "x": 0, "y": 2, "width": 4, "height": 2 }], "terrain": [1, 0, 1, 0, 0, 0, 0, 0, 1] }] }))],
            &full(&next),
        )
        .unwrap()
        .document;
        let labeled = TileInfo {
            id: 1,
            name: Some("Weg".to_string()),
            kind: Some("ground".to_string()),
            probability: Some(0.5),
            collision: Some(vec![Rect::new(0, 2, 4, 2)]),
            terrain: Some(vec![1, 0, 1, 0, 0, 0, 0, 0, 1]),
        };
        assert_eq!(tiles_of(&next), vec![labeled.clone()]);
        assert!(validate_document(&next).valid);
        let cleared = run_in(
            &next,
            vec![op(json!({ "op": "tile_properties", "tiles": [{ "id": 1, "name": null, "collision": null, "probability": null, "type": null, "terrain": null }] }))],
            &full(&next),
        )
        .unwrap()
        .document;
        assert_eq!(tiles_of(&cleared), vec![]);
        throws(
            run_in(
                &next,
                vec![op(
                    json!({ "op": "tile_properties", "tiles": [{ "id": 2, "name": "x" }] }),
                )],
                &full(&next),
            ),
            "INVALID_TILE",
        );
        throws(
            run_in(
                &next,
                vec![op(
                    json!({ "op": "tile_properties", "tiles": [{ "id": 0, "terrain": [0, 1, 0, 0, 0, 0, 0, 0, 0] }] }),
                )],
                &full(&next),
            ),
            "INVALID_TILESET",
        );
        throws(
            run_in(
                &next,
                vec![op(
                    json!({ "op": "tile_properties", "tiles": [{ "id": 0, "collision": [{ "x": 2, "y": 0, "width": 3, "height": 1 }] }] }),
                )],
                &full(&next),
            ),
            "INVALID_TILESET",
        );
        let mixed = run_in(
            &next,
            vec![op(
                json!({ "op": "tileset", "terrainMode": "corner", "terrains": [] }),
            )],
            &full(&next),
        )
        .unwrap()
        .document;
        assert_eq!(
            tiles_of(&mixed),
            vec![TileInfo {
                terrain: None,
                ..labeled
            }]
        );
        assert_eq!(
            tiles_of(
                &run_in(
                    &next,
                    vec![op(
                        json!({ "op": "tileset", "tileWidth": 2, "tileHeight": 2 })
                    )],
                    &full(&next)
                )
                .unwrap()
                .document
            ),
            vec![]
        );
        assert_eq!(
            run_in(
                &next,
                vec![op(json!({ "op": "remove_tileset" }))],
                &full(&next)
            )
            .unwrap()
            .document
            .tileset,
            None
        );
        throws(
            run_in(
                &doc,
                vec![op(json!({ "op": "remove_tileset" }))],
                &full(&doc),
            ),
            "NO_TILESET",
        );
    }

    #[test]
    fn keeps_tile_metadata_with_its_pixels_when_the_canvas_grows_or_shrinks_by_whole_tiles() {
        let mut doc = tiled(2, 2, 2);
        doc = run_in(&doc, vec![op(json!({ "op": "tile_properties", "tiles": [{ "id": 1, "name": "b" }, { "id": 3, "name": "d" }] }))], &full(&doc)).unwrap().document;
        let grown = run_in(
            &doc,
            vec![op(
                json!({ "op": "resize_canvas", "width": 6, "height": 4, "offsetX": 2 }),
            )],
            &full(&doc),
        )
        .unwrap()
        .document;
        assert_eq!(
            tiles_of(&grown),
            vec![named_tile(2, "b"), named_tile(5, "d")]
        );
        let cropped = run_in(
            &doc,
            vec![op(
                json!({ "op": "resize_canvas", "width": 2, "height": 4, "offsetX": -2 }),
            )],
            &full(&doc),
        )
        .unwrap()
        .document;
        assert_eq!(
            tiles_of(&cropped),
            vec![named_tile(0, "b"), named_tile(1, "d")]
        );
        throws(
            run_in(
                &doc,
                vec![op(
                    json!({ "op": "resize_canvas", "width": 5, "height": 4 }),
                )],
                &full(&doc),
            ),
            "TILE_GRID",
        );
    }

    #[test]
    fn offsets_a_region_with_wrap_around() {
        let doc = run(&make(4, 1), vec![base_points(&[[0, 0, 1], [3, 0, 2]])])
            .unwrap()
            .document;
        assert_eq!(
            *cel(
                &run(
                    &doc,
                    vec![op(
                        json!({ "op": "shift", "layerId": "base", "dx": 1, "dy": 0 })
                    )]
                )
                .unwrap()
                .document,
                0,
                0
            ),
            vec![2, 1, 0, 0]
        );
        assert_eq!(
            *cel(&run(&doc, vec![op(json!({ "op": "shift", "layerId": "base", "dx": -1, "dy": 3, "rect": { "x": 0, "y": 0, "width": 2, "height": 1 } }))]).unwrap().document, 0, 0),
            vec![0, 1, 0, 2]
        );
    }

    #[test]
    fn completes_a_blob_template_from_five_key_tiles_and_labels_it_as_a_mixed_terrain() {
        let mut doc = tiled(8, 6, 2);
        // Key tiles as 2x2 tiles in a single color each: single, horizontal, vertical, cross, fill.
        doc = run(&doc, vec![op(json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["1122331122", "1122331122"] }))]).unwrap().document;
        let blob = || op(json!({ "op": "autotile", "layerId": "base", "template": "blob" }));
        let filled = run_in(&doc, vec![blob()], &full(&doc)).unwrap();
        let result = &filled.document;
        let tileset = result.tileset.as_ref().unwrap();
        assert_eq!(tileset.terrain_mode, TerrainMode::Mixed);
        assert_eq!(
            tileset.terrains,
            vec![TerrainType {
                name: "Terrain 1".to_string(),
                color: "#6DAA2C".to_string()
            }]
        );
        assert_eq!(tileset.tiles.len(), 47);
        assert_eq!(
            tileset.tiles[0],
            TileInfo {
                terrain: Some(vec![0, 0, 0, 0, 0, 0, 0, 0, 1]),
                ..TileInfo::bare(0)
            }
        );
        assert!(
            !validate_document(result)
                .issues
                .iter()
                .any(|issue| issue.code == "TERRAIN_INCOMPLETE")
        );
        assert!(filled.diff.changed_pixels > 100);
        throws(
            run_in(&tiled(7, 6, 2), vec![blob()], &full(&tiled(7, 6, 2))),
            "TEMPLATE_DOES_NOT_FIT",
        );
        throws(
            run_in(&tiled(8, 6, 3), vec![blob()], &full(&tiled(8, 6, 3))),
            "TILE_SIZE",
        );
        throws(
            run_in(
                &make(16, 12),
                vec![op(
                    json!({ "op": "autotile", "layerId": "base", "template": "edge" }),
                )],
                &full(&make(16, 12)),
            ),
            "NO_TILESET",
        );
        let edge = run_in(&tiled(8, 3, 2), vec![op(json!({ "op": "autotile", "layerId": "base", "template": "edge", "y": 1, "terrain": 2 }))], &full(&tiled(8, 3, 2)))
            .unwrap()
            .document;
        let edge_tiles = edge.tileset.as_ref().unwrap();
        assert_eq!(edge_tiles.terrain_mode, TerrainMode::Edge);
        assert_eq!(
            edge_tiles
                .terrains
                .iter()
                .map(|terrain| terrain.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Terrain 1", "Terrain 2"]
        );
        assert_eq!(
            edge_tiles
                .tiles
                .iter()
                .map(|tile| tile.id)
                .collect::<Vec<_>>(),
            (8..24).collect::<Vec<_>>()
        );
        let incomplete = run_in(
            result,
            vec![op(
                json!({ "op": "tile_properties", "tiles": [{ "id": 46, "terrain": null }] }),
            )],
            &full(result),
        )
        .unwrap()
        .document;
        let report = validate_document(&incomplete);
        let issue = report
            .issues
            .iter()
            .find(|issue| issue.code == "TERRAIN_INCOMPLETE")
            .expect("a terrain warning");
        assert!(
            issue.message.contains("1 mixed combinations"),
            "{}",
            issue.message
        );
    }
}

mod batch_errors_an_agent_can_act_on {
    use super::*;

    #[test]
    fn names_the_failing_operation_its_index_and_the_offending_position() {
        let doc = make(8, 8);
        let ok = op(
            json!({ "op": "rect", "layerId": "base", "x": 0, "y": 0, "width": 2, "height": 2, "color": 1 }),
        );
        let clipped: AppError = run(
            &doc,
            vec![
                ok.clone(),
                ok.clone(),
                base_points(&[[9, 3, 1]]),
                ok.clone(),
            ],
        )
        .unwrap_err();
        assert_eq!(
            clipped.to_string(),
            "OUT_OF_BOUNDS: operations[2] (pixels): Operation would clip an opaque pixel at (9, 3); the canvas is 8×8."
        );
        assert_eq!(clipped.operation_index, Some(2));
        assert_eq!(
            run(&doc, vec![ok, op(json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["1111", "111", "1111"] }))]).unwrap_err().to_string(),
            "INVALID_ROWS: operations[1] (rows): Rows must be strings of equal length: row 1 has 3 characters, row 0 has 4."
        );
        throws(
            run(
                &doc,
                vec![op(
                    json!({ "op": "rows", "layerId": "base", "x": 5, "y": 0, "rows": ["1111"] }),
                )],
            ),
            "INVALID_RECT: operations[0] (rows): The rows block (x 5, y 0, 4×1) must have positive integer dimensions inside the 8×8 canvas.",
        );
        throws(
            run(&doc, vec![base_points(&[[1, 1, 7]])]),
            "Color 7 must be an existing palette index (0..3).",
        );
        throws(
            run_in(
                &doc,
                vec![base_points(&[[4, 4, 1]])],
                &scope(
                    json!({ "layerIds": ["base"], "rect": { "x": 0, "y": 0, "width": 2, "height": 2 } }),
                ),
            ),
            "SCOPE_VIOLATION: operations[0] (pixels): Operation changes the pixel at (4, 4)",
        );
        throws(
            run(
                &doc,
                vec![op(
                    json!({ "op": "patch", "layerId": "base", "x": 0, "y": 0, "width": 2, "height": 2, "pixels": [1, 1, 1] }),
                )],
            ),
            "Patch needs 2×2 = 4 pixels, got 3.",
        );
    }
}

mod drawing_on_several_frames_at_once {
    use super::*;

    fn animation() -> PixelDocument {
        create_document(&CreateDocumentInput {
            frames: frames(&[("a", None), ("b", None), ("c", None)]),
            ..options(4, 2)
        })
        .unwrap()
    }
    fn full() -> EditScope {
        scope(json!({ "layerIds": ["base"] }))
    }

    #[test]
    fn repeats_a_drawing_operation_on_listed_frames_and_on_all_frames_in_scope() {
        let listed = run_in(&animation(), vec![op(json!({ "op": "rows", "layerId": "base", "frameIds": ["a", "c"], "x": 0, "y": 0, "rows": ["12"] }))], &full()).unwrap();
        assert_eq!(listed.diff.changed_frames, strings(&["a", "c"]));
        let d = &listed.document;
        assert_eq!(
            [
                &cel(d, 0, 0)[0..2],
                &cel(d, 0, 1)[0..2],
                &cel(d, 0, 2)[0..2]
            ],
            [[1, 2], [0, 0], [1, 2]]
        );
        let all = run_in(&animation(), vec![op(json!({ "op": "rect", "layerId": "base", "frameIds": "all", "x": 0, "y": 0, "width": 4, "height": 1, "color": 3 }))], &full()).unwrap();
        assert_eq!(
            (all.diff.changed_frames, all.diff.changed_pixels),
            (strings(&["a", "b", "c"]), 12)
        );
        let scoped = run_in(
            &animation(),
            vec![op(json!({ "op": "rect", "layerId": "base", "frameIds": "all", "x": 0, "y": 0, "width": 1, "height": 1, "color": 2 }))],
            &scope(json!({ "layerIds": ["base"], "frameIds": ["b", "c"] })),
        )
        .unwrap();
        assert_eq!(scoped.diff.changed_frames, strings(&["b", "c"]));
    }

    #[test]
    fn includes_frames_added_earlier_in_the_batch_and_keeps_a_stamp_source_per_frame() {
        let grown = run_in(
            &animation(),
            vec![
                op(json!({ "op": "pixels", "layerId": "base", "frameId": "a", "points": [[0, 0, 1]] })),
                op(json!({ "op": "duplicate_frame", "frameId": "a", "id": "a2" })),
                op(json!({ "op": "pixels", "layerId": "base", "frameIds": "all", "points": [[3, 1, 2]] })),
                op(json!({ "op": "stamp", "layerId": "base", "frameIds": ["b", "c"], "sourceFrameId": "a", "rect": { "x": 0, "y": 0, "width": 1, "height": 1 }, "dx": 1 })),
            ],
            &scope(json!({ "layerIds": ["base"], "allowFrameChanges": true })),
        )
        .unwrap()
        .document;
        assert_eq!(frame_ids(&grown), strings(&["a", "a2", "b", "c"]));
        assert_eq!(
            grown
                .frames
                .iter()
                .map(|frame| frame.cels["base"][7])
                .collect::<Vec<_>>(),
            vec![2, 2, 2, 2]
        );
        assert_eq!(
            grown
                .frames
                .iter()
                .map(|frame| frame.cels["base"][1])
                .collect::<Vec<_>>(),
            vec![0, 0, 1, 1]
        );
    }

    #[test]
    fn rejects_ambiguous_repeated_unknown_and_out_of_scope_frame_targets() {
        let doc = animation();
        let draw = |extra: Value| {
            op(merge(
                json!({ "op": "pixels", "layerId": "base", "points": [[0, 0, 1]] }),
                extra,
            ))
        };
        throws(
            run_in(
                &doc,
                vec![draw(json!({ "frameId": "a", "frameIds": ["b"] }))],
                &full(),
            ),
            "INVALID_OPERATION: operations[0] (pixels): Give frameId or frameIds, not both.",
        );
        throws(
            run_in(&doc, vec![draw(json!({ "frameIds": ["a", "a"] }))], &full()),
            "INVALID_FRAMES",
        );
        throws(
            run_in(
                &doc,
                vec![draw(json!({ "frameIds": ["a", "zz"] }))],
                &full(),
            ),
            "UNKNOWN_FRAME",
        );
        throws(
            run_in(
                &doc,
                vec![draw(json!({ "frameIds": ["a", "b"] }))],
                &scope(json!({ "layerIds": ["base"], "frameIds": ["a"] })),
            ),
            "SCOPE_VIOLATION",
        );
        // Frame structure operations keep their own frameIds list.
        let retimed = run_in(
            &doc,
            vec![op(
                json!({ "op": "frame_duration", "frameIds": ["a", "b"], "durationMs": 200 }),
            )],
            &scope(json!({ "layerIds": ["base"], "allowFrameChanges": true })),
        )
        .unwrap()
        .document;
        assert_eq!(
            retimed
                .frames
                .iter()
                .map(|frame| frame.duration_ms)
                .collect::<Vec<_>>(),
            vec![200, 200, 100]
        );
    }
}

mod stamping_from_another_asset {
    use super::*;

    fn source() -> PixelDocument {
        let doc = create_document(&CreateDocumentInput {
            palette: Some(strings(&["#00000000", "#0000ff", "#00FF00", "#FF0000"])),
            layers: layers(&[("body", "Body"), ("hat", "Hat")]),
            frames: frames(&[("one", None), ("two", None)]),
            ..options(3, 2)
        })
        .unwrap();
        apply_operations(
            &doc,
            &[
                op(json!({ "op": "rows", "layerId": "body", "frameId": "one", "x": 0, "y": 0, "rows": ["12.", ".3."] })),
                op(json!({ "op": "rows", "layerId": "hat", "frameId": "one", "x": 0, "y": 0, "rows": ["..3", "..."] })),
                op(json!({ "op": "rows", "layerId": "body", "frameId": "two", "x": 0, "y": 0, "rows": ["333", "..."] })),
            ],
            &scope(json!({ "layerIds": ["body", "hat"] })),
            None,
        )
        .unwrap()
        .document
    }
    fn resolve(id: &str) -> AppResult<PixelDocument> {
        if id != "other" {
            return Err(AppError::new("NOT_FOUND", "unknown asset"));
        }
        Ok(source())
    }
    fn stamp(doc: &PixelDocument, extra: Value) -> AppResult<AppliedOperations> {
        let operation = op(merge(
            json!({ "op": "stamp", "layerId": "base", "sourceAssetId": "other" }),
            extra,
        ));
        apply_operations(
            doc,
            &[operation],
            &scope(json!({ "layerIds": ["base"] })),
            Some(&resolve),
        )
    }

    #[test]
    fn copies_the_visible_composite_by_color_value_with_offset_region_layer_and_frame_choice() {
        // palette here: 1 red, 2 blue, 3 white — the source indices differ, so colors must be matched by hex.
        let target = create_document(&CreateDocumentInput {
            palette: Some(strings(&[
                "#00000000",
                "#FF0000",
                "#0000FF",
                "#FFFFFF",
                "#00FF00",
            ])),
            ..options(6, 4)
        })
        .unwrap();
        let whole = stamp(&target, json!({ "dx": 2, "dy": 1 }))
            .unwrap()
            .document;
        assert_eq!(
            [&cel(&whole, 0, 0)[6..12], &cel(&whole, 0, 0)[12..18]],
            [[0, 0, 2, 4, 1, 0], [0, 0, 0, 1, 0, 0]]
        );
        let layer = stamp(&target, json!({ "sourceLayerId": "hat" }))
            .unwrap()
            .document;
        assert_eq!(cel(&layer, 0, 0)[0..3], [0, 0, 1]);
        let region = stamp(&target, json!({ "sourceFrameId": "two", "rect": { "x": 1, "y": 0, "width": 2, "height": 1 }, "dx": -1, "dy": 3 })).unwrap().document;
        assert_eq!(cel(&region, 0, 0)[18..24], [1, 1, 0, 0, 0, 0]);
        let replaced = apply_operations(
            &whole,
            &[op(json!({ "op": "stamp", "layerId": "base", "sourceAssetId": "other", "sourceLayerId": "hat", "dx": 2, "dy": 1, "mode": "replace" }))],
            &scope(json!({ "layerIds": ["base"] })),
            Some(&resolve),
        )
        .unwrap()
        .document;
        assert_eq!(cel(&replaced, 0, 0)[6..12], [0, 0, 0, 0, 1, 0]);
    }

    #[test]
    fn reports_missing_colors_approximates_on_request_and_explains_bad_sources() {
        let narrow = create_document(&CreateDocumentInput {
            palette: Some(strings(&["#00000000", "#FF0000", "#000080"])),
            ..options(6, 4)
        })
        .unwrap();
        throws(
            stamp(&narrow, json!({})),
            "PALETTE_MISMATCH: operations[0] (stamp): The source uses #0000FF, #00FF00, which this palette lacks.",
        );
        assert_eq!(
            cel(
                &stamp(&narrow, json!({ "colorMatch": "nearest" }))
                    .unwrap()
                    .document,
                0,
                0
            )[0..3],
            [2, 2, 1]
        );
        throws(
            stamp(
                &narrow,
                json!({ "sourceLayerId": "cape", "colorMatch": "nearest" }),
            ),
            "UNKNOWN_LAYER: operations[0] (stamp): The source asset has no layer cape; its layers are body, hat.",
        );
        throws(
            stamp(
                &narrow,
                json!({ "sourceFrameId": "nine", "colorMatch": "nearest" }),
            ),
            "its frames are one, two",
        );
        throws(
            stamp(
                &narrow,
                json!({ "rect": { "x": 2, "y": 0, "width": 2, "height": 1 }, "colorMatch": "nearest" }),
            ),
            "INVALID_RECT: operations[0] (stamp): The source rect must lie inside the 3×2 source canvas.",
        );
        throws(
            stamp(
                &narrow,
                json!({ "sourceLayerId": "hat", "dx": -7, "clip": true }),
            ),
            "OUT_OF_BOUNDS: operations[0] (stamp): With clip, points may lie at most one canvas size beyond the 6×4 canvas.",
        );
        let small = create_document(&CreateDocumentInput {
            palette: Some(strings(&["#00000000", "#0000FF", "#00FF00", "#FF0000"])),
            ..options(2, 2)
        })
        .unwrap();
        throws(stamp(&small, json!({})), "OUT_OF_BOUNDS");
        throws(
            stamp(&narrow, json!({ "sourceAssetId": "gone" })),
            "NOT_FOUND: operations[0] (stamp): unknown asset",
        );
        throws(
            preview_operations(
                &narrow,
                &[op(
                    json!({ "op": "stamp", "layerId": "base", "sourceAssetId": "other" }),
                )],
                &scope(json!({ "layerIds": ["base"] })),
            ),
            "INVALID_OPERATION",
        );
    }
}

mod palette_roles_and_ramps {
    use super::*;

    fn named() -> PixelDocument {
        create_document(&CreateDocumentInput {
            max_colors: Some(8),
            palette_names: Some(strings(&["", "blood", "water"])),
            ramps: Some(vec![ColorRamp {
                name: "cold".to_string(),
                indices: vec![2, 3],
            }]),
            ..options(2, 2)
        })
        .unwrap()
    }
    fn ramp(name: &str, indices: &[i64]) -> ColorRamp {
        ColorRamp {
            name: name.to_string(),
            indices: indices.to_vec(),
        }
    }
    fn meta() -> EditScope {
        scope(json!({ "layerIds": ["base"], "allowLayerChanges": true }))
    }
    fn colors() -> EditScope {
        scope(json!({ "layerIds": ["base"], "allowPaletteChanges": true }))
    }

    #[test]
    fn gives_every_preset_its_own_palette_with_named_colors_and_valid_ramps() {
        assert_ne!(
            style_preset(PixelStyle::SixteenBit).palette,
            style_preset(PixelStyle::EightBit).palette
        );
        assert_eq!(style_preset(PixelStyle::SixteenBit).palette.len(), 33);
        for (_, style) in style_presets() {
            let doc = create_document(&style_input(&style)).unwrap();
            let names = doc.palette_names.as_ref().expect("role names");
            assert_eq!(names.len(), style.palette.len());
            assert!(names[1..].iter().all(|name| !name.is_empty()));
            assert!(validate_document(&doc).valid);
        }
    }

    #[test]
    fn pads_short_name_lists_and_rejects_names_or_ramps_that_do_not_fit_the_palette() {
        assert_eq!(
            named().palette_names,
            Some(strings(&["", "blood", "water", ""]))
        );
        assert_eq!(make(1, 1).palette_names, None);
        throws(
            create_document(&CreateDocumentInput {
                palette_names: Some(strings(&["", "a", "b", "c", "d"])),
                ..options(1, 1)
            }),
            "INVALID_PALETTE_NAMES",
        );
        throws(
            create_document(&CreateDocumentInput {
                ramps: Some(vec![ramp("bad", &[1, 9])]),
                ..options(1, 1)
            }),
            "INVALID_PALETTE_NAMES",
        );
        throws(
            create_document(&CreateDocumentInput {
                ramps: Some(vec![ramp("x", &[1, 2]), ramp("x", &[2, 3])]),
                ..options(1, 1)
            }),
            "unique name",
        );
    }

    #[test]
    fn names_colors_and_replaces_ramps_without_touching_pixels_also_on_a_locked_palette() {
        let locked = PixelDocument {
            palette_locked: true,
            ..named()
        };
        let result = run_in(
            &locked,
            vec![op(json!({ "op": "palette_names", "names": [{ "index": 3, "name": "foam" }, { "index": 1, "name": null }], "ramps": [{ "name": "sea", "indices": [2, 3] }] }))],
            &meta(),
        )
        .unwrap();
        assert_eq!(
            result.document.palette_names,
            Some(strings(&["", "", "water", "foam"]))
        );
        assert_eq!(result.document.ramps, Some(vec![ramp("sea", &[2, 3])]));
        assert_eq!(result.diff.changed_pixels, 0);
        assert_eq!(named().ramps, Some(vec![ramp("cold", &[2, 3])]));
        throws(
            run_in(
                &named(),
                vec![op(
                    json!({ "op": "palette_names", "names": [{ "index": 4, "name": "none" }] }),
                )],
                &meta(),
            ),
            "INVALID_PALETTE_NAMES",
        );
        throws(
            run_in(
                &named(),
                vec![op(
                    json!({ "op": "palette_names", "ramps": [{ "name": "short", "indices": [2] }] }),
                )],
                &meta(),
            ),
            "INVALID_PALETTE_NAMES",
        );
        throws(
            run_in(
                &named(),
                vec![op(json!({ "op": "palette_names" }))],
                &meta(),
            ),
            "needs names or ramps",
        );
        throws(
            run_in(
                &named(),
                vec![op(
                    json!({ "op": "palette_names", "names": [{ "index": 1, "name": "x" }] }),
                )],
                &scope(json!({ "layerIds": ["base"] })),
            ),
            "LAYER_CHANGE_FORBIDDEN",
        );
        let cleared = run_in(
            &named(),
            vec![op(json!({ "op": "palette_names", "names": [{ "index": 1, "name": null }, { "index": 2, "name": null }], "ramps": [] }))],
            &meta(),
        )
        .unwrap()
        .document;
        assert_eq!(cleared.palette_names, None);
        assert_eq!(cleared.ramps, None);
    }

    #[test]
    fn keeps_roles_with_their_palette_slot_fits_them_to_a_shorter_palette_and_drops_them_on_a_remap()
     {
        let recolor = |value: Value| {
            run_in(
                &named(),
                vec![op(merge(json!({ "op": "palette" }), value))],
                &colors(),
            )
        };
        let recolored =
            recolor(json!({ "colors": ["#00000000", "#AA0000", "#000088", "#EEEEEE", "#123456"] }))
                .unwrap()
                .document;
        assert_eq!(
            recolored.palette_names,
            Some(strings(&["", "blood", "water", "", ""]))
        );
        assert_eq!(recolored.ramps, Some(vec![ramp("cold", &[2, 3])]));
        let shorter = recolor(json!({ "colors": ["#00000000", "#AA0000", "#000088"] }))
            .unwrap()
            .document;
        assert_eq!(
            shorter.palette_names,
            Some(strings(&["", "blood", "water"]))
        );
        assert_eq!(shorter.ramps, None);
        let remapped =
            recolor(json!({ "colors": ["#00000000", "#101010", "#F0F0F0"], "remap": "nearest" }))
                .unwrap()
                .document;
        assert_eq!(remapped.palette_names, None);
        let renamed = recolor(json!({
            "colors": ["#00000000", "#101010", "#F0F0F0"], "remap": "nearest", "names": [null, "ink", "paper"], "ramps": [{ "name": "mono", "indices": [1, 2] }],
        }))
        .unwrap()
        .document;
        assert_eq!(renamed.palette_names, Some(strings(&["", "ink", "paper"])));
        assert_eq!(renamed.ramps, Some(vec![ramp("mono", &[1, 2])]));
        throws(
            recolor(
                json!({ "colors": ["#00000000", "#101010"], "ramps": [{ "name": "gone", "indices": [1, 3] }] }),
            ),
            "INVALID_PALETTE_NAMES",
        );
    }
}

mod agent_drawing_aids {
    use super::*;

    /// One string per row of the first layer, "." for transparency.
    fn rows_of(doc: &PixelDocument) -> Vec<String> {
        (0..doc.height)
            .map(|y| {
                (0..doc.width)
                    .map(|x| match get(doc, x, y) {
                        0 => '.',
                        value => char::from(b'0' + value),
                    })
                    .collect()
            })
            .collect()
    }
    fn ops(values: Vec<Value>) -> Vec<Operation> {
        values.into_iter().map(op).collect()
    }
    fn ramped(width: i64, height: i64) -> PixelDocument {
        create_document(&CreateDocumentInput {
            width,
            height,
            palette: Some(strings(&[
                "#00000000",
                "#301010",
                "#803030",
                "#F08080",
                "#FFFFFF",
            ])),
            ramps: Some(vec![ColorRamp {
                name: "red".into(),
                indices: vec![1, 2, 3],
            }]),
            ..CreateDocumentInput::default()
        })
        .unwrap()
    }

    #[test]
    fn clips_shapes_at_the_canvas_edge_only_on_request_and_reports_the_dropped_pixels() {
        let doc = make(4, 4);
        throws(
            run(
                &doc,
                ops(vec![
                    json!({ "op": "rect", "layerId": "base", "x": 2, "y": 2, "width": 4, "height": 4, "color": 1 }),
                ]),
            ),
            "INVALID_RECT: operations[0] (rect): Rectangle (x 2, y 2, 4×4) must have positive integer dimensions inside the 4×4 canvas.",
        );
        let clipped = run(
            &doc,
            ops(vec![
                json!({ "op": "rect", "layerId": "base", "x": 2, "y": 2, "width": 4, "height": 4, "color": 1, "clip": true }),
                json!({ "op": "line", "layerId": "base", "x1": -2, "y1": 0, "x2": 5, "y2": 0, "color": 2, "clip": true }),
            ]),
        )
        .unwrap();
        assert_eq!(rows_of(&clipped.document), ["2222", "....", "..11", "..11"]);
        assert_eq!(
            clipped.warnings,
            [
                "operations[0] (rect): 12 opaque pixels beyond the 4×4 canvas were clipped.",
                "operations[1] (line): 4 opaque pixels beyond the 4×4 canvas were clipped.",
            ]
        );
        assert!(
            run(&doc, vec![base_points(&[[1, 1, 1]])])
                .unwrap()
                .warnings
                .is_empty()
        );
        throws(
            run(
                &doc,
                ops(vec![
                    json!({ "op": "rect", "layerId": "base", "x": 6, "y": 0, "width": 4, "height": 1, "color": 1, "clip": true }),
                ]),
            ),
            "INVALID_RECT: operations[0] (rect): Rectangle (x 6, y 0, 4×1) must have positive integer dimensions and reach at most one canvas size beyond the 4×4 canvas with clip.",
        );
        throws(
            run(
                &doc,
                ops(vec![
                    json!({ "op": "line", "layerId": "base", "x1": -2, "y1": 0, "x2": 3, "y2": 0, "color": 2 }),
                ]),
            ),
            "OUT_OF_BOUNDS: operations[0] (line): Line endpoints must be inside the canvas.",
        );
        throws(
            run(
                &doc,
                ops(vec![
                    json!({ "op": "pixels", "layerId": "base", "points": [[-5, 0, 1]], "clip": true }),
                ]),
            ),
            "OUT_OF_BOUNDS: operations[0] (pixels): With clip, points may lie at most one canvas size beyond the 4×4 canvas.",
        );
    }

    #[test]
    fn bounds_computed_destinations_even_with_clipping_and_keeps_a_rejected_move_atomic() {
        let doc = run(&make(4, 4), vec![base_points(&[[3, 1, 1]])])
            .unwrap()
            .document;
        for name in ["move", "copy", "stamp"] {
            let shift = |dx: i64| {
                op(json!({ "op": name, "layerId": "base", "dx": dx, "dy": 0, "clip": true }))
            };
            throws(
                run(&doc, vec![shift(5)]),
                &format!(
                    "OUT_OF_BOUNDS: operations[0] ({name}): With clip, points may lie at most one canvas size beyond the 4×4 canvas."
                ),
            );
            assert_eq!(get(&doc, 3, 1), 1);
            assert_eq!(run(&doc, vec![shift(4)]).unwrap().warnings.len(), 1);
        }
        let empty = op(json!({ "op": "stamp", "layerId": "base", "dx": -5, "clip": true }));
        throws(run(&make(4, 4), vec![empty]), "OUT_OF_BOUNDS");
        let tall = run(&make(2, 5), vec![base_points(&[[0, 0, 1]])])
            .unwrap()
            .document;
        throws(
            run(
                &tall,
                vec![op(
                    json!({ "op": "rotate", "layerId": "base", "turns": 1, "clip": true }),
                )],
            ),
            "OUT_OF_BOUNDS",
        );
    }

    #[test]
    fn counts_each_clipped_position_once_per_frame_even_where_edges_and_fills_overlap() {
        let doc = create_document(&CreateDocumentInput {
            frames: frames(&[("a", None), ("b", None)]),
            ..options(4, 4)
        })
        .unwrap();
        for filled in [true, false] {
            let polygon = op(
                json!({ "op": "polygon", "layerId": "base", "frameIds": "all", "points": [[-1, 0], [1, 0], [1, 2], [-1, 2]], "color": 1, "filled": filled, "clip": true }),
            );
            assert_eq!(
                run(&doc, vec![polygon]).unwrap().warnings,
                ["operations[0] (polygon): 6 opaque pixels beyond the 4×4 canvas were clipped."]
            );
        }
        let repeated = op(
            json!({ "op": "pixels", "layerId": "base", "clip": true, "points": [[-1, 0, 1], [-1, 0, 2], [4, 0, 0]] }),
        );
        assert_eq!(
            run(&make(4, 4), vec![repeated]).unwrap().warnings,
            ["operations[0] (pixels): 1 opaque pixels beyond the 4×4 canvas were clipped."]
        );
        let full = op(
            json!({ "op": "polygon", "layerId": "base", "clip": true, "color": 1, "points": [[-3, -3], [5, -3], [5, 5], [-3, 5]] }),
        );
        assert_eq!(
            run(&make(3, 3), vec![full]).unwrap().warnings,
            ["operations[0] (polygon): 72 opaque pixels beyond the 3×3 canvas were clipped."]
        );
    }

    #[test]
    fn dithers_fills_and_shapes_with_the_patterns_of_the_editor() {
        let checker = run(
            &make(4, 4),
            ops(vec![json!({ "op": "fill", "layerId": "base", "x": 0, "y": 0, "color": 1, "pattern": "checker", "secondary": 2 })]),
        )
        .unwrap()
        .document;
        assert_eq!(rows_of(&checker), ["1212", "2121", "1212", "2121"]);
        let lines = run(
            &checker,
            ops(vec![json!({ "op": "rect", "layerId": "base", "x": 0, "y": 0, "width": 4, "height": 2, "color": 3, "pattern": "lines-v" })]),
        )
        .unwrap()
        .document;
        assert_eq!(rows_of(&lines), ["3232", "3131", "1212", "2121"]);
        // A plain fill with the color under the start point changes nothing; a pattern still fills its gaps.
        let gaps = run(
            &make(4, 4),
            ops(vec![json!({ "op": "fill", "layerId": "base", "x": 0, "y": 0, "color": 0, "pattern": "checker", "secondary": 1 })]),
        )
        .unwrap()
        .document;
        assert_eq!(rows_of(&gaps), [".1.1", "1.1.", ".1.1", "1.1."]);
        let ring = run(
            &make(4, 4),
            ops(vec![json!({ "op": "ellipse", "layerId": "base", "x": 0, "y": 0, "width": 4, "height": 4, "color": 3, "pattern": "bayer-25", "secondary": 1 })]),
        )
        .unwrap()
        .document;
        assert_eq!(rows_of(&ring), [".13.", "1111", "3131", ".11."]);
    }

    #[test]
    fn draws_pixel_perfect_bezier_curves_whose_control_points_may_lie_off_the_canvas() {
        let doc = make(8, 8);
        let arc = run(
            &doc,
            ops(vec![json!({ "op": "curve", "layerId": "base", "points": [[0, 7], [0, 0], [7, 0]], "color": 1 })]),
        )
        .unwrap()
        .document;
        assert_eq!(
            rows_of(&arc),
            [
                "....1111", "...1....", "..1.....", ".1......", ".1......", "1.......", "1.......",
                "1......."
            ]
        );
        let cubic = op(
            json!({ "op": "curve", "layerId": "base", "points": [[0, 7], [0, 0], [7, 7], [7, 0]], "color": 1 }),
        );
        assert_eq!(
            rows_of(&run(&doc, vec![cubic]).unwrap().document),
            [
                ".......1", ".......1", "......1.", "....11..", "..11....", ".1......", "1.......",
                "1......."
            ]
        );
        let wide = json!({ "op": "curve", "layerId": "base", "points": [[0, 7], [-4, -4], [7, 0]], "color": 1 });
        throws(run(&doc, ops(vec![wide.clone()])), "OUT_OF_BOUNDS");
        let clipped = run(&doc, ops(vec![merge(wide, json!({ "clip": true }))])).unwrap();
        assert_eq!(
            rows_of(&clipped.document),
            [
                "1.....11", "........", "........", "........", "........", "........", "1.......",
                "1......."
            ]
        );
        assert_eq!(
            clipped.warnings,
            ["operations[0] (curve): 10 opaque pixels beyond the 8×8 canvas were clipped."]
        );
        throws(
            run(
                &doc,
                ops(vec![
                    json!({ "op": "curve", "layerId": "base", "points": [[0, 7], [-9, 0], [7, 0]], "color": 1 }),
                ]),
            ),
            "OUT_OF_BOUNDS: operations[0] (curve): Curve points may lie at most one canvas size beyond the 8×8 canvas.",
        );
        throws(
            run(
                &doc,
                ops(vec![
                    json!({ "op": "curve", "layerId": "base", "points": [[0, 0], [7, 7]], "color": 1 }),
                ]),
            ),
            "INVALID_POINTS: operations[0] (curve): Curves need 3 points (quadratic) or 4 points (cubic).",
        );
    }

    #[test]
    fn fills_a_box_with_an_even_or_dithered_gradient_optionally_only_over_opaque_pixels() {
        let doc = make(4, 8);
        let box_ = json!({ "op": "gradient", "layerId": "base", "x": 0, "y": 0, "width": 4, "height": 8, "colors": [1, 2, 3] });
        let drawn = |extra: Value, on: &PixelDocument| {
            rows_of(
                &run(on, ops(vec![merge(box_.clone(), extra)]))
                    .unwrap()
                    .document,
            )
        };
        assert_eq!(
            drawn(json!({ "dither": false }), &doc),
            [
                "1111", "1111", "1111", "2222", "2222", "2222", "3333", "3333"
            ]
        );
        let bands = |width| {
            drawn(
                json!({ "dither": false, "height": 1, "width": width, "direction": "right" }),
                &make(width, 1),
            )
        };
        assert_eq!(bands(12), ["111122223333"]);
        assert_eq!(bands(2), ["13"]);
        assert_eq!(
            drawn(json!({}), &doc),
            [
                "1111", "1211", "2122", "1222", "3232", "2323", "3333", "3333"
            ]
        );
        assert_eq!(
            drawn(
                json!({ "colors": [1, 3], "direction": "left", "dither": false }),
                &doc
            ),
            vec!["3311"; 8]
        );
        let shape = run(
            &doc,
            ops(vec![json!({ "op": "rect", "layerId": "base", "x": 1, "y": 0, "width": 2, "height": 8, "color": 1 })]),
        )
        .unwrap()
        .document;
        assert_eq!(
            drawn(
                json!({ "colors": [2, 3], "dither": false, "preserveTransparency": true }),
                &shape
            ),
            [
                ".22.", ".22.", ".22.", ".22.", ".33.", ".33.", ".33.", ".33."
            ]
        );
        throws(
            run(
                &doc,
                ops(vec![merge(box_.clone(), json!({ "colors": [1] }))]),
            ),
            "INVALID_COLORS: operations[0] (gradient): A gradient needs 2..16 colors.",
        );
    }

    #[test]
    fn outlines_a_shape_with_darker_shades_of_the_ramp_colors_it_touches() {
        let doc = run(
            &ramped(4, 4),
            vec![
                op(json!({ "op": "rect", "layerId": "base", "x": 1, "y": 1, "width": 2, "height": 1, "color": 3 })),
                base_points(&[[2, 2, 4]]),
            ],
        )
        .unwrap()
        .document;
        let outline = |extra: Value| {
            run(
                &doc,
                ops(vec![merge(
                    json!({ "op": "outline", "layerId": "base" }),
                    extra,
                )]),
            )
        };
        // Sides before corners and the top side first: (1, 2) takes the darker shade of the 3 above it, not the 4 beside it.
        assert_eq!(
            rows_of(
                &outline(json!({ "darken": 1, "color": 1, "corners": false }))
                    .unwrap()
                    .document
            ),
            [".22.", "2332", ".241", "..1."]
        );
        assert_eq!(
            rows_of(
                &outline(json!({ "darken": 9, "color": 2, "corners": false }))
                    .unwrap()
                    .document
            ),
            [".11.", "1331", ".142", "..2."]
        );
        throws(
            outline(json!({ "darken": 1 })),
            "NO_RAMP: operations[0] (outline): Palette index 4 is in no ramp; add it to a ramp with palette_names or pass color as a fallback.",
        );
        throws(
            outline(json!({})),
            "INVALID_OPERATION: operations[0] (outline): Outline needs color, or darken to shade each outline pixel from the ramp of its neighbor.",
        );
    }

    #[test]
    fn names_where_isolated_and_stray_pixels_are_and_leaves_dither_patterns_alone() {
        let mut doc = make(6, 6);
        #[rustfmt::skip]
        set_cel(&mut doc, 0, vec![
            1, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0,
            0, 0, 0, 2, 2, 0,
            0, 0, 0, 2, 3, 0,
            0, 0, 0, 0, 0, 0,
        ], 0);
        let report = validate_document(&doc);
        assert_eq!((report.isolated_pixels, report.stray_pixels), (1, 1));
        assert_eq!(
            report
                .issues
                .iter()
                .map(|issue| issue.message.as_str())
                .collect::<Vec<_>>(),
            [
                "1 visible pixels have no opaque neighbor, at (0, 0).",
                "1 pixels have no pixel of their own color within two pixels (fine for intended details such as an eye or a highlight), at (4, 4).",
            ]
        );
        let mut sprinkled = make(12, 1);
        set_cel(
            &mut sprinkled,
            0,
            (0..12).map(|x| u8::from(x % 2 == 0)).collect(),
            0,
        );
        assert_eq!(
            validate_document(&sprinkled).issues[0].message,
            "6 visible pixels have no opaque neighbor, at (0, 0), (2, 0), (4, 0), (6, 0), (8, 0), (10, 0)."
        );
        let mut many = make(24, 1);
        set_cel(
            &mut many,
            0,
            (0..24).map(|x| u8::from(x % 2 == 0)).collect(),
            0,
        );
        assert!(
            validate_document(&many).issues[0]
                .message
                .ends_with(", (18, 0) and 2 more.")
        );
        let dithered = run(
            &make(8, 8),
            ops(vec![json!({ "op": "fill", "layerId": "base", "x": 0, "y": 0, "color": 1, "pattern": "bayer-25", "secondary": 2 })]),
        )
        .unwrap()
        .document;
        let report = validate_document(&dithered);
        assert_eq!((report.isolated_pixels, report.stray_pixels), (0, 0));
        for direction in ["down", "right"] {
            let gradient = op(
                json!({ "op": "gradient", "layerId": "base", "x": 0, "y": 0, "width": 300, "height": 300, "colors": [1, 2], "direction": direction }),
            );
            assert_eq!(
                run(&make(300, 300), vec![gradient])
                    .unwrap()
                    .validation
                    .stray_pixels,
                0
            );
        }
        for pattern in ["bayer-12", "diagonal"] {
            let strip = op(
                json!({ "op": "fill", "layerId": "base", "x": 0, "y": 0, "color": 1, "pattern": pattern, "secondary": 2 }),
            );
            assert_eq!(
                run(&make(8, 2), vec![strip])
                    .unwrap()
                    .validation
                    .stray_pixels,
                0
            );
        }
        let mut unrelated = make(4, 1);
        set_cel(&mut unrelated, 0, vec![1, 2, 2, 1], 0);
        assert_eq!(validate_document(&unrelated).stray_pixels, 2);
    }
}
