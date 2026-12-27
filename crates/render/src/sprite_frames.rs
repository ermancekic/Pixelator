//! Godot's description of a sprite sheet: a SpriteFrames resource for an AnimatedSprite2D.
use pixelator_engine::types::{AnimationTag, PixelDocument, TagDirection};

use crate::export_layout::{SheetLayout, playback};
use crate::export_plan::exported_tags;
use crate::tileset_formats::godot_string;

/// Frames per second of every animation. Godot stores how long a frame shows as a multiple of 1 / speed, so with 10 a
/// frame of 120 ms reads 1.2.
const SPEED: f64 = 10.0;

/// Godot 4 SpriteFrames resource (.tres): one animation per tag in its playback order, or "default" with every frame
/// when the asset has no tags. The texture path is relative, which Godot resolves next to the .tres file.
pub fn godot_sprite_frames(doc: &PixelDocument, image: &str, layout: &SheetLayout) -> String {
    let frame_ids: Vec<&str> = layout
        .cells
        .iter()
        .map(|cell| cell.frame_id.as_str())
        .collect();
    let tags = if doc.tags.is_empty() {
        vec![AnimationTag {
            name: "default".into(),
            from: 0,
            to: frame_ids.len() as i64 - 1,
            direction: TagDirection::Forward,
            looping: true,
        }]
    } else {
        exported_tags(doc, &frame_ids)
    };
    let regions = layout.cells.iter().enumerate().map(|(index, cell)| {
        format!(
            "[sub_resource type=\"AtlasTexture\" id=\"AtlasTexture_{index}\"]\natlas = ExtResource(\"1_texture\")\nregion = Rect2({}, {}, {}, {})\n",
            cell.x, cell.y, cell.width, cell.height
        )
    });
    let animations = tags.iter().map(|tag| {
        let order = playback((tag.from..=tag.to).collect(), tag.direction);
        let frames: Vec<String> = order
            .into_iter()
            .map(|index| {
                let duration = layout.cells[index as usize].duration_ms as f64 * SPEED / 1000.0;
                format!("{{\n\"duration\": {duration:?},\n\"texture\": SubResource(\"AtlasTexture_{index}\")\n}}")
            })
            .collect();
        format!(
            "{{\n\"frames\": [{}],\n\"loop\": {},\n\"name\": &{},\n\"speed\": {SPEED:?}\n}}",
            frames.join(", "),
            tag.looping,
            godot_string(&tag.name)
        )
    });
    format!(
        "[gd_resource type=\"SpriteFrames\" load_steps={} format=3]\n\n[ext_resource type=\"Texture2D\" path={} id=\"1_texture\"]\n\n{}\n[resource]\nanimations = [{}]\n",
        layout.cells.len() + 2,
        godot_string(image),
        regions.collect::<Vec<_>>().join("\n"),
        animations.collect::<Vec<_>>().join(", ")
    )
}
