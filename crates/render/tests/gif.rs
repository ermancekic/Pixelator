//! Port of tests/gif.test.ts.
mod common;

use common::*;
use pixelator_engine::types::PixelDocument;
use pixelator_render::export_encode::encode_export;
use pixelator_render::export_plan::{
    ExportContent, ExportFormat, ExportNaming, ExportOptions, ExportRequest, ExportSubject,
    GifContent, plan_export,
};
use pixelator_render::gif::{GifFrame, encode_gif};
use serde_json::json;

struct DecodedFrame {
    indices: Vec<u32>,
    delay_cs: u16,
    transparent_index: i32,
    disposal: u8,
}

struct DecodedGif {
    width: u16,
    height: u16,
    palette: Vec<String>,
    frames: Vec<DecodedFrame>,
    looping: bool,
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// Minimal independent GIF reader for the subset the encoder writes.
fn decode_gif(bytes: &[u8]) -> DecodedGif {
    assert_eq!(&bytes[..6], b"GIF89a");
    let width = u16_at(bytes, 6);
    let height = u16_at(bytes, 8);
    let packed = bytes[10];
    let table_size = 2usize << (packed & 7);
    let mut at = 13;
    let palette = (0..table_size)
        .map(|i| {
            format!(
                "#{:02X}{:02X}{:02X}",
                bytes[at + i * 3],
                bytes[at + i * 3 + 1],
                bytes[at + i * 3 + 2]
            )
        })
        .collect();
    at += table_size * 3;
    let mut frames = Vec::new();
    let mut looping = false;
    let (mut delay_cs, mut transparent_index, mut disposal) = (0, -1, 0);
    while bytes[at] != 0x3b {
        if bytes[at] == 0x21 {
            let label = bytes[at + 1];
            at += 2;
            if label == 0xf9 {
                disposal = (bytes[at + 1] >> 2) & 7;
                delay_cs = u16_at(bytes, at + 2);
                transparent_index = if bytes[at + 1] & 1 != 0 {
                    bytes[at + 4] as i32
                } else {
                    -1
                };
            }
            if label == 0xff && &bytes[at + 1..at + 12] == b"NETSCAPE2.0" {
                looping = true;
            }
            while bytes[at] != 0 {
                at += bytes[at] as usize + 1;
            }
            at += 1;
            continue;
        }
        assert_eq!(bytes[at], 0x2c);
        assert_eq!(
            [u16_at(bytes, at + 5), u16_at(bytes, at + 7)],
            [width, height]
        );
        let min_code_size = bytes[at + 10] as u32;
        at += 11;
        let mut data = Vec::new();
        while bytes[at] != 0 {
            data.extend_from_slice(&bytes[at + 1..at + 1 + bytes[at] as usize]);
            at += bytes[at] as usize + 1;
        }
        at += 1;
        let clear = 1u32 << min_code_size;
        let end = clear + 1;
        let mut output: Vec<u32> = Vec::new();
        let mut size = min_code_size + 1;
        let mut table: Vec<Vec<u32>> = Vec::new();
        let mut previous: Option<Vec<u32>> = None;
        let mut bit = 0usize;
        let reset = |table: &mut Vec<Vec<u32>>, size: &mut u32, previous: &mut Option<Vec<u32>>| {
            *table = (0..=end).map(|i| vec![i]).collect();
            *size = min_code_size + 1;
            *previous = None;
        };
        reset(&mut table, &mut size, &mut previous);
        loop {
            let mut code = 0u32;
            for i in 0..size {
                code |= ((data.get(bit >> 3).copied().unwrap_or(0) as u32 >> (bit & 7)) & 1) << i;
                bit += 1;
            }
            if code == clear {
                reset(&mut table, &mut size, &mut previous);
                continue;
            }
            if code == end {
                break;
            }
            let entry: Vec<u32> = if (code as usize) < table.len() {
                table[code as usize].clone()
            } else {
                let previous = previous.as_ref().expect("a previous entry");
                let mut entry = previous.clone();
                entry.push(previous[0]);
                entry
            };
            output.extend_from_slice(&entry);
            if let Some(previous) = &previous {
                let mut grown = previous.clone();
                grown.push(entry[0]);
                table.push(grown);
            }
            previous = Some(entry);
            if table.len() == 1 << size && size < 12 {
                size += 1;
            }
        }
        frames.push(DecodedFrame {
            indices: output,
            delay_cs,
            transparent_index,
            disposal,
        });
    }
    DecodedGif {
        width,
        height,
        palette,
        frames,
        looping,
    }
}

/// The frames a GIF export plans, which the export window plays as its preview.
fn timeline<'a>(
    document: &'a PixelDocument,
    tag: Option<&str>,
    scale: Option<i64>,
) -> GifContent<'a> {
    let request = ExportRequest::new(
        ExportFormat::Gif,
        ExportOptions {
            tag: tag.map(String::from),
            scale,
            ..ExportOptions::default()
        },
    );
    let files = plan_export(
        ExportSubject::new("asset_1", "Coin", "rev_1", document),
        &request,
        &ExportNaming::default(),
    )
    .unwrap();
    match files[0].content().unwrap() {
        ExportContent::Gif(content) => content,
        other => panic!("{} is no GIF", other.kind()),
    }
}

