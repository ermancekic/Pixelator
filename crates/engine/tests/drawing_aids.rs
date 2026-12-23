//! Clipping, patterns, curves, gradients, selective outlines and notes about single pixels.
mod common;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::operations::Operation;
use pixelator_engine::types::{ColorRamp, CreateDocumentInput, PixelDocument};
use pixelator_engine::validate::validate_document;
use serde_json::{Value, json};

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
        let shift =
            |dx: i64| op(json!({ "op": name, "layerId": "base", "dx": dx, "dy": 0, "clip": true }));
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
