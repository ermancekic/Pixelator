//! How a batch names its failing operation and repeats a drawing on several frames.
mod common;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::errors::AppError;
use pixelator_engine::types::{CreateDocumentInput, EditScope, PixelDocument};
use serde_json::{Value, json};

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
