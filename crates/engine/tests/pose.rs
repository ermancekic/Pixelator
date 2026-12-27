//! Turning drawings by any angle, and posing the parts of a figure.
use pixelator_engine::AppError;
use pixelator_engine::document::{create_document, opaque_area};
use pixelator_engine::edit::apply_operations;
use pixelator_engine::rotation::{Rotation, Source};
use pixelator_engine::types::{CreateDocumentInput, EditScope, PixelDocument, Rect};
use serde_json::{Value, json};

const LAYERS: [&str; 4] = ["body", "arm", "hand", "shadow"];

/// A 24×24 canvas with a frame to draw in and two to pose.
fn blank() -> PixelDocument {
    let named = |ids: &[&str]| -> Value {
        ids.iter()
            .map(|id| json!({ "id": id, "name": id }))
            .collect()
    };
    create_document(&CreateDocumentInput {
        width: 24,
        height: 24,
        layers: serde_json::from_value(named(&LAYERS)).unwrap(),
        frames: serde_json::from_value(named(&["rest", "one", "two"])).unwrap(),
        ..CreateDocumentInput::default()
    })
    .unwrap()
}

fn apply_in(
    doc: &PixelDocument,
    scope: Value,
    operations: Value,
) -> Result<PixelDocument, AppError> {
    let scope: EditScope = serde_json::from_value(scope).unwrap();
    let operations: Vec<_> = serde_json::from_value(operations).unwrap();
    apply_operations(doc, &operations, &scope, None).map(|applied| applied.document)
}

fn apply(doc: &PixelDocument, operations: Value) -> PixelDocument {
    apply_in(doc, json!({ "layerIds": LAYERS }), operations).unwrap()
}

fn raster<'a>(doc: &'a PixelDocument, frame: &str, layer: &str) -> &'a [u8] {
    doc.frame(frame).unwrap().raster(layer)
}

/// The opaque pixels of a layer as (x, y, color).
fn pixels(doc: &PixelDocument, frame: &str, layer: &str) -> Vec<(usize, usize, u8)> {
    let cells = raster(doc, frame, layer).iter().enumerate();
    cells
        .filter(|(_, color)| **color != 0)
        .map(|(at, color)| (at % 24, at / 24, *color))
        .collect()
}

fn rect(layer: &str, (x, y, width, height): (i64, i64, i64, i64), color: i64) -> Value {
    json!({ "op": "rect", "layerId": layer, "frameId": "rest", "x": x, "y": y, "width": width, "height": height, "color": color })
}

/// A body, an arm hanging from its shoulder at (12, 8), and a hand at the wrist (12, 14).
fn figure() -> PixelDocument {
    apply(
        &blank(),
        json!([
            rect("body", (10, 6, 4, 12), 1),
            rect("arm", (11, 8, 2, 6), 2),
            rect("hand", (11, 14, 2, 2), 3),
            { "op": "pixels", "layerId": "shadow", "frameIds": "all", "points": [[0, 23, 4]] },
        ]),
    )
}

fn pose(poses: Value) -> Value {
    json!([{ "op": "pose", "sourceFrameId": "rest", "poses": poses, "parts": [
        { "layerId": "body", "joint": [12, 18] },
        { "layerId": "arm", "joint": [12, 8], "parent": "body" },
        { "layerId": "hand", "joint": [12, 14], "parent": "arm" },
    ] }])
}

#[test]
fn turns_by_quarters_like_rotate_and_by_nothing_not_at_all() {
    let doc = apply(
        &blank(),
        json!([
            rect("body", (6, 7, 9, 4), 1),
            rect("body", (6, 7, 3, 2), 2),
            rect("body", (14, 10, 1, 1), 3)
        ]),
    );
    let area = json!({ "x": 5, "y": 5, "width": 12, "height": 12 });
    for (turns, degrees) in [(1, 90), (2, 180), (3, 270), (3, -90)] {
        let quarter = json!([{ "op": "rotate", "layerId": "body", "frameId": "rest", "turns": turns, "rect": area }]);
        let free = json!([{ "op": "rotate_free", "layerId": "body", "frameId": "rest", "degrees": degrees, "rect": area }]);
        assert_eq!(apply(&doc, quarter), apply(&doc, free), "{degrees}");
    }
    for degrees in [0, 360, -360] {
        let free = json!([{ "op": "rotate_free", "layerId": "body", "frameId": "rest", "degrees": degrees }]);
        assert_eq!(apply(&doc, free), doc, "{degrees}");
    }
}