/// The GIF file itself, encoded as the server writes it.
fn gif_file(
    document: &PixelDocument,
    tag: Option<&str>,
    scale: Option<i64>,
) -> pixelator_engine::errors::AppResult<Vec<u8>> {
    let request = ExportRequest::new(
        ExportFormat::Gif,
        ExportOptions {
            tag: tag.map(String::from),
            scale,
            ..ExportOptions::default()
        },
    );
    let files = plan_export(
        ExportSubject::new("asset_1", "Coin", "rev_1", document),
        &request,
        &ExportNaming::default(),
    )?;
    encode_export(&files[0].content()?)
}

fn to_u32(values: &[u8]) -> Vec<u32> {
    values.iter().map(|value| *value as u32).collect()
}

#[test]
fn round_trips_indices_through_lzw_including_long_runs_that_grow_and_reset_the_code_table() {
    let mut palette = vec!["#00000000".to_string()];
    palette.extend((0..32).map(|i| format!("#{:02x}2040", i * 7 + 16)));
    // The same pseudo-random sequence as the TypeScript test, which computes it with doubles.
    let mut seed = 7.0f64;
    let noise: Vec<u8> = (0..120 * 90)
        .map(|_| {
            seed = (seed * 1103515245.0 + 12345.0) % 2147483648.0;
            (seed % 33.0) as u8
        })
        .collect();
    let runs: Vec<u8> = (0..64 * 64).map(|i| ((i / 97) % 3) as u8).collect();
    let decoded_noise = decode_gif(
        &encode_gif(
            120,
            90,
            &palette,
            &[GifFrame {
                indices: &noise,
                delay_cs: 5,
            }],
            false,
        )
        .unwrap(),
    );
    assert_eq!(decoded_noise.frames[0].indices, to_u32(&noise));
    assert!(!decoded_noise.looping);
    assert_eq!(decoded_noise.palette[1..3], palette[1..3]);
    let three = strings(&["#00000000", "#FF0000", "#00FF00"]);
    assert_eq!(
        decode_gif(
            &encode_gif(
                64,
                64,
                &three,
                &[GifFrame {
                    indices: &runs,
                    delay_cs: 2
                }],
                true
            )
            .unwrap()
        )
        .frames[0]
            .indices,
        to_u32(&runs)
    );
    let two = strings(&["#00000000", "#FF0000"]);
    assert_eq!(
        decode_gif(
            &encode_gif(
                1,
                1,
                &two,
                &[GifFrame {
                    indices: &[1],
                    delay_cs: 2
                }],
                true
            )
            .unwrap()
        )
        .frames[0]
            .indices,
        [1]
    );
}

#[test]
fn exports_frames_with_durations_transparency_scale_and_the_tag_direction() {
    let doc = create(pixelator_engine::types::CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#FF0000", "#0000FF"])),
        frames: Some(frames(&[
            ("a", Some(120)),
            ("b", Some(15)),
            ("c", Some(300)),
        ])),
        tags: Some(tags(json!([
            { "name": "bounce", "from": 0, "to": 2, "direction": "pingpong", "loop": false },
            { "name": "back", "from": 1, "to": 2, "direction": "reverse" },
        ]))),
        ..input(2, 1)
    });
    let doc = apply(
        &doc,
        json!([
            { "op": "rows", "layerId": "base", "frameId": "a", "x": 0, "y": 0, "rows": ["1."] },
            { "op": "rows", "layerId": "base", "frameId": "b", "x": 0, "y": 0, "rows": [".2"] },
            { "op": "rows", "layerId": "base", "frameId": "c", "x": 0, "y": 0, "rows": ["12"] },
        ]),
        &scope(&["base"]),
    );
    let all = decode_gif(&gif_file(&doc, None, None).unwrap());
    assert_eq!((all.width, all.height, all.looping), (2, 1, true));
    let summary: Vec<(Vec<u32>, u16, i32, u8)> = all
        .frames
        .iter()
        .map(|frame| {
            (
                frame.indices.clone(),
                frame.delay_cs,
                frame.transparent_index,
                frame.disposal,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (vec![1, 0], 12, 0, 2),
            (vec![0, 2], 2, 0, 2),
            (vec![1, 2], 30, 0, 2)
        ]
    );
    assert_eq!(all.palette[..3], ["#000000", "#FF0000", "#0000FF"]);
    let bounce_timeline = timeline(&doc, Some("bounce"), None);
    assert!(!bounce_timeline.looping);
    let played: Vec<(&str, i64)> = bounce_timeline
        .frames
        .iter()
        .map(|frame| (frame.frame_id.as_str(), frame.duration_ms))
        .collect();
    assert_eq!(played, [("a", 120), ("b", 15), ("c", 300), ("b", 15)]);
    let bounce = decode_gif(&gif_file(&doc, Some("bounce"), None).unwrap());
    assert!(!bounce.looping);
    assert_eq!(
        bounce
            .frames
            .iter()
            .map(|frame| frame.indices.clone())
            .collect::<Vec<_>>(),
        [vec![1, 0], vec![0, 2], vec![1, 2], vec![0, 2]]
    );
    assert_eq!(
        decode_gif(&gif_file(&doc, Some("back"), None).unwrap())
            .frames
            .iter()
            .map(|frame| frame.delay_cs)
            .collect::<Vec<_>>(),
        [30, 2]
    );
    let scaled = decode_gif(&gif_file(&doc, None, Some(2)).unwrap());
    assert_eq!([scaled.width, scaled.height], [4, 2]);
    assert_eq!(scaled.frames[0].indices, [1, 1, 0, 0, 1, 1, 0, 0]);
    assert_code(gif_file(&doc, None, Some(17)), "RENDER_SIZE");
    assert_code(gif_file(&doc, Some("walk"), None), "UNKNOWN_TAG");
}
