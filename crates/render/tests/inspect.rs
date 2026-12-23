//! Detail views, inspection images, comparisons and contact sheets.
mod common;

use common::*;
use pixelator_engine::types::{
    CreateDocumentInput, Pivot, PixelDocument, Rect, TerrainMode, Tileset,
};
use pixelator_render::export_layout::rgba_of;
use pixelator_render::images::render_png;
use pixelator_render::inspect::{
    ContactSheetOptions, InspectMode, InspectionImage, InspectionOptions, Origin,
    render_comparison, render_contact_sheet, render_inspection, view_document,
};
use serde_json::json;

fn palette() -> Vec<String> {
    strings(&["#00000000", "#FF0000", "#0000FF", "#FFFFFF"])
}

fn sprite() -> PixelDocument {
    let doc = create(CreateDocumentInput {
        palette: Some(palette()),
        layers: Some(layers(&[("body", "Body"), ("gear", "Gear")])),
        frames: Some(frames(&[("a", None), ("b", None)])),
        pivot: Some(Pivot { x: 2.0, y: 3.0 }),
        ..input(4, 3)
    });
    apply(
        &doc,
        json!([
            { "op": "rows", "layerId": "body", "frameId": "a", "x": 0, "y": 0, "rows": ["11..", ".11.", "...."] },
            { "op": "rows", "layerId": "gear", "frameId": "a", "x": 0, "y": 0, "rows": ["....", "..2.", "...3"] },
            { "op": "rows", "layerId": "body", "frameId": "b", "x": 0, "y": 0, "rows": ["....", ".11.", ".11."] },
        ]),
        &scope(&["body", "gear"]),
    )
}

/// Frame "a" at its native size, with some options changed.
fn frame(
    doc: &PixelDocument,
    change: impl FnOnce(&mut InspectionOptions),
) -> pixelator_engine::errors::AppResult<InspectionImage> {
    let mut options = InspectionOptions::new(vec!["a".into()], 1, 0, 1);
    change(&mut options);
    render_inspection(doc, &options)
}

