//! Changing the palette, its color names and its ramps.
use super::Edit;
use crate::color::nearest_color;
use crate::errors::{AppError, AppResult, require};
use crate::operations::{PaletteNameEntry, Remap};
use crate::raster_text::MAX_COLORS;
use crate::rules::{MAX_COLOR_NAME, fail, text_length};
use crate::types::ColorRamp;
use crate::validate::{INVALID_PIXELS, check, palette_info_issue, palette_issue};

/// Names and ramps that still fit a palette of the given length; None when nothing is left.
fn fit_palette_info(
    names: Option<Vec<String>>,
    ramps: Option<Vec<ColorRamp>>,
    palette_len: usize,
) -> (Option<Vec<String>>, Option<Vec<ColorRamp>>) {
    let fitted = names.map(|names| {
        (0..palette_len)
            .map(|index| {
                if index == 0 {
                    String::new()
                } else {
                    names.get(index).cloned().unwrap_or_default()
                }
            })
            .collect::<Vec<_>>()
    });
    let kept = ramps.map(|ramps| {
        ramps
            .into_iter()
            .map(|ramp| ColorRamp {
                name: ramp.name,
                indices: ramp
                    .indices
                    .into_iter()
                    .filter(|&index| index < palette_len as i64)
                    .collect(),
            })
            .filter(|ramp| ramp.indices.len() >= 2)
            .collect::<Vec<_>>()
    });
    (
        fitted.filter(|names| names.iter().any(|name| !name.is_empty())),
        kept.filter(|ramps| !ramps.is_empty()),
    )
}

impl Edit<'_> {
    pub(super) fn palette(
        &mut self,
        colors: &[String],
        remap: Option<Remap>,
        max_colors: Option<i64>,
        names: Option<&[Option<String>]>,
        ramps: Option<&[ColorRamp]>,
    ) -> AppResult<()> {
        require(
            self.full_scope && self.scope.allow_palette_changes == Some(true),
            "PALETTE_CHANGE_FORBIDDEN",
            || "Palette changes require full scope and allowPaletteChanges.".to_string(),
        )?;
        require(!self.doc.palette_locked, "PALETTE_LOCKED", || {
            "This asset palette is locked.".to_string()
        })?;
        // maxColors raises or lowers the color budget; the new palette must fit it.
        let max_colors = max_colors.unwrap_or(self.doc.max_colors);
        require(
            (1..=MAX_COLORS).contains(&max_colors),
            "INVALID_COLOR_LIMIT",
            || format!("maxColors must be an integer in 1..{MAX_COLORS}."),
        )?;
        check(palette_issue(colors, max_colors))?;
        // index keeps every pixel's index; nearest moves each color to the closest color of the new palette.
        let nearest = remap == Some(Remap::Nearest);
        let mapping: Vec<usize> = self
            .doc
            .palette
            .iter()
            .enumerate()
            .map(|(index, hex)| {
                if !nearest || index == 0 {
                    index
                } else {
                    nearest_color(hex, colors)
                }
            })
            .collect();
        // Whether a pixel of each index keeps its color, which a locked layer requires.
        let kept: Vec<bool> = self
            .doc
            .palette
            .iter()
            .zip(&mapping)
            .map(|(hex, &mapped)| {
                colors
                    .get(mapped)
                    .is_some_and(|color| color.eq_ignore_ascii_case(hex))
            })
            .collect();
        for layer in self.doc.layers.iter().filter(|layer| layer.locked) {
            for frame in &self.doc.frames {
                for &index in frame.raster(&layer.id) {
                    match kept.get(index as usize) {
                        Some(true) => {}
                        Some(false) => {
                            return fail(
                                "LAYER_LOCKED",
                                format!("Palette would change locked layer {}.", layer.id),
                            );
                        }
                        None => return fail("INVALID_PIXELS", INVALID_PIXELS),
                    }
                }
            }
        }
        if nearest {
            let rasters = self.doc.frames.iter_mut();
            for pixel in rasters.flat_map(|frame| frame.cels.values_mut()).flatten() {
                let mapped = mapping
                    .get(*pixel as usize)
                    .ok_or_else(|| AppError::new("INVALID_PIXELS", INVALID_PIXELS))?;
                *pixel = *mapped as u8;
            }
        }
        // Roles belong to palette slots: an index-preserving change keeps them, a remapped palette starts without them.
        let names_fit = names.is_none_or(|names| {
            names.len() <= colors.len()
                && names
                    .iter()
                    .flatten()
                    .all(|text| text_length(text) <= MAX_COLOR_NAME)
        });
        require(names_fit, "INVALID_PALETTE_NAMES", || {
            format!(
                "names runs parallel to colors, with texts of at most {MAX_COLOR_NAME} characters or null."
            )
        })?;
        check(palette_info_issue(None, ramps, colors.len()))?;
        let names = match names {
            Some(names) => Some(
                names
                    .iter()
                    .map(|text| text.clone().unwrap_or_default())
                    .collect(),
            ),
            None if nearest => None,
            None => self.doc.palette_names.clone(),
        };
        let ramps = match ramps {
            Some(ramps) => Some(ramps.to_vec()),
            None if nearest => None,
            None => self.doc.ramps.clone(),
        };
        self.doc.palette = colors.to_vec();
        self.doc.max_colors = max_colors;
        (self.doc.palette_names, self.doc.ramps) = fit_palette_info(names, ramps, colors.len());
        Ok(())
    }

    pub(super) fn palette_names(
        &mut self,
        names: Option<&[PaletteNameEntry]>,
        ramps: Option<&[ColorRamp]>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        require(
            names.is_some() || ramps.is_some(),
            "INVALID_PALETTE_NAMES",
            || "palette_names needs names or ramps.".to_string(),
        )?;
        let palette_len = self.doc.palette.len();
        let mut list = self
            .doc
            .palette_names
            .clone()
            .unwrap_or_else(|| vec![String::new(); palette_len]);
        for entry in names.unwrap_or_default() {
            let valid = entry.index >= 1
                && entry.index < palette_len as i64
                && entry
                    .name
                    .as_deref()
                    .is_none_or(|text| text_length(text) <= MAX_COLOR_NAME);
            require(valid, "INVALID_PALETTE_NAMES", || {
                format!(
                    "Each name needs an opaque palette index below {palette_len} and a text of at most {MAX_COLOR_NAME} characters or null."
                )
            })?;
            let index = entry.index as usize;
            list[index] = entry.name.clone().unwrap_or_default();
        }
        let ramps = ramps.map(<[ColorRamp]>::to_vec).or(self.doc.ramps.clone());
        check(palette_info_issue(
            Some(&list),
            ramps.as_deref(),
            palette_len,
        ))?;
        (self.doc.palette_names, self.doc.ramps) = fit_palette_info(Some(list), ramps, palette_len);
        Ok(())
    }
}