#[test]
fn turns_only_what_is_drawn_with_the_same_result() {
    let doc = apply(
        &blank(),
        json!([
            rect("body", (9, 5, 5, 9), 1),
            rect("body", (12, 11, 5, 3), 2)
        ]),
    );
    let turn = |area: Rect, pixels: &[u8]| {
        Rotation::new(33.0, (12.0, 8.5), (1, 0)).draw(&Source {
            pixels,
            width: 24,
            area,
        })
    };
    let pixels = raster(&doc, "rest", "body");
    let drawn = Rect::new(9, 5, 8, 9);
    assert_eq!(opaque_area(pixels, 24, doc.canvas()), Some(drawn));
    assert_eq!(turn(doc.canvas(), pixels), turn(drawn, pixels));
    assert_eq!(opaque_area(&[0; 576], 24, doc.canvas()), None);
    assert_eq!(turn(doc.canvas(), &[0; 576]), []);
}

#[test]
fn keeps_colors_size_and_symmetry_at_any_angle() {
    let doc = apply(
        &blank(),
        json!([
            rect("body", (10, 3, 4, 17), 1),
            rect("body", (11, 4, 2, 15), 2)
        ]),
    );
    let turned = |degrees: f64| {
        let turn = json!([{ "op": "rotate_free", "layerId": "body", "frameId": "rest", "degrees": degrees }]);
        pixels(&apply(&doc, turn), "rest", "body")
    };
    let area = pixels(&doc, "rest", "body").len() as f64;
    for degrees in [7.0, 22.5, 30.0, 45.0, 61.3, 80.0] {
        let right = turned(degrees);
        // Slanted, a bar four pixels wide covers five or six pixels of a row, so its area varies a little.
        assert!(
            right.iter().all(|(_, _, color)| [1, 2].contains(color)),
            "{degrees}"
        );
        assert!(
            (right.len() as f64 / area - 1.0).abs() < 0.17,
            "{degrees}: {} of {area}",
            right.len()
        );
        // A symmetric drawing turned the other way is the mirror image.
        let mut left: Vec<_> = turned(-degrees)
            .into_iter()
            .map(|(x, y, color)| (23 - x, y, color))
            .collect();
        left.sort_by_key(|(x, y, _)| (*y, *x));
        assert_eq!(left, right, "{degrees}");
    }
}

#[test]
fn parts_follow_their_parents_and_keep_their_pixels_when_they_only_move() {
    let doc = figure();
    let posed = apply(
        &doc,
        pose(json!([
            { "frameId": "one", "moves": [{ "layerId": "body", "dx": 2, "dy": -1 }, { "layerId": "hand", "dy": 1 }] },
            { "frameId": "two", "moves": [{ "layerId": "arm", "degrees": -90 }] },
        ])),
    );
    let moved = |layer: &str, dx: usize, up: usize| -> Vec<_> {
        let drawn = pixels(&doc, "rest", layer);
        drawn
            .into_iter()
            .map(|(x, y, color)| (x + dx, y - up, color))
            .collect()
    };
    assert_eq!(pixels(&posed, "one", "body"), moved("body", 2, 1));
    assert_eq!(pixels(&posed, "one", "arm"), moved("arm", 2, 1));
    assert_eq!(pixels(&posed, "one", "hand"), moved("hand", 2, 0));
    // The arm points to the right, with the hand at its end.
    let block = |(x0, y0): (usize, usize), (x1, y1): (usize, usize), color| -> Vec<_> {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y, color)))
            .collect()
    };
    assert_eq!(pixels(&posed, "two", "body"), pixels(&doc, "rest", "body"));
    assert_eq!(pixels(&posed, "two", "arm"), block((12, 7), (18, 9), 2));
    assert_eq!(pixels(&posed, "two", "hand"), block((18, 7), (20, 9), 3));
    // Everything that is no part stays, the drawing itself included.
    assert_eq!(posed.frame("rest"), doc.frame("rest"));
    for frame in ["one", "two"] {
        assert_eq!(pixels(&posed, frame, "shadow"), [(0, 23, 4)]);
    }
}