fn rect(x: i64, y: i64, width: i64, height: i64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn crops_every_frame_to_a_region_keeps_the_pivot_inside_it_and_drops_the_tile_grid() {
    let tiled = PixelDocument {
        tileset: Some(Tileset {
            tile_width: 2,
            tile_height: 1,
            terrain_mode: TerrainMode::Mixed,
            terrains: vec![],
            tiles: vec![],
        }),
        ..sprite()
    };
    let view = view_document(&tiled, Some(rect(1, 1, 3, 2)), None).unwrap();
    assert_eq!(
        (view.width, view.height, view.pivot, view.tileset.clone()),
        (3, 2, Pivot { x: 1.0, y: 2.0 }, None)
    );
    assert_eq!(
        view.frames
            .iter()
            .map(|item| item.cels["body"].clone())
            .collect::<Vec<_>>(),
        [vec![1, 1, 0, 0, 0, 0], vec![1, 1, 0, 1, 1, 0]]
    );
    assert_eq!(view.frames[0].cels["gear"], [0, 2, 0, 0, 0, 3]);
    assert_eq!(
        read_png(&render_png(&view, 1.0, Some("a")).unwrap()).data[..8],
        [255, 0, 0, 255, 0, 0, 255, 255]
    );
}

#[test]
fn isolates_layers_also_hidden_ones_and_rejects_unknown_layers_and_outside_regions() {
    let mut hidden = sprite();
    for layer in &mut hidden.layers {
        layer.visible = layer.id != "gear";
    }
    let gear = read_png(
        &frame(
            &view_document(&hidden, None, Some(&strings(&["gear"]))).unwrap(),
            |_| {},
        )
        .unwrap()
        .png,
    );
    assert_eq!(
        [gear.pixel(0, 0), gear.pixel(2, 1), gear.pixel(3, 2)],
        [[0, 0, 0, 0], [0, 0, 255, 255], [255, 255, 255, 255]]
    );
    assert_message(
        view_document(&sprite(), None, Some(&strings(&["cape"]))),
        "Layer cape does not exist.",
    );
    assert_message(
        view_document(&sprite(), Some(rect(2, 0, 3, 1)), None),
        "The area must lie inside the canvas.",
    );
}

#[test]
fn renders_the_plain_view_like_the_export_and_enlarges_without_smoothing() {
    let plain = frame(&sprite(), |options| options.scale = 3).unwrap();
    assert_eq!(
        (
            plain.width,
            plain.height,
            plain.margin.left,
            plain.margin.top,
            plain.grid.clone()
        ),
        (12, 9, 0, 0, None)
    );
    assert_eq!(
        read_png(&plain.png).data,
        read_png(&render_png(&sprite(), 3.0, Some("a")).unwrap()).data
    );
}

#[test]
fn comparison_keeps_erasures_distinct_when_all_preferred_colors_are_taken() {
    let mut before = sprite();
    before.palette = strings(&[
        "#00000000",
        "#00FFFF",
        "#FF00FF",
        "#FFFF00",
        "#00FF00",
        "#FF8000",
        "#8000FF",
        "#0080FF",
    ]);
    before.max_colors = 7;
    let mut after = before.clone();
    after.palette[7] = "#FF0080".into();
    after.frames[0].cels["body"][..2].copy_from_slice(&[0, 2]);
    let mut options = InspectionOptions::new(strings(&["a", "b"]), 2, 1, 1);
    options.background = Some("#ff00fd".into());
    options.grid = Some(2);
    let (image, report) = render_comparison(&after, &before, &options).unwrap();
    let marker = &report.erased_color;
    assert!(!before.palette.contains(marker) && !after.palette.contains(marker));
    assert_ne!(marker, "#FF00FD");
    assert_ne!(Some(marker), image.layout.gutter_color.as_ref());
    assert_ne!(marker, &image.grid.unwrap().color);
    let png = read_png(&image.png);
    let (x, y) = (image.margin.left as u32, image.margin.top as u32);
    assert_eq!(png.pixel(x, y), rgba_of(marker));
    assert_eq!(png.pixel(x + 1, y), [255, 0, 255, 255]);
}

#[test]
fn shows_the_silhouette_in_black_on_white_and_brightness_without_hue() {
    let shape = read_png(
        &frame(&sprite(), |options| {
            options.mode = Some(InspectMode::Silhouette)
        })
        .unwrap()
        .png,
    );
    assert_eq!(
        [shape.pixel(0, 0), shape.pixel(2, 1), shape.pixel(3, 0)],
        [[0, 0, 0, 255], [0, 0, 0, 255], [255, 255, 255, 255]]
    );
    let gray = read_png(
        &frame(&sprite(), |options| {
            options.mode = Some(InspectMode::Values)
        })
        .unwrap()
        .png,
    );
    assert_eq!(
        [
            gray.pixel(0, 0),
            gray.pixel(2, 1),
            gray.pixel(3, 2),
            gray.pixel(3, 0)
        ],
        [
            [76, 76, 76, 255],
            [29, 29, 29, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 0]
        ]
    );
}

#[test]
fn puts_a_flat_color_or_a_checkerboard_behind_transparent_pixels_only() {
    let flat = read_png(
        &frame(&sprite(), |options| {
            options.background = Some("#102030".into());
            options.scale = 2;
        })
        .unwrap()
        .png,
    );
    assert_eq!(
        [flat.pixel(7, 0), flat.pixel(0, 0)],
        [[16, 32, 48, 255], [255, 0, 0, 255]]
    );
    let checker = read_png(
        &frame(&sprite(), |options| {
            options.background = Some("checker".into());
            options.scale = 8;
        })
        .unwrap()
        .png,
    );
    assert_eq!(
        [
            checker.pixel(31, 0),
            checker.pixel(31, 8),
            checker.pixel(0, 0)
        ],
        [[200, 200, 200, 255], [180, 180, 180, 255], [255, 0, 0, 255]]
    );
}

#[test]
fn adds_rulers_and_grid_lines_that_map_image_positions_back_to_canvas_pixels() {
    let view = view_document(&sprite(), Some(rect(1, 0, 3, 3)), None).unwrap();
    let image = frame(&view, |options| {
        options.scale = 8;
        options.grid = Some(2);
        options.origin = Some(Origin { x: 1, y: 0 });
    })
    .unwrap();
    let (left, top) = (image.margin.left, image.margin.top);
    let png = read_png(&image.png);
    assert_eq!(
        [left, top, image.width, image.height],
        [14, 16, 14 + 24, 16 + 24]
    );
    assert_eq!(
        serde_json::to_value(&image.grid).unwrap(),
        json!({ "spacing": 2, "color": "#00FFFF", "lines": true })
    );
    // Canvas pixel (2, 1) is the second column of the view: its left edge carries a grid line, its inside the color.
    let at = |x: i64, y: i64, dx: i64, dy: i64| {
        png.pixel((left + (x - 1) * 8 + dx) as u32, (top + y * 8 + dy) as u32)
    };
    assert_eq!(
        [at(2, 1, 4, 4), at(1, 0, 4, 4), at(1, 1, 4, 4)],
        [[0, 0, 255, 255], [255, 0, 0, 255], [255, 0, 0, 255]]
    );
    assert_eq!(
        [at(2, 1, 0, 4), at(3, 2, 0, 4), at(1, 2, 4, 0)],
        [[0, 255, 255, 255], [255, 255, 255, 255], [0, 255, 255, 255]]
    );
    // Rulers sit outside the image: white paper, black ticks at the first pixel and at every multiple of the spacing.
    let (l, t) = (left as u32, top as u32);
    assert_eq!(
        [
            png.pixel(0, 0),
            png.pixel(l, t - 1),
            png.pixel(l + 8, t - 1),
            png.pixel(l + 16, t - 1),
            png.pixel(l - 1, t + 16)
        ],
        [
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255]
        ]
    );
    // Below scale 3 the lines would hide the art, so only the rulers remain.
    let small = frame(&sprite(), |options| {
        options.scale = 2;
        options.grid = Some(2);
    })
    .unwrap();
    assert!(!small.grid.as_ref().unwrap().lines);
    assert_eq!(
        read_png(&small.png).pixel(
            (small.margin.left + 4) as u32,
            (small.margin.top + 2) as u32
        ),
        [0, 0, 255, 255]
    );
}

