//! Which files an export plans, their names, links and contents.
mod common;

use common::*;
use pixelator_engine::document::composite;
use pixelator_engine::presets::style_preset;
use pixelator_engine::types::{CreateDocumentInput, Pivot, PixelDocument, PixelStyle};
use pixelator_render::export_encode::encode_export;
use pixelator_render::export_plan::{
    ExportContent, ExportFile, ExportFormat, ExportKey, ExportNaming, ExportOptions, ExportPlace,
    ExportRequest, ExportSubject, ImageContent, export_file, export_url, plan_export,
};
use pixelator_render::palette_formats::PaletteFormat;
use serde_json::{Value, json};

fn palette() -> Vec<String> {
    strings(&["#00000000", "#FF0000", "#0000FF", "#FFFFFF"])
}

fn paint(doc: &PixelDocument, ops: Value) -> PixelDocument {
    apply(doc, ops, &full_scope(doc))
}

/// One 2×2 frame.
fn still() -> PixelDocument {
    let doc = create(CreateDocumentInput {
        palette: Some(palette()),
        pivot: Some(Pivot { x: 1.0, y: 2.0 }),
        ..input(2, 2)
    });
    paint(
        &doc,
        json!([{ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["1.", "23"] }]),
    )
}

/// Three 2×1 frames with an idle tag and a ping-pong walk tag.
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
    paint(
        &doc,
        json!([
            { "op": "rows", "layerId": "body", "frameId": "idle", "x": 0, "y": 0, "rows": ["1."] },
            { "op": "rows", "layerId": "body", "frameId": "walk_1", "x": 0, "y": 0, "rows": [".2"] },
            { "op": "rows", "layerId": "body", "frameId": "walk_2", "x": 0, "y": 0, "rows": ["33"] },
        ]),
    )
}

/// Two 2×2 tiles; tile 1 changes in the second frame.
fn tiles() -> PixelDocument {
    let doc = create(CreateDocumentInput {
        palette: Some(palette()),
        tile_size: Some((2, 2)),
        frames: Some(frames(&[("a", Some(120)), ("b", Some(80))])),
        ..input(4, 2)
    });
    paint(
        &doc,
        json!([
            { "op": "rows", "layerId": "base", "frameId": "a", "x": 0, "y": 0, "rows": ["1122", "1122"] },
            { "op": "rows", "layerId": "base", "frameId": "b", "x": 0, "y": 0, "rows": ["1111", "1111"] },
            { "op": "tile_properties", "tiles": [{ "id": 0, "name": "Wall", "collision": [{ "x": 0, "y": 1, "width": 2, "height": 1 }] }] },
        ]),
    )
}

fn subject<'a>(document: &'a PixelDocument, name: &'a str) -> ExportSubject<'a> {
    ExportSubject::new(
        "asset_0123456789abcdef",
        name,
        "rev_fedcba9876543210",
        document,
    )
}

/// An export request from its JSON form, as the export window and export_asset send it.
fn request(value: Value) -> ExportRequest {
    serde_json::from_value(value).expect("export request")
}

fn plan<'a>(document: &'a PixelDocument, request_json: Value) -> Vec<ExportFile<'a>> {
    plan_export(
        subject(document, "Hero Knight #1"),
        &request(request_json),
        &ExportNaming::default(),
    )
    .unwrap()
}

fn plan_named<'a>(
    document: &'a PixelDocument,
    request_json: Value,
    naming: ExportNaming,
) -> Vec<ExportFile<'a>> {
    plan_export(
        subject(document, "Hero Knight #1"),
        &request(request_json),
        &naming,
    )
    .unwrap()
}

