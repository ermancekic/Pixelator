//! Creating, validating and compositing documents.
mod common;

use common::*;
use pixelator_engine::document::{composite, create_document};
use pixelator_engine::presets::{DEFAULT_PALETTE, style_input, style_preset, style_presets};
use pixelator_engine::types::{CreateDocumentInput, Pivot, PixelStyle, Rect};
use pixelator_engine::validate::validate_document;
use serde_json::json;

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
