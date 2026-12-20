//! Port of tests/images.test.ts. The two cases that need the Store ("rejects unknown imported colors in a locked project
//! without leaving an asset" and "imports a fully transparent PNG into a locked palette without introducing a foreign black
//! swatch") belong to the server crate.
mod common;

use common::*;
use pixelator_engine::engine::composite;
use pixelator_engine::json::MAX_SAFE_INTEGER;
use pixelator_engine::types::{CreateDocumentInput, Pivot, PixelDocument};
use pixelator_render::export_encode::encode_export;
use pixelator_render::export_layout::{
    ONION_COLORS, Onion, SheetOptions, SheetRaster, frames_for, rgba_of, sheet_layout, sheet_raster,
};
use pixelator_render::export_plan::{
    ExportFormat, ExportNaming, ExportOptions, ExportRequest, ExportSubject, plan_export,
};
use pixelator_render::images::{
    PngSource, SliceOptions, import_png, render_png, render_thumbnail, slice_sheet,
};
use serde_json::json;

fn palette() -> Vec<String> {
    strings(&["#00000000", "#FF0000", "#0000FF", "#FFFFFF"])
}

fn import(
    source: &str,
    max_colors: i64,
    locked: bool,
) -> pixelator_engine::errors::AppResult<PixelDocument> {
    import_png(PngSource::Base64(source), max_colors, locked)
}

#[test]
fn imports_binary_alpha_and_exact_colors_without_quantization_then_exports_the_same_raster() {
    let rgba = [
        [255, 0, 0, 255],
        [0, 0, 255, 255],
        [0, 0, 0, 0],
        [255, 0, 0, 255],
    ];
    let doc = import(
        &format!("data:image/png;base64,{}", png_base64(2, 2, &rgba)),
        2,
        true,
    )
    .unwrap();
    assert_eq!(
        (doc.width, doc.height, doc.max_colors, doc.palette_locked),
        (2, 2, 2, true)
    );
    assert_eq!(doc.palette, ["#00000000", "#FF0000", "#0000FF"]);
    assert_eq!(cel(&doc, 0, 0), [1, 2, 0, 1]);
    let exported = read_png(&render_png(&doc, 1.0, None, None).unwrap());
    assert_eq!(exported.data, rgba.concat());
    assert_eq!(
        cel(
            &import(
                &base64(&render_png(&doc, 1.0, None, None).unwrap()),
                2,
                false
            )
            .unwrap(),
            0,
            0
        ),
        [1, 2, 0, 1]
    );
}

#[test]
fn rejects_partial_alpha_instead_of_silently_thresholding_it() {
    assert_code(
        import(
            &png_base64(2, 1, &[[255, 0, 0, 255], [255, 0, 0, 128]]),
            2,
            false,
        ),
        "PARTIAL_ALPHA",
    );
}

#[test]
fn rejects_excessive_colors_instead_of_merging_them_into_a_smaller_palette() {
    assert_code(
        import(
            &png_base64(
                3,
                1,
                &[[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]],
            ),
            2,
            false,
        ),
        "PALETTE_LIMIT",
    );
}

#[test]
fn imports_images_wider_and_taller_than_64_pixels_losslessly() {
    let rgba = vec![[255, 0, 0, 255]; 128 * 96];
    let doc = import(&png_base64(128, 96, &rgba), 2, false).unwrap();
    assert_eq!([doc.width, doc.height], [128, 96]);
    assert_eq!(
        read_png(&render_png(&doc, 1.0, None, None).unwrap()).data,
        rgba.concat()
    );
}

#[test]
fn rejects_non_png_corrupted_crc_and_zero_size_image_input() {
    assert_code(import(&base64(b"not a png"), 2, false), "PNG_REQUIRED");
    let mut corrupted = png_bytes(1, 1, &[[255, 0, 0, 255]]);
    corrupted[29] ^= 1;
    assert_code(import(&base64(&corrupted), 2, false), "PNG_INVALID");
    let mut zero_size = png_bytes(1, 1, &[[255, 0, 0, 255]]);
    zero_size[16..20].copy_from_slice(&0u32.to_be_bytes());
    assert_code(import(&base64(&zero_size), 2, false), "PNG_SIZE");
}

