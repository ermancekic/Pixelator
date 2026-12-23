//! Color names and ramps of a palette.
mod common;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::presets::{style_input, style_preset, style_presets};
use pixelator_engine::types::{
    ColorRamp, CreateDocumentInput, EditScope, PixelDocument, PixelStyle,
};
use pixelator_engine::validate::validate_document;
use serde_json::{Value, json};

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
fn keeps_roles_with_their_palette_slot_fits_them_to_a_shorter_palette_and_drops_them_on_a_remap() {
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