#[test]
fn gives_each_cell_of_a_sheet_its_own_rulers_and_avoids_the_gutter_color_for_the_grid() {
    let magenta = PixelDocument {
        palette: strings(&["#00000000", "#FF0000", "#0000FF", "#00FFFF"]),
        ..sprite()
    };
    let sheet = render_inspection(
        &magenta,
        &InspectionOptions {
            grid: Some(2),
            ..InspectionOptions::new(strings(&["a", "b"]), 2, 1, 4)
        },
    )
    .unwrap();
    assert_match(
        &serde_json::to_value(&sheet.layout).unwrap(),
        &json!({ "gutterColor": "#FF00FF", "columns": 2 }),
    );
    assert_eq!(sheet.grid.as_ref().unwrap().color, "#FFFF00");
    let png = read_png(&sheet.png);
    let (left, top) = (sheet.margin.left as u32, sheet.margin.top as u32);
    assert_eq!(
        [
            png.pixel(left + 16, top + 2),
            png.pixel(left, top - 1),
            png.pixel(left + 20, top - 1)
        ],
        [[255, 0, 255, 255], [0, 0, 0, 255], [0, 0, 0, 255]]
    );
    assert_message(
        frame(&sprite(), |options| options.scale = 0),
        "Zoom must be a whole number from 1 to 32.",
    );
}

#[test]
fn lays_assets_out_at_one_scale_bottom_aligned_per_row_numbered_and_on_a_shared_background() {
    let tall = apply(
        &create(CreateDocumentInput {
            palette: Some(palette()),
            ..input(2, 6)
        }),
        json!([{ "op": "rect", "layerId": "base", "x": 0, "y": 0, "width": 2, "height": 6, "color": 2 }]),
        &scope(&["base"]),
    );
    let (first, last) = (sprite(), sprite());
    let sheet = render_contact_sheet(
        &[&first, &tall, &last],
        &ContactSheetOptions {
            scale: 2,
            background: Some("#204060".into()),
            max_width: Some(40),
        },
    )
    .unwrap();
    assert_json(
        &serde_json::to_value(&sheet.cells).unwrap(),
        &json!([{ "label": 1, "x": 8, "y": 14, "width": 8, "height": 6 }, { "label": 2, "x": 24, "y": 8, "width": 4, "height": 12 }, { "label": 3, "x": 8, "y": 44, "width": 8, "height": 6 }]),
    );
    assert_eq!([sheet.width, sheet.height], [36, 74]);
    let png = read_png(&sheet.png);
    assert_eq!(
        [
            png.pixel(0, 0),
            png.pixel(8, 14),
            png.pixel(14, 14),
            png.pixel(24, 8),
            png.pixel(9, 23)
        ],
        [
            [32, 64, 96, 255],
            [255, 0, 0, 255],
            [32, 64, 96, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 255]
        ]
    );
    assert_message(
        render_contact_sheet(
            &[],
            &ContactSheetOptions {
                scale: 1,
                background: None,
                max_width: None,
            },
        ),
        "A contact sheet needs at least one asset.",
    );
    let huge: Vec<PixelDocument> = (0..3)
        .map(|_| {
            create(CreateDocumentInput {
                palette: Some(palette()),
                ..input(4000, 3000)
            })
        })
        .collect();
    let huge: Vec<&PixelDocument> = huge.iter().collect();
    assert_message(
        render_contact_sheet(
            &huge,
            &ContactSheetOptions {
                scale: 1,
                background: None,
                max_width: Some(4096),
            },
        ),
        "The contact sheet would be too large.",
    );
}