#[test]
fn renders_bounded_nearest_neighbor_thumbnails_with_aspect_ratio_and_compositing_preserved() {
    let mut doc = create(CreateDocumentInput {
        palette: Some(palette()),
        layers: Some(layers(&[("base", "Base"), ("top", "Top")])),
        ..input(4, 2)
    });
    set_cel(&mut doc, 0, vec![1, 0, 2, 3, 0, 1, 3, 2], 0);
    set_cel(&mut doc, 1, vec![0, 0, 1, 0, 0, 0, 0, 0], 0);
    let thumbnail = read_png(&render_thumbnail(&doc, 2.0).unwrap());
    assert_eq!([thumbnail.width, thumbnail.height], [2, 1]);
    assert_eq!(thumbnail.data, [255, 0, 0, 255, 255, 0, 0, 255]);
    let native = read_png(&render_thumbnail(&doc, 96.0).unwrap());
    assert_eq!([native.width, native.height], [4, 2]);
    assert_eq!(native.data, composite(&doc, None).unwrap());
    let tall = create(CreateDocumentInput {
        palette: Some(palette()),
        ..input(1, 1025)
    });
    let tall = read_png(&render_thumbnail(&tall, 96.0).unwrap());
    assert_eq!([tall.width, tall.height], [1, 96]);
    let wide = create(CreateDocumentInput {
        palette: Some(palette()),
        ..input(2048, 1024)
    });
    let wide = read_png(&render_thumbnail(&wide, 96.0).unwrap());
    assert_eq!([wide.width, wide.height], [96, 48]);
}

#[test]
fn rejects_invalid_thumbnail_size() {
    for size in [0.0, -1.0, 1.5, f64::INFINITY, MAX_SAFE_INTEGER + 1.0] {
        assert_code(
            render_thumbnail(
                &create(CreateDocumentInput {
                    palette: Some(palette()),
                    ..input(1, 1)
                }),
                size,
            ),
            "RENDER_SIZE",
        );
    }
}

#[test]
fn renders_exact_nearest_neighbor_blocks_with_compositing_and_transparent_edges_preserved() {
    let mut doc = create(CreateDocumentInput {
        palette: Some(palette()),
        layers: Some(layers(&[
            ("body", "Body"),
            ("weapon", "Weapon"),
            ("hidden", "Hidden"),
        ])),
        ..input(3, 2)
    });
    set_cel(&mut doc, 0, vec![1, 0, 2, 0, 1, 0], 0);
    set_cel(&mut doc, 1, vec![0, 2, 0, 0, 0, 0], 0);
    set_cel(&mut doc, 2, vec![3, 3, 3, 3, 3, 3], 0);
    doc.layers[2].visible = false;
    let source_colors = [
        [255, 0, 0, 255],
        [0, 0, 255, 255],
        [0, 0, 255, 255],
        [0, 0, 0, 0],
        [255, 0, 0, 255],
        [0, 0, 0, 0],
    ];
    assert_eq!(
        read_png(&render_png(&doc, 1.0, None, None).unwrap()).data,
        source_colors.concat()
    );
    let enlarged = read_png(&render_png(&doc, 3.0, None, None).unwrap());
    assert_eq!([enlarged.width, enlarged.height], [9, 6]);
    for (i, color) in source_colors.iter().enumerate() {
        for dy in 0..3 {
            for dx in 0..3 {
                let (x, y) = ((i % 3) * 3 + dx, (i / 3) * 3 + dy);
                assert_eq!(enlarged.pixel(x as u32, y as u32), *color);
            }
        }
    }
    let round_trip = import(
        &base64(&render_png(&doc, 1.0, None, None).unwrap()),
        3,
        false,
    )
    .unwrap();
    assert_eq!(
        composite(&round_trip, None).unwrap(),
        composite(&doc, None).unwrap()
    );
}

#[test]
fn rejects_invalid_render_scale() {
    for scale in [0.0, 1.5, 33.0] {
        assert_code(
            render_png(
                &create(CreateDocumentInput {
                    palette: Some(palette()),
                    ..input(8, 8)
                }),
                scale,
                None,
                None,
            ),
            "RENDER_SIZE",
        );
    }
}

#[test]
fn renders_native_and_enlarged_pngs_beyond_1024_pixels() {
    let mut doc = create(CreateDocumentInput {
        palette: Some(palette()),
        ..input(1025, 3)
    });
    let mut pixels = cel(&doc, 0, 0);
    pixels[1024] = 1;
    set_cel(&mut doc, 0, pixels, 0);
    for scale in [1u32, 2] {
        let png = read_png(&render_png(&doc, scale as f64, None, None).unwrap());
        assert_eq!([png.width, png.height], [1025 * scale, 3 * scale]);
        let at = (1024 * scale * 4) as usize;
        assert_eq!(png.data[at..at + 4], [255, 0, 0, 255]);
    }
}

