//! The number of pixels that change from frame to frame.
use pixelator_engine::document::create_document;
use pixelator_engine::edit::apply_operations;
use pixelator_engine::motion::{Motion, motion};
use pixelator_engine::types::{CreateDocumentInput, EditScope, PixelDocument};
use serde_json::{Value, json};

/// Four frames a to d of 4×1 pixels, tagged as given.
fn walk(tags: Value) -> PixelDocument {
    let input: CreateDocumentInput = CreateDocumentInput {
        width: 4,
        height: 1,
        frames: serde_json::from_value(
            json!([{ "id": "a" }, { "id": "b" }, { "id": "c" }, { "id": "d" }]),
        )
        .unwrap(),
        layers: serde_json::from_value(json!([{ "id": "base", "name": "Base" }])).unwrap(),
        ..CreateDocumentInput::default()
    };
    let rows = |frame: &str, row: &str| json!({ "op": "rows", "layerId": "base", "frameId": frame, "x": 0, "y": 0, "rows": [row] });
    let operations = json!([rows("a", "11.."), rows("b", ".11."), rows("c", ".11."), rows("d", "2222"), { "op": "set_tags", "tags": tags }]);
    let scope: EditScope =
        serde_json::from_value(json!({ "layerIds": ["base"], "allowFrameChanges": true })).unwrap();
    let operations: Vec<_> = serde_json::from_value(operations).unwrap();
    apply_operations(&create_document(&input).unwrap(), &operations, &scope, None)
        .unwrap()
        .document
}

fn counts(motion: &Motion) -> Vec<(String, i64)> {
    let step = |step: &pixelator_engine::motion::MotionStep| {
        (format!("{}{}", step.from, step.to), step.changed_pixels)
    };
    motion.steps.iter().map(step).collect()
}

fn steps(expected: &[(&str, i64)]) -> Vec<(String, i64)> {
    expected
        .iter()
        .map(|(name, count)| (name.to_string(), *count))
        .collect()
}

#[test]
fn counts_every_step_and_the_way_back_of_a_loop() {
    let all = motion(&walk(json!([])));
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].tag, None);
    assert_eq!(
        counts(&all[0]),
        steps(&[("ab", 2), ("bc", 0), ("cd", 4), ("da", 4)])
    );
}

#[test]
fn follows_the_tags_and_adds_the_way_back_only_where_the_playback_starts_over() {
    let tagged = motion(&walk(json!([
        { "name": "loop", "from": 0, "to": 2 },
        { "name": "once", "from": 0, "to": 2, "loop": false },
        { "name": "swing", "from": 0, "to": 2, "direction": "pingpong" },
        { "name": "pair", "from": 2, "to": 3 },
        { "name": "still", "from": 1, "to": 1 },
    ])));
    let names: Vec<_> = tagged
        .iter()
        .map(|motion| motion.tag.as_deref().unwrap())
        .collect();
    assert_eq!(names, ["loop", "once", "swing", "pair"]);
    assert_eq!(
        counts(&tagged[0]),
        steps(&[("ab", 2), ("bc", 0), ("ca", 2)])
    );
    assert_eq!(counts(&tagged[1]), steps(&[("ab", 2), ("bc", 0)]));
    assert_eq!(counts(&tagged[2]), steps(&[("ab", 2), ("bc", 0)]));
    assert_eq!(counts(&tagged[3]), steps(&[("cd", 4)]));
}