fn keys(files: &[ExportFile<'_>]) -> Vec<&'static str> {
    files.iter().map(|file| file.key.as_str()).collect()
}

fn names(files: &[ExportFile<'_>]) -> Vec<String> {
    files.iter().map(|file| file.name.clone()).collect()
}

fn listed(files: &[ExportFile<'_>]) -> Vec<(&'static str, String, &'static str)> {
    files
        .iter()
        .map(|file| (file.key.as_str(), file.name.clone(), file.mime))
        .collect()
}

fn image(file: &ExportFile<'_>) -> ImageContent {
    match file.content().unwrap() {
        ExportContent::Image(image) => image,
        _ => panic!("{} is no image", file.name),
    }
}

fn data(file: &ExportFile<'_>) -> Value {
    match file.content().unwrap() {
        ExportContent::Data(value) => value,
        _ => panic!("{} holds no JSON data", file.name),
    }
}

fn text(file: &ExportFile<'_>) -> String {
    match file.content().unwrap() {
        ExportContent::Text(text) => text,
        _ => panic!("{} holds no text", file.name),
    }
}

fn decode(file: &ExportFile<'_>) -> Png {
    read_png(&encode_export(&file.content().unwrap()).unwrap())
}

fn naming(place: Option<ExportPlace>, file_name: Option<&str>) -> ExportNaming {
    ExportNaming {
        place,
        file_name: file_name.map(String::from),
    }
}

#[test]
fn lists_the_files_each_format_writes_for_the_asset_at_hand() {
    let (still, walk, tiles) = (still(), walk(), tiles());
    let row = |key: &'static str, name: &str, mime: &'static str| (key, name.to_string(), mime);
    assert_eq!(
        listed(&plan(&still, json!({ "format": "png" }))),
        [row("png", "Hero_Knight_1.png", "image/png")]
    );
    assert_eq!(
        listed(&plan(&walk, json!({ "format": "sheet" }))),
        [
            row("sheet", "Hero_Knight_1.sheet.png", "image/png"),
            row("sheet-json", "Hero_Knight_1.sheet.json", "application/json")
        ]
    );
    assert_eq!(
        keys(&plan(
            &walk,
            json!({ "format": "sheet", "sheetJson": false })
        )),
        ["sheet"]
    );
    assert_eq!(
        listed(&plan(&walk, json!({ "format": "gif" }))),
        [row("gif", "Hero_Knight_1.gif", "image/gif")]
    );
    assert_eq!(
        listed(&plan(&still, json!({ "format": "unity" }))),
        [
            row("png", "Hero_Knight_1.png", "image/png"),
            row("unity", "Hero_Knight_1.unity.json", "application/json")
        ]
    );
    assert_eq!(
        keys(&plan(&walk, json!({ "format": "unity" }))),
        ["sheet", "unity"]
    );
    assert_eq!(
        keys(&plan(&tiles, json!({ "format": "unity" }))),
        ["tileset", "unity"]
    );
    assert_eq!(
        listed(&plan(&walk, json!({ "format": "godot" }))),
        [
            row("sheet", "Hero_Knight_1.sheet.png", "image/png"),
            row("tres", "Hero_Knight_1.tres", "text/plain; charset=utf-8"),
        ]
    );
    assert_eq!(
        keys(&plan(&still, json!({ "format": "godot" }))),
        ["sheet", "tres"]
    );
    assert_eq!(
        keys(&plan(&tiles, json!({ "format": "godot" }))),
        ["tileset", "tres"]
    );
    assert_eq!(
        listed(&plan(
            &tiles,
            json!({ "format": "tileset", "targets": ["tsj", "tsx", "tres", "unity"] })
        )),
        [
            row("tileset", "Hero_Knight_1.tileset.png", "image/png"),
            row("tsj", "Hero_Knight_1.tsj", "application/json"),
            row("tsx", "Hero_Knight_1.tsx", "application/xml; charset=utf-8"),
            row("tres", "Hero_Knight_1.tres", "text/plain; charset=utf-8"),
            row("unity", "Hero_Knight_1.unity.json", "application/json"),
        ]
    );
    assert_eq!(
        listed(&plan(&still, json!({ "format": "palette" }))),
        [row("gpl", "Hero_Knight_1.gpl", "text/plain; charset=utf-8")]
    );
    assert_eq!(
        listed(&plan(
            &still,
            json!({ "format": "palette", "palette": "pal" })
        )),
        [row("pal", "Hero_Knight_1.pal", "text/plain; charset=utf-8")]
    );
    let aseprite = &plan(&walk, json!({ "format": "aseprite", "scale": 4 }))[0];
    assert_eq!(
        (aseprite.key.as_str(), aseprite.name.as_str()),
        ("aseprite", "Hero_Knight_1.aseprite")
    );
    assert!(aseprite.unscaled);
    let project = &plan(&still, json!({ "format": "project" }))[0];
    assert_eq!(
        (project.key.as_str(), project.name.as_str()),
        ("json", "Hero_Knight_1.pixelator.json")
    );
    assert_eq!(project.content().unwrap(), ExportContent::Project);
}

#[test]
fn names_files_for_a_download_the_exports_folder_or_a_game_folder() {
    let doc = walk();
    assert_eq!(
        names(&plan(&doc, json!({ "format": "sheet", "tag": "walk" }))),
        ["Hero_Knight_1.sheet.png", "Hero_Knight_1.sheet.json"]
    );
    assert_eq!(
        names(&plan_named(
            &doc,
            json!({ "format": "png" }),
            naming(Some(ExportPlace::Exports), None)
        )),
        ["Hero_Knight_1-89abcdef-76543210.png"]
    );
    assert_eq!(
        names(&plan_named(
            &doc,
            json!({ "format": "sheet", "tag": "walk" }),
            naming(Some(ExportPlace::Exports), None)
        )),
        [
            "Hero_Knight_1-89abcdef-76543210-walk.sheet.png",
            "Hero_Knight_1-89abcdef-76543210-walk.sheet.json"
        ]
    );
    assert_eq!(
        names(&plan_named(
            &doc,
            json!({ "format": "png", "tag": "spin fast!" }),
            naming(Some(ExportPlace::Folder), None)
        )),
        ["Hero_Knight_1-spin_fast_.png"]
    );
    assert_eq!(
        names(&plan_named(
            &doc,
            json!({ "format": "unity", "tag": "walk" }),
            naming(Some(ExportPlace::Folder), Some("hero_v2"))
        )),
        ["hero_v2.sheet.png", "hero_v2.unity.json"]
    );
    assert_eq!(
        names(&plan_named(
            &doc,
            json!({ "format": "png" }),
            naming(Some(ExportPlace::Exports), Some("hero_v2"))
        )),
        ["hero_v2.png"]
    );
    let long = format!("{}end", "Long name ".repeat(9));
    assert_eq!(
        names(
            &plan_export(
                subject(&doc, &long),
                &request(json!({ "format": "png" })),
                &ExportNaming::default()
            )
            .unwrap()
        ),
        [format!("{}.png", "Long_name_".repeat(8))]
    );
}

#[test]
fn serves_one_file_per_route_key_named_and_described_as_in_its_full_export() {
    let (still, walk, tiles) = (still(), walk(), tiles());
    for (document, key) in [
        (&still, "png"),
        (&still, "json"),
        (&walk, "sheet"),
        (&walk, "sheet-json"),
        (&walk, "gif"),
        (&walk, "unity"),
        (&still, "gpl"),
        (&still, "hex"),
        (&still, "pal"),
        (&tiles, "tileset"),
        (&tiles, "tsj"),
        (&tiles, "tsx"),
        (&tiles, "tres"),
    ] {
        let file = export_file(
            subject(document, "Hero Knight #1"),
            serde_json::from_value(json!(key)).unwrap(),
            &ExportOptions::default(),
        )
        .unwrap();
        assert_eq!(file.key.as_str(), key);
        assert!(file.name.starts_with("Hero_Knight_1."), "{}", file.name);
    }
    let options = |value: Value| -> ExportOptions { serde_json::from_value(value).unwrap() };
    assert_match(
        &data(
            &export_file(
                subject(&walk, "Hero Knight #1"),
                ExportKey::Unity,
                &options(json!({ "tag": "walk" })),
            )
            .unwrap(),
        ),
        &json!({ "texture": "Hero_Knight_1.sheet.png", "textureWidth": 4 }),
    );
    assert_match(
        &data(
            &export_file(
                subject(&walk, "Hero Knight #1"),
                ExportKey::SheetJson,
                &options(json!({ "scale": 2 })),
            )
            .unwrap(),
        )["meta"],
        &json!({ "image": "Hero_Knight_1.sheet.png", "scale": "2" }),
    );
    assert_eq!(
        image(
            &export_file(
                subject(&walk, "Hero Knight #1"),
                ExportKey::Png,
                &options(json!({ "frameId": "walk_1" }))
            )
            .unwrap()
        )
        .rgba,
        composite(&walk, Some("walk_1")).unwrap()
    );
}

#[test]
fn gif_checks_scaled_dimensions_and_preserves_source_timing() {
    let doc = create(CreateDocumentInput {
        frames: Some(frames(&[("a", Some(10)), ("b", Some(35))])),
        tags: Some(tags(json!([{"name":"once","from":0,"to":1,"loop":false}]))),
        ..input(4096, 1)
    });
    let too_large = plan(&doc, json!({"format":"gif","scale":16}));
    let error = too_large[0].content().unwrap_err();
    assert_eq!(error.code, "RENDER_SIZE");
    assert_eq!(
        error.message,
        "Scaled GIF dimensions must be between 1 and 65535 pixels."
    );
    let valid = plan(&doc, json!({"format":"gif","scale":8,"tag":"once"}));
    let ExportContent::Gif(gif) = valid[0].content().unwrap() else {
        panic!("expected GIF")
    };
    assert!(!gif.looping);
    assert_eq!(
        (gif.frames[0].duration_ms, gif.frames[1].duration_ms),
        (10, 35)
    );
}

#[test]
fn picks_an_unused_gutter_when_all_preferred_colors_are_taken() {
    use pixelator_render::export_layout::{GUTTER_CANDIDATES, gutter_color_for};
    let palette = strings(&GUTTER_CANDIDATES);
    assert_eq!(gutter_color_for(&palette, Some("#ff00fe")), "#FF00FD");
}

#[test]
fn writes_unity_textures_at_1x_and_leaves_scale_out_of_their_links_only() {
    let walk = walk();
    let files = plan(
        &walk,
        json!({ "format": "unity", "tag": "walk", "scale": 4 }),
    );
    let (texture, manifest) = (&files[0], &files[1]);
    assert_eq!(
        (
            texture.key.as_str(),
            texture.unscaled,
            image(texture).scale,
            manifest.unscaled
        ),
        ("sheet", true, 1, false)
    );
    let link = ExportOptions {
        tag: Some("walk".into()),
        scale: Some(4),
        ..ExportOptions::default()
    };
    assert_eq!(
        texture.url(&link),
        "/api/assets/asset_0123456789abcdef/export?format=sheet&revisionId=rev_fedcba9876543210&assetName=Hero+Knight+%231&tag=walk"
    );
    assert_eq!(
        manifest.url(&link),
        "/api/assets/asset_0123456789abcdef/export?format=unity&revisionId=rev_fedcba9876543210&assetName=Hero+Knight+%231&tag=walk&scale=4"
    );
    let still = still();
    let single = &plan(&still, json!({ "format": "unity", "scale": 4 }))[0];
    assert_eq!(
        (
            single.key.as_str(),
            single.unscaled,
            image(single).scale,
            decode(single).width
        ),
        ("png", true, 1, 2)
    );
    assert_eq!(
        image(&plan(&still, json!({ "format": "png", "scale": 4 }))[0]).scale,
        4
    );
    // Links list the route's options in its order and leave out empty ones; 0 is a value.
    let options = ExportOptions {
        pixels_per_unit: Some(16),
        spacing: Some(0),
        extrude: Some(1),
        scale: Some(3),
        columns: Some(2),
        tag: None,
        frame_id: Some(String::new()),
    };
    assert_eq!(
        export_url(
            subject(&walk, "Hero Knight #1"),
            ExportKey::Tileset,
            false,
            &options
        ),
        "/api/assets/asset_0123456789abcdef/export?format=tileset&revisionId=rev_fedcba9876543210&assetName=Hero+Knight+%231&columns=2&scale=3&extrude=1&spacing=0&pixelsPerUnit=16"
    );
}

#[test]
fn points_tileset_descriptions_at_the_tileset_image_of_the_same_plan() {
    let tiles = tiles();
    for naming in [
        ExportNaming::default(),
        naming(Some(ExportPlace::Exports), None),
        naming(Some(ExportPlace::Folder), Some("meadow")),
    ] {
        let files = plan_named(
            &tiles,
            json!({ "format": "tileset", "targets": ["tsj", "tsx", "tres", "unity"], "extrude": 1, "spacing": 1 }),
            naming,
        );
        let (tileset, tsj, tsx, tres, unity) =
            (&files[0], &files[1], &files[2], &files[3], &files[4]);
        assert_match(
            &data(tsj),
            &json!({ "image": tileset.name, "margin": 1, "spacing": 3 }),
        );
        assert!(text(tsx).contains(&format!(r#"<image source="{}""#, tileset.name)));
        assert!(text(tres).contains(&format!(
            r#"[ext_resource type="Texture2D" path="{}" id="1_texture"]"#,
            tileset.name
        )));
        assert_match(
            &data(unity),
            &json!({ "texture": tileset.name, "textureWidth": image(tileset).width }),
        );
    }
    let tileset = image(
        &plan(
            &tiles,
            json!({ "format": "tileset", "extrude": 1, "spacing": 1 }),
        )[0],
    );
    assert_eq!(
        (tileset.width, tileset.height, tileset.scale, tileset.tiles),
        (2 * 2 + 3 + 2, 2 * 2 + 3 + 2, 1, Some(4))
    );
}

#[test]
fn checks_the_tile_grid_while_planning_and_frames_or_tags_when_rendering() {
    let (still, walk) = (still(), walk());
    assert_code(
        plan_export(
            subject(&still, "Hero Knight #1"),
            &request(json!({ "format": "tileset" })),
            &ExportNaming::default(),
        ),
        "NO_TILESET",
    );
    assert_code(
        export_file(
            subject(&walk, "Hero Knight #1"),
            ExportKey::Tsx,
            &ExportOptions::default(),
        ),
        "NO_TILESET",
    );
    let png = &plan(&still, json!({ "format": "png", "frameId": "missing" }))[0];
    assert_eq!(png.name, "Hero_Knight_1.png");
    assert_message(png.content(), "Unknown frame: missing.");
    let mut files = plan(&walk, json!({ "format": "sheet", "tag": "run" }));
    files.extend(plan(&walk, json!({ "format": "gif", "tag": "run" })));
    files.extend(plan(&walk, json!({ "format": "unity", "tag": "run" })));
    for file in &files {
        assert_code(file.content(), "UNKNOWN_TAG");
    }
    // A single frame needs no tag: its Unity export is the frame itself.
    let files = plan(&still, json!({ "format": "unity", "tag": "run" }));
    assert_eq!(files.len(), 2);
    assert!(matches!(files[0].content(), Ok(ExportContent::Image(_))));
    assert!(matches!(files[1].content(), Ok(ExportContent::Data(_))));
}

#[test]
fn enlarges_png_and_sheet_files_and_addresses_the_enlarged_sheet_in_its_json() {
    let doc = paint(
        &create(CreateDocumentInput {
            palette: Some(style_preset(PixelStyle::GameBoy).palette),
            frames: Some(frames(&[("a", None), ("b", None)])),
            ..input(2, 1)
        }),
        json!([{ "op": "rows", "layerId": "base", "frameId": "a", "x": 0, "y": 0, "rows": ["1."] }]),
    );
    let png = decode(&plan(&doc, json!({ "format": "png", "scale": 4 }))[0]);
    assert_eq!(
        (png.width, png.height, png.pixel(3, 3), png.pixel(4, 3)),
        (8, 4, [15, 56, 15, 255], [0, 0, 0, 0])
    );
    let files = plan(&doc, json!({ "format": "sheet", "scale": 3 }));
    let (sheet, json_file) = (&files[0], &files[1]);
    assert_eq!([decode(sheet).width, decode(sheet).height], [12, 3]);
    assert_match(
        &data(json_file),
        &json!({ "frames": [{ "frame": { "x": 0, "y": 0, "w": 6, "h": 3 } }, { "frame": { "x": 6, "y": 0, "w": 6, "h": 3 } }], "meta": { "size": { "w": 12, "h": 3 }, "scale": "3", "pivot": { "x": 3, "y": 1.5 } } }),
    );
    let walk = walk();
    let walking = decode(
        &plan(
            &walk,
            json!({ "format": "sheet", "tag": "walk", "scale": 3 }),
        )[0],
    );
    assert_eq!(
        (
            walking.width,
            walking.height,
            walking.pixel(2, 2),
            walking.pixel(3, 0),
            walking.pixel(11, 2)
        ),
        (12, 3, [0, 0, 0, 0], [0, 0, 255, 255], [255, 255, 255, 255])
    );
}

#[test]
fn describes_sheets_in_aseprite_array_format_and_as_unity_sprites_with_clips_per_tag() {
    let doc = walk();
    let hero = |request_json: Value, document: &PixelDocument| -> Vec<Value> {
        plan_export(
            subject(document, "Hero"),
            &request(request_json),
            &ExportNaming::default(),
        )
        .unwrap()
        .iter()
        .filter_map(|file| match file.content().unwrap() {
            ExportContent::Data(value) => Some(value),
            _ => None,
        })
        .collect()
    };
    let manifest = &hero(json!({ "format": "sheet" }), &doc)[0];
    let frames: Vec<Value> = manifest["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|frame| json!([frame["filename"], frame["frame"], frame["duration"]]))
        .collect();
    assert_json(
        &Value::Array(frames),
        &json!([["Hero idle", { "x": 0, "y": 0, "w": 2, "h": 1 }, 300], ["Hero walk_1", { "x": 2, "y": 0, "w": 2, "h": 1 }, 100], ["Hero walk_2", { "x": 4, "y": 0, "w": 2, "h": 1 }, 120]]),
    );
    assert_match(
        &manifest["meta"],
        &json!({ "image": "Hero.sheet.png", "size": { "w": 6, "h": 1 }, "frameTags": [{ "name": "idle", "from": 0, "to": 0, "direction": "forward" }, { "name": "walk", "from": 1, "to": 2, "direction": "pingpong" }], "pivot": { "x": 1, "y": 1 } }),
    );
    assert_json(
        &hero(json!({ "format": "sheet", "tag": "walk" }), &doc)[0]["meta"]["frameTags"],
        &json!([{ "name": "walk", "from": 0, "to": 1, "direction": "pingpong" }]),
    );
    let unity = &hero(json!({ "format": "unity", "columns": 1 }), &doc)[0];
    assert_match(
        unity,
        &json!({ "texture": "Hero.sheet.png", "textureWidth": 2, "textureHeight": 3, "textureImporter": { "spriteMode": "Multiple", "filterMode": "Point" }, "pivot": { "x": 0.5, "y": 0 } }),
    );
    let sprites: Vec<Value> = unity["sprites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|sprite| json!([sprite["name"], sprite["rect"]]))
        .collect();
    assert_json(
        &Value::Array(sprites),
        &json!([["Hero_idle", { "x": 0, "y": 2, "width": 2, "height": 1 }], ["Hero_walk_1", { "x": 0, "y": 1, "width": 2, "height": 1 }], ["Hero_walk_2", { "x": 0, "y": 0, "width": 2, "height": 1 }]]),
    );
    assert_json(
        &unity["clips"],
        &json!([
            { "name": "idle", "loop": true, "direction": "forward", "frames": [{ "sprite": "Hero_idle", "durationMs": 300 }] },
            { "name": "walk", "loop": true, "direction": "pingpong", "frames": [{ "sprite": "Hero_walk_1", "durationMs": 100 }, { "sprite": "Hero_walk_2", "durationMs": 120 }] },
        ]),
    );
    let untagged = PixelDocument {
        tags: vec![],
        ..doc.clone()
    };
    let clip_frames: Vec<Value> = doc.frames.iter().map(|frame| json!({ "sprite": format!("Hero_{}", frame.id), "durationMs": frame.duration_ms })).collect();
    assert_json(
        &hero(json!({ "format": "unity" }), &untagged)[0]["clips"],
        &json!([{ "name": "Hero", "loop": true, "direction": "forward", "frames": clip_frames }]),
    );
}

#[test]
fn normalizes_a_top_left_pixel_pivot_for_unity() {
    for (pivot, normalized) in [
        (Pivot { x: 4.0, y: 8.0 }, json!({ "x": 0.5, "y": 0 })),
        (Pivot { x: 2.0, y: 2.0 }, json!({ "x": 0.25, "y": 0.75 })),
    ] {
        let doc = create(CreateDocumentInput {
            palette: Some(palette()),
            pivot: Some(pivot),
            ..input(8, 8)
        });
        let files = plan_export(
            ExportSubject::new("asset_1", "Skeleton", "rev_2", &doc),
            &request(json!({ "format": "unity" })),
            &ExportNaming::default(),
        )
        .unwrap();
        assert_match(
            &data(&files[1]),
            &json!({
                "assetId": "asset_1", "revisionId": "rev_2", "name": "Skeleton", "width": 8, "height": 8,
                "pixelsPerUnit": 32, "pivot": normalized, "pivotCoordinateSystem": "normalized, bottom-left origin",
                "textureImporter": { "spriteMode": "Single", "filterMode": "Point", "textureCompression": "Uncompressed", "mipmapEnabled": false, "alphaIsTransparency": true },
            }),
        );
        assert_eq!(doc.pivot, pivot);
    }
}

#[test]
fn writes_the_requested_unity_pixels_per_unit_32_for_sprites_and_the_tile_width_for_tilesets_otherwise()
 {
    let ppu = |document: &PixelDocument, pixels_per_unit: Option<i64>| {
        let request = ExportRequest::new(
            ExportFormat::Unity,
            ExportOptions {
                pixels_per_unit,
                ..ExportOptions::default()
            },
        );
        data(
            &plan_export(
                subject(document, "Hero Knight #1"),
                &request,
                &ExportNaming::default(),
            )
            .unwrap()[1],
        )["pixelsPerUnit"]
            .clone()
    };
    let (still, walk, tiles) = (still(), walk(), tiles());
    assert_eq!(
        [
            ppu(&still, None),
            ppu(&still, Some(16)),
            ppu(&walk, None),
            ppu(&walk, Some(16)),
            ppu(&tiles, None),
            ppu(&tiles, Some(16))
        ],
        [32, 16, 32, 16, 2, 16]
    );
}

#[test]
fn writes_palette_files_under_the_asset_name() {
    let doc = create(CreateDocumentInput {
        palette: Some(style_preset(PixelStyle::GameBoy).palette),
        ..input(1, 1)
    });
    let file = |format: PaletteFormat| {
        let request = ExportRequest {
            palette: Some(format),
            ..ExportRequest::new(ExportFormat::Palette, ExportOptions::default())
        };
        text(&plan_export(subject(&doc, "Coin"), &request, &ExportNaming::default()).unwrap()[0])
    };
    assert_eq!(
        file(PaletteFormat::Gpl)
            .split('\n')
            .take(5)
            .collect::<Vec<_>>(),
        [
            "GIMP Palette",
            "Name: Coin",
            "Columns: 8",
            "#",
            " 15  56  15\t#0F380F"
        ]
    );
    assert_eq!(file(PaletteFormat::Hex), "0F380F\n306230\n8BAC0F\n9BBC0F\n");
    assert_eq!(
        file(PaletteFormat::Pal)
            .split("\r\n")
            .take(4)
            .collect::<Vec<_>>(),
        ["JASC-PAL", "0100", "4", "15 56 15"]
    );
}

#[test]
fn describes_a_sheet_as_godot_sprite_frames_with_one_animation_per_tag() {
    let doc = create(CreateDocumentInput {
        palette: Some(palette()),
        frames: Some(frames(&[
            ("a", Some(120)),
            ("b", Some(80)),
            ("c", Some(1000)),
        ])),
        ..input(4, 2)
    });
    let text = |document: &PixelDocument, options: Value| {
        let mut request = json!({ "format": "godot", "scale": 4 });
        request
            .as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        let files = plan(document, request);
        assert_eq!((image(&files[0]).scale, files[0].unscaled), (1, true));
        match files[1].content().unwrap() {
            ExportContent::Text(text) => text,
            other => panic!("no text: {other:?}"),
        }
    };
    // Each animation as its name, loop flag, and the region index and duration of every frame.
    let animations = |text: &str| {
        let list = text.split_once("animations = ").unwrap().1;
        list.split("\"frames\": ")
            .skip(1)
            .map(|animation| {
                let field = |name: &str| {
                    let rest = animation.split_once(&format!("\"{name}\": ")).unwrap().1;
                    rest.split(['\n', ',']).next().unwrap().to_string()
                };
                let frames: Vec<String> = animation
                    .split("\"duration\": ")
                    .skip(1)
                    .map(|frame| {
                        let duration = frame.split(',').next().unwrap();
                        let region = frame.split_once("AtlasTexture_").unwrap().1;
                        format!("{}:{duration}", region.split('"').next().unwrap())
                    })
                    .collect();
                format!(
                    "{} {} {} {}",
                    field("name"),
                    field("loop"),
                    field("speed"),
                    frames.join(" ")
                )
            })
            .collect::<Vec<_>>()
    };

    let untagged = text(&doc, json!({ "columns": 2 }));
    assert!(untagged.starts_with("[gd_resource type=\"SpriteFrames\" load_steps=5 format=3]\n\n[ext_resource type=\"Texture2D\" path=\"Hero_Knight_1.sheet.png\" id=\"1_texture\"]\n"), "{untagged}");
    for region in ["0, 0, 4, 2", "4, 0, 4, 2", "0, 2, 4, 2"] {
        assert!(
            untagged.contains(&format!("region = Rect2({region})")),
            "{region}"
        );
    }
    assert_eq!(
        animations(&untagged),
        ["&\"default\" true 10.0 0:1.2 1:0.8 2:10.0"]
    );

    let tagged = paint(
        &doc,
        json!([{ "op": "set_tags", "tags": [
            { "name": "walk \"fast\"", "from": 0, "to": 1 },
            { "name": "swing", "from": 0, "to": 2, "direction": "pingpong" },
            { "name": "fall", "from": 1, "to": 2, "direction": "reverse", "loop": false },
        ] }]),
    );
    assert_eq!(
        animations(&text(&tagged, json!({}))),
        [
            "&\"walk \\\"fast\\\"\" true 10.0 0:1.2 1:0.8",
            "&\"swing\" true 10.0 0:1.2 1:0.8 2:10.0 1:0.8",
            "&\"fall\" false 10.0 2:10.0 1:0.8",
        ]
    );
    // One tag: its frames are the whole sheet, so its regions start at 0.
    assert_eq!(
        animations(&text(&tagged, json!({ "tag": "fall" }))),
        ["&\"fall\" false 10.0 1:10.0 0:0.8"]
    );
}