#[test]
fn stands_on_the_ground_and_replaces_what_a_frame_showed() {
    let doc = figure();
    let standing = json!([{ "frameId": "one", "ground": 21, "moves": [{ "layerId": "body", "degrees": 20 }] }]);
    let once = apply(&doc, pose(standing.clone()));
    let lowest = LAYERS[..3]
        .iter()
        .flat_map(|layer| pixels(&once, "one", layer))
        .map(|(_, y, _)| y)
        .max();
    assert_eq!(lowest, Some(21));
    assert_eq!(apply(&once, pose(standing)), once);
    // The frame it reads from can be posed as well.
    let own = apply(
        &doc,
        pose(json!([{ "frameId": "rest", "moves": [{ "layerId": "body", "dy": 2 }] }])),
    );
    assert_eq!(
        pixels(&own, "rest", "body").len(),
        pixels(&doc, "rest", "body").len()
    );
    assert_eq!(pixels(&own, "rest", "body")[0], (10, 8, 1));
}

#[test]
fn refuses_unclear_poses_and_writes_outside_the_scope() {
    let doc = figure();
    let message = |scope: Value, operations: Value| {
        let error = apply_in(&doc, scope, operations).unwrap_err();
        format!("{}: {}", error.code, error.message)
    };
    let all = || json!({ "layerIds": LAYERS });
    let parts = |parts: Value| json!([{ "op": "pose", "sourceFrameId": "rest", "parts": parts, "poses": [{ "frameId": "one" }] }]);
    let one = |moves: Value| pose(json!([{ "frameId": "one", "moves": moves }]));
    for (operations, expected) in [
        (
            parts(json!([])),
            "INVALID_POSE: operations[0] (pose): A pose needs 1..32 parts and 1..64 frames.",
        ),
        (
            parts(
                json!([{ "layerId": "hand", "joint": [1, 1], "parent": "arm" }, { "layerId": "arm", "joint": [1, 1] }]),
            ),
            "INVALID_POSE: operations[0] (pose): Part hand needs its parent arm listed before it.",
        ),
        (
            parts(
                json!([{ "layerId": "arm", "joint": [1, 1] }, { "layerId": "arm", "joint": [1, 1] }]),
            ),
            "INVALID_POSE: operations[0] (pose): Part arm is listed twice.",
        ),
        (
            parts(json!([{ "layerId": "arm", "joint": [1, 49] }])),
            "INVALID_OPERATION: operations[0] (pose): joint must be [x, y], at most one canvas size beyond the canvas.",
        ),
        (
            parts(json!([{ "layerId": "leg", "joint": [1, 1] }])),
            "UNKNOWN_LAYER: operations[0] (pose): Unknown layer: leg.",
        ),
        (
            one(json!([{ "layerId": "shadow", "dx": 1 }])),
            "INVALID_POSE: operations[0] (pose): Frame one moves shadow, which is no part or is listed twice.",
        ),
        (
            one(json!([{ "layerId": "arm", "degrees": 400 }])),
            "INVALID_OPERATION: operations[0] (pose): degrees must be a number from -360 to 360.",
        ),
        (
            one(json!([{ "layerId": "body", "dx": 11 }])),
            "OUT_OF_BOUNDS: operations[0] (pose): Operation would clip an opaque pixel at (24, 6); the canvas is 24×24. (frame one, layer body)",
        ),
        (
            pose(json!([{ "frameId": "one" }, { "frameId": "one" }])),
            "INVALID_POSE: operations[0] (pose): Frame one is posed twice.",
        ),
        (
            pose(json!([{ "frameId": "three" }])),
            "UNKNOWN_FRAME: operations[0] (pose): Unknown frame: three. (frame three, layer body)",
        ),
    ] {
        assert_eq!(message(all(), operations), expected);
    }
    let still = || pose(json!([{ "frameId": "one" }]));
    let protected = message(json!({ "layerIds": ["body", "arm"] }), still());
    assert!(protected.starts_with("SCOPE_VIOLATION"), "{protected}");
    let protected = message(json!({ "layerIds": LAYERS, "frameIds": ["two"] }), still());
    assert!(protected.starts_with("SCOPE_VIOLATION"), "{protected}");
}