fn walk() -> PixelDocument {
    let doc = create(CreateDocumentInput {
        palette: Some(palette()),
        layers: Some(layers(&[("body", "Body")])),
        pivot: Some(Pivot { x: 1.0, y: 1.0 }),
        frames: Some(frames(&[
            ("idle", Some(300)),
            ("walk_1", None),
            ("walk_2", Some(120)),
        ])),
        tags: Some(tags(
            json!([{ "name": "idle", "from": 0, "to": 0 }, { "name": "walk", "from": 1, "to": 2, "direction": "pingpong" }]),
        )),
        ..input(2, 1)
    });
    apply(
        &doc,
        json!([
            { "op": "rows", "layerId": "body", "frameId": "idle", "x": 0, "y": 0, "rows": ["1."] },
            { "op": "rows", "layerId": "body", "frameId": "walk_1", "x": 0, "y": 0, "rows": [".2"] },
            { "op": "rows", "layerId": "body", "frameId": "walk_2", "x": 0, "y": 0, "rows": ["33"] },
        ]),
        &scope(&["body"]),
    )
}

fn pixel(image: &SheetRaster, x: i64, y: i64) -> [u8; 4] {
    let at = ((y * image.width + x) * 4) as usize;
    [
        image.rgba[at],
        image.rgba[at + 1],
        image.rgba[at + 2],
        image.rgba[at + 3],
    ]
}

fn sheet(doc: &PixelDocument, options: SheetOptions) -> SheetRaster {
    sheet_raster(doc, &options, None).unwrap()
}

#[test]
fn lays_frames_out_in_rows_with_a_gutter_color_outside_the_palette_and_keeps_transparency_inside_cells()
 {
    let doc = walk();
    let image = sheet(
        &doc,
        SheetOptions {
            columns: Some(2),
            gutter: Some(1),
            ..SheetOptions::default()
        },
    );
    let layout = &image.layout;
    assert_match(
        &serde_json::to_value(layout).unwrap(),
        &json!({ "columns": 2, "rows": 2, "gutter": 1, "gutterColor": "#FF00FF", "width": 5, "height": 3 }),
    );
    let cells: Vec<(&str, i64, i64, i64)> = layout
        .cells
        .iter()
        .map(|cell| (cell.frame_id.as_str(), cell.x, cell.y, cell.duration_ms))
        .collect();
    assert_eq!(
        cells,
        [
            ("idle", 0, 0, 300),
            ("walk_1", 3, 0, 100),
            ("walk_2", 0, 2, 120)
        ]
    );
    assert_eq!(
        [image.width, image.rgba.len() as i64 / 4 / image.width],
        [5, 3]
    );
    assert_eq!(pixel(&image, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 1, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(&image, 2, 0), [255, 0, 255, 255]);
    assert_eq!(pixel(&image, 4, 0), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 1, 2), [255, 255, 255, 255]);
    assert_eq!(pixel(&image, 4, 2), [255, 0, 255, 255]);
    let magenta = create(CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#FF00FF"])),
        frames: Some(frames(&[("a", None), ("b", None)])),
        ..input(1, 1)
    });
    assert_eq!(
        sheet_layout(
            &magenta,
            &SheetOptions {
                gutter: Some(1),
                ..SheetOptions::default()
            }
        )
        .unwrap()
        .gutter_color
        .as_deref(),
        Some("#00FFFF")
    );
    assert_code(
        sheet_layout(
            &doc,
            &SheetOptions {
                frame_ids: Some(strings(&["missing"])),
                ..SheetOptions::default()
            },
        ),
        "UNKNOWN_FRAME",
    );
    assert_eq!(
        frames_for(&doc, Some("walk")).unwrap(),
        ["walk_1", "walk_2"]
    );
    assert_code(frames_for(&doc, Some("run")), "UNKNOWN_TAG");
}

#[test]
fn tints_neighboring_frames_only_where_the_inspected_frame_is_transparent() {
    let doc = walk();
    let image = sheet(
        &doc,
        SheetOptions {
            frame_ids: Some(strings(&["walk_1"])),
            onion: Some(Onion {
                before: Some(1),
                after: Some(1),
            }),
            ..SheetOptions::default()
        },
    );
    let blue = rgba_of(ONION_COLORS.before[0]);
    assert_eq!(pixel(&image, 0, 0), blue);
    assert_eq!(pixel(&image, 1, 0), [0, 0, 255, 255]);
    let last = sheet(
        &doc,
        SheetOptions {
            frame_ids: Some(strings(&["walk_2"])),
            onion: Some(Onion {
                before: None,
                after: Some(2),
            }),
            ..SheetOptions::default()
        },
    );
    assert_eq!(pixel(&last, 0, 0), [255, 255, 255, 255]);
}

#[test]
fn paints_an_inspection_background_under_transparent_pixels_only_and_keeps_the_gutter_distinct_from_it()
 {
    let doc = walk();
    assert_eq!(
        read_png(&render_png(&doc, 1.0, Some("idle"), None).unwrap()).pixel(1, 0),
        [0, 0, 0, 0]
    );
    let single = read_png(&render_png(&doc, 2.0, Some("idle"), Some("#102030")).unwrap());
    assert_eq!(single.pixel(1, 1), [255, 0, 0, 255]);
    assert_eq!(single.pixel(2, 0), [16, 32, 48, 255]);
    let backed = sheet(
        &doc,
        SheetOptions {
            columns: Some(2),
            gutter: Some(1),
            background: Some("#ff00ff".into()),
            ..SheetOptions::default()
        },
    );
    assert_eq!(backed.layout.gutter_color.as_deref(), Some("#00FFFF"));
    assert_eq!(pixel(&backed, 1, 0), [255, 0, 255, 255]);
    assert_eq!(pixel(&backed, 2, 0), [0, 255, 255, 255]);
    assert_eq!(pixel(&backed, 4, 2), [0, 255, 255, 255]);
    let tinted = sheet(
        &doc,
        SheetOptions {
            frame_ids: Some(strings(&["walk_1"])),
            onion: Some(Onion {
                before: Some(1),
                after: None,
            }),
            background: Some("#102030".into()),
            ..SheetOptions::default()
        },
    );
    assert_eq!(pixel(&tinted, 0, 0), [48, 96, 255, 255]);
}

#[test]
fn cuts_a_sheet_into_frames_row_by_row_drops_trailing_empty_cells_and_round_trips_the_own_export() {
    let rgba = |index: usize| [[0, 0, 0, 0], [255, 0, 0, 255], [0, 0, 255, 255]][index];
    // 3 columns x 2 rows of 2x1 cells; the last two cells are empty.
    let indices = [1, 0, 2, 2, 0, 1, 1, 1, 0, 0, 0, 0];
    let pixels: Vec<[u8; 4]> = indices.iter().map(|index| rgba(*index)).collect();
    let image = import(&png_base64(6, 2, &pixels), 4, false).unwrap();
    let doc = slice_sheet(
        &image,
        2,
        1,
        &SliceOptions {
            frame_count: None,
            duration_ms: Some(80),
        },
    )
    .unwrap();
    assert_eq!([doc.width, doc.height, doc.frames.len() as i64], [2, 1, 4]);
    let position = |color: &str| {
        image
            .palette
            .iter()
            .position(|entry| entry == color)
            .map_or(-1, |index| index as i64) as u8
    };
    let expected: Vec<Vec<u8>> = [[1, 0], [2, 2], [0, 1], [1, 1]]
        .iter()
        .map(|cell| {
            cell.iter()
                .map(|i| position(["#00000000", "#FF0000", "#0000FF"][*i]))
                .collect()
        })
        .collect();
    assert_eq!(
        doc.frames
            .iter()
            .map(|frame| frame.cels["import"].clone())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(doc.frames.iter().all(|frame| frame.duration_ms == 80));
    assert_eq!(
        slice_sheet(
            &image,
            2,
            1,
            &SliceOptions {
                frame_count: Some(6),
                duration_ms: None
            }
        )
        .unwrap()
        .frames
        .len(),
        6
    );
    assert_code(
        slice_sheet(&image, 4, 1, &SliceOptions::default()),
        "SHEET_SIZE",
    );
    assert_code(
        slice_sheet(
            &image,
            2,
            1,
            &SliceOptions {
                frame_count: Some(7),
                duration_ms: None,
            },
        ),
        "SHEET_FRAMES",
    );
    let files = plan_export(
        ExportSubject::new("asset_1", "Strip", "rev_1", &doc),
        &ExportRequest::new(ExportFormat::Sheet, ExportOptions::default()),
        &ExportNaming::default(),
    )
    .unwrap();
    let encoded = encode_export(&files[0].content().unwrap()).unwrap();
    let round_trip = slice_sheet(
        &import(&base64(&encoded), 4, false).unwrap(),
        2,
        1,
        &SliceOptions::default(),
    )
    .unwrap();
    assert_eq!(
        round_trip
            .frames
            .iter()
            .map(|frame| frame.cels["import"].clone())
            .collect::<Vec<_>>(),
        doc.frames
            .iter()
            .map(|frame| frame.cels["import"].clone())
            .collect::<Vec<_>>()
    );
}
