//! Drawing pixels, shapes, fills, gradients and outlines on one raster.
use std::borrow::Cow;

use super::pen::{Ink, color, reach};
use super::{Edit, Target};
use crate::document::composite_indices;
use crate::errors::{AppResult, require};
use crate::operations::{Fill, Gradient, Outline, Paint, Reference, Rows, RowsMode, Shape};
use crate::paint::{Direction, Pattern, curve_points, gradient_step};
use crate::raster_text::row_index;
use crate::rules::{
    CURVE_POINTS, CURVE_POINTS_ERROR, DARKEN_ERROR, DARKEN_STEPS, GRADIENT_COLORS,
    GRADIENT_COLORS_ERROR, POLYGON_POINTS, coordinate, fail,
};
use crate::types::{ColorRamp, Rect, RowEncoding};

/// The eight neighbors of a pixel: sides first (top, left, right, bottom), then corners.
const NEIGHBORS: [(i64, i64); 8] = [
    (0, -1),
    (-1, 0),
    (1, 0),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// The color `steps` shades darker than `index` along the first ramp that holds it, at most its darkest color.
fn ramp_shade(ramps: &[ColorRamp], index: u8, steps: i64) -> Option<u8> {
    ramps.iter().find_map(|ramp| {
        let at = ramp
            .indices
            .iter()
            .position(|&entry| entry == i64::from(index))?;
        Some(ramp.indices[(at as i64 - steps).max(0) as usize] as u8)
    })
}

/// Where a fill from start reaches, as one flag per canvas cell: the 4-connected pixels of the start's index, or without
/// contiguous every pixel of that index, inside area and where writable allows. The start itself must be allowed.
fn fill_region(
    indices: &[u8],
    width: i64,
    area: Rect,
    start: (i64, i64),
    contiguous: bool,
    writable: impl Fn(i64, i64) -> bool,
) -> Vec<bool> {
    let at = |x: i64, y: i64| (y * width + x) as usize;
    let from = indices[at(start.0, start.1)];
    let reaches =
        |x: i64, y: i64| area.contains(x, y) && indices[at(x, y)] == from && writable(x, y);
    let mut region = vec![false; indices.len()];
    if !contiguous {
        for (x, y) in area.points() {
            region[at(x, y)] = reaches(x, y);
        }
        return region;
    }
    region[at(start.0, start.1)] = true;
    let mut open = vec![start];
    while let Some((x, y)) = open.pop() {
        for (dx, dy) in &NEIGHBORS[..4] {
            let (x, y) = (x + dx, y + dy);
            if reaches(x, y) && !region[at(x, y)] {
                region[at(x, y)] = true;
                open.push((x, y));
            }
        }
    }
    region
}

impl Edit<'_> {
    pub(super) fn points(&mut self, target: &Target, points: &[[i64; 3]]) -> AppResult<()> {
        require(!points.is_empty(), "INVALID_POINTS", || {
            "Pixel batches must contain at least one point.".to_string()
        })?;
        let palette_len = self.doc.palette.len();
        let mut pen = self.pen(target);
        for &[x, y, value] in points {
            pen.write(coordinate(x)?, coordinate(y)?, color(value, palette_len)?)?;
        }
        Ok(())
    }

    pub(super) fn patch(&mut self, target: &Target, area: Rect, pixels: &[i64]) -> AppResult<()> {
        let Rect { width, height, .. } = self.shape_rect(target, area, "Rectangle")?;
        let count = width * height;
        require(pixels.len() as i64 == count, "INVALID_PATCH", || {
            format!(
                "Patch needs {width}×{height} = {count} pixels, got {}.",
                pixels.len()
            )
        })?;
        let palette_len = self.doc.palette.len();
        let mut pen = self.pen(target);
        for ((x, y), &value) in area.points().zip(pixels) {
            pen.write(x, y, color(value, palette_len)?)?;
        }
        Ok(())
    }

    pub(super) fn rows(&mut self, target: &Target, operation: &Rows) -> AppResult<()> {
        let encoding = operation.encoding.unwrap_or(RowEncoding::Char);
        let step = if encoding == RowEncoding::Hex { 2 } else { 1 };
        // The editor counts text in UTF-16 units, so rows are measured and cut the same way.
        let rows: Vec<Vec<u16>> = operation
            .rows
            .iter()
            .map(|row| row.encode_utf16().collect())
            .collect();
        require(
            rows.first().is_some_and(|row| !row.is_empty()),
            "INVALID_ROWS",
            || "Rows must be non-empty strings of equal length.".to_string(),
        )?;
        let length = rows[0].len();
        if let Some(uneven) = rows.iter().position(|row| row.len() != length) {
            return fail(
                "INVALID_ROWS",
                format!(
                    "Rows must be strings of equal length: row {uneven} has {} characters, row 0 has {length}.",
                    rows[uneven].len()
                ),
            );
        }
        require(length.is_multiple_of(step), "INVALID_ROWS", || {
            format!("Hex rows need two characters per pixel; row 0 has {length}.")
        })?;
        let area = Rect::new(
            operation.x,
            operation.y,
            (length / step) as i64,
            rows.len() as i64,
        );
        let area = self.shape_rect(target, area, "The rows block")?;
        let over = operation.mode == Some(RowsMode::Over);
        let palette_len = self.doc.palette.len();
        let mut pen = self.pen(target);
        for (row_number, row) in rows.iter().enumerate() {
            for (column, symbol) in row.chunks(step).enumerate() {
                let Some(value) = row_index(symbol, encoding) else {
                    let hint = match encoding {
                        RowEncoding::Hex => {
                            "Use .. or 00 for transparent and 01-ff for palette indices 1-255."
                        }
                        RowEncoding::Char => {
                            "Use . for transparent and 1-9, a-w for palette indices 1-32; higher indices need encoding hex."
                        }
                    };
                    let symbol = String::from_utf16_lossy(symbol);
                    return fail(
                        "INVALID_ROWS",
                        format!(
                            "Unknown row symbol \"{symbol}\" in row {row_number}, column {column}. {hint}"
                        ),
                    );
                };
                if over && value == 0 {
                    continue;
                }
                pen.write(
                    area.x + column as i64,
                    area.y + row_number as i64,
                    color(value.into(), palette_len)?,
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn line(
        &mut self,
        target: &Target,
        from: (i64, i64),
        to: (i64, i64),
        value: i64,
    ) -> AppResult<()> {
        let from = self.clip_point(target, from.0, from.1)?;
        let to = self.clip_point(target, to.0, to.1)?;
        let value = color(value, self.doc.palette.len())?;
        self.pen(target).line(from, to, &Ink::solid(value))
    }

    pub(super) fn rect(&mut self, target: &Target, shape: &Shape) -> AppResult<()> {
        let Rect { width, height, .. } = shape.area;
        let filled = shape.filled.unwrap_or(true);
        self.shape(target, shape, |x, y| {
            filled || x == 0 || y == 0 || x == width - 1 || y == height - 1
        })
    }

    pub(super) fn ellipse(&mut self, target: &Target, shape: &Shape) -> AppResult<()> {
        // The editor computes in floating point, so large ellipses only round alike when this does too.
        let (w, h) = (shape.area.width as f64, shape.area.height as f64);
        let inside = move |x: i64, y: i64| {
            let dx = 2.0 * x as f64 + 1.0 - w;
            let dy = 2.0 * y as f64 + 1.0 - h;
            dx * dx * h * h + dy * dy * w * w <= w * w * h * h
        };
        let filled = shape.filled.unwrap_or(true);
        self.shape(target, shape, |x, y| {
            inside(x, y)
                && (filled
                    || !inside(x - 1, y)
                    || !inside(x + 1, y)
                    || !inside(x, y - 1)
                    || !inside(x, y + 1))
        })
    }

    pub(super) fn polygon(
        &mut self,
        target: &Target,
        points: &[[i64; 2]],
        paint: &Paint,
        filled: bool,
    ) -> AppResult<()> {
        let ink = Ink::new(paint, &self.doc)?;
        require(
            POLYGON_POINTS.contains(&points.len()),
            "INVALID_POINTS",
            || "Polygons need 3..128 vertices.".to_string(),
        )?;
        let canvas = self.doc.canvas();
        let vertices = points
            .iter()
            .map(|&[x, y]| {
                let (x, y) = self.clip_point(target, x, y)?;
                require(
                    target.clip || canvas.contains(x, y),
                    "OUT_OF_BOUNDS",
                    || "Polygon vertices must be inside the canvas.".to_string(),
                )?;
                Ok((x, y))
            })
            .collect::<AppResult<Vec<_>>>()?;
        // Each edge runs from the previous vertex to this one, starting with the closing edge.
        let previous = vertices.iter().cycle().skip(vertices.len() - 1);
        let edges: Vec<_> = previous.copied().zip(vertices.iter().copied()).collect();
        let mut pen = self.pen(target);
        if filled {
            let (left, right) = bounds(vertices.iter().map(|vertex| vertex.0));
            let (top, bottom) = bounds(vertices.iter().map(|vertex| vertex.1));
            for (x, y) in Rect::new(left, top, right - left + 1, bottom - top + 1).points() {
                // Even-odd rule at pixel centers, in floating point like the editor.
                let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                let crossings = edges.iter().filter(|(previous, vertex)| {
                    let (xi, yi) = (vertex.0 as f64, vertex.1 as f64);
                    let (xj, yj) = (previous.0 as f64, previous.1 as f64);
                    (yi > cy) != (yj > cy) && cx < (xj - xi) * (cy - yi) / (yj - yi) + xi
                });
                if crossings.count() % 2 == 1 {
                    pen.paint(x, y, &ink)?;
                }
            }
        }
        for (i, &vertex) in vertices.iter().enumerate() {
            pen.line(vertex, vertices[(i + 1) % vertices.len()], &ink)?;
        }
        Ok(())
    }

    /// A 1 px quadratic or cubic Bézier curve; its control points may lie off the canvas, its pixels may not unless
    /// clipped.
    pub(super) fn curve(
        &mut self,
        target: &Target,
        points: &[[i64; 2]],
        value: i64,
    ) -> AppResult<()> {
        let value = color(value, self.doc.palette.len())?;
        require(
            CURVE_POINTS.contains(&points.len()),
            "INVALID_POINTS",
            || CURVE_POINTS_ERROR.to_string(),
        )?;
        let canvas = self.doc.canvas();
        let points = points
            .iter()
            .map(|&[x, y]| {
                let (x, y) = (coordinate(x)?, coordinate(y)?);
                require(reach(canvas).contains(x, y), "OUT_OF_BOUNDS", || {
                    format!(
                        "Curve points may lie at most one canvas size beyond the {}×{} canvas.",
                        canvas.width, canvas.height
                    )
                })?;
                Ok((x, y))
            })
            .collect::<AppResult<Vec<_>>>()?;
        let mut pen = self.pen(target);
        for (x, y) in curve_points(&points) {
            pen.write(x, y, value)?;
        }
        Ok(())
    }

    /// Colors from start to end across a box, in even bands or mixed by an ordered dither aligned to the canvas.
    pub(super) fn gradient(&mut self, target: &Target, gradient: &Gradient) -> AppResult<()> {
        let area = self.shape_rect(target, gradient.area, "The gradient box")?;
        require(
            GRADIENT_COLORS.contains(&gradient.colors.len()),
            "INVALID_COLORS",
            || GRADIENT_COLORS_ERROR.to_string(),
        )?;
        let palette_len = self.doc.palette.len();
        let colors = gradient
            .colors
            .iter()
            .map(|&value| color(value, palette_len))
            .collect::<AppResult<Vec<u8>>>()?;
        let count = colors.len() as i64;
        let direction = gradient.direction.unwrap_or(Direction::Down);
        let dither = gradient.dither.unwrap_or(true);
        let only_opaque = gradient.preserve_transparency == Some(true);
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            if only_opaque && !(pen.inside(x, y) && pen.get(x, y) != 0) {
                continue;
            }
            let (position, length) = match direction {
                Direction::Down => (y - area.y, area.height),
                Direction::Up => (area.y + area.height - 1 - y, area.height),
                Direction::Right => (x - area.x, area.width),
                Direction::Left => (area.x + area.width - 1 - x, area.width),
            };
            let step = gradient_step(position, length, count, dither, x, y);
            pen.write(x, y, colors[step])?;
        }
        Ok(())
    }

    pub(super) fn fill(&mut self, target: &Target, fill: &Fill) -> AppResult<()> {
        let ink = Ink::new(&fill.paint, &self.doc)?;
        let (x, y) = (coordinate(fill.x)?, coordinate(fill.y)?);
        let canvas = self.doc.canvas();
        require(canvas.contains(x, y), "OUT_OF_BOUNDS", || {
            "Fill start must be inside the canvas.".to_string()
        })?;
        require(self.area.writable(x, y), "SCOPE_VIOLATION", || {
            "Fill start must be inside the edit rectangle or mask.".to_string()
        })?;
        let at = |x: i64, y: i64| (y * canvas.width + x) as usize;
        let composite = fill.reference == Some(Reference::Composite);
        let source = self.reference(target, fill.reference);
        // A plain fill of a region with its own color changes nothing; a pattern still mixes in its gaps.
        if source[at(x, y)] == ink.color && !composite && ink.pattern == Pattern::Solid {
            return Ok(());
        }
        let area = self.area.rect.unwrap_or(canvas);
        let region = fill_region(
            &source,
            canvas.width,
            area,
            (x, y),
            fill.contiguous.unwrap_or(true),
            |x, y| self.area.writable(x, y),
        );
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            if region[at(x, y)] {
                pen.paint(x, y, &ink)?;
            }
        }
        Ok(())
    }

    pub(super) fn replace(
        &mut self,
        target: &Target,
        from: i64,
        to: i64,
        rect: Option<Rect>,
    ) -> AppResult<()> {
        let palette_len = self.doc.palette.len();
        let (from, to) = (color(from, palette_len)?, color(to, palette_len)?);
        let area = self.area_or_canvas(rect.or(self.area.rect))?;
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            if pen.get(x, y) == from && pen.writable(x, y) {
                pen.write(x, y, to)?;
            }
        }
        Ok(())
    }

    /// The outline grows around the reference shape and stays inside the rect, edit rectangle and mask.
    pub(super) fn outline(&mut self, target: &Target, outline: &Outline) -> AppResult<()> {
        let darken = outline.darken;
        require(
            outline.color.is_some() || darken.is_some(),
            "INVALID_OPERATION",
            || {
                "Outline needs color, or darken to shade each outline pixel from the ramp of its neighbor.".to_string()
            },
        )?;
        let value = outline
            .color
            .map(|value| color(value, self.doc.palette.len()))
            .transpose()?;
        require(value != Some(0), "INVALID_COLOR", || {
            "Outline must use an opaque color.".to_string()
        })?;
        require(
            darken.is_none_or(|steps| DARKEN_STEPS.contains(&steps)),
            "INVALID_OPERATION",
            || DARKEN_ERROR.to_string(),
        )?;
        let ramps = self.doc.ramps.clone().unwrap_or_default();
        let source = self.reference(target, outline.reference).into_owned();
        let area = self.area_or_canvas(outline.rect)?;
        let corners = outline.corners.unwrap_or(true);
        let width = self.doc.width;
        let at = |x: i64, y: i64| (y * width + x) as usize;
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            if source[at(x, y)] != 0 || pen.get(x, y) != 0 || !pen.writable(x, y) {
                continue;
            }
            // Sides before corners, so a darkened outline takes the color it touches most directly.
            let neighbor = NEIGHBORS[..if corners { 8 } else { 4 }]
                .iter()
                .map(|(dx, dy)| (x + dx, y + dy))
                .filter(|&(x, y)| pen.inside(x, y))
                .map(|(x, y)| source[at(x, y)])
                .find(|&index| index != 0);
            let Some(neighbor) = neighbor else { continue };
            let shade = match darken {
                None => value,
                Some(steps) => ramp_shade(&ramps, neighbor, steps).or(value),
            };
            let Some(shade) = shade else {
                return fail(
                    "NO_RAMP",
                    format!(
                        "Palette index {neighbor} is in no ramp; add it to a ramp with palette_names or pass color as a fallback."
                    ),
                );
            };
            pen.write(x, y, shade)?;
        }
        Ok(())
    }

    /// Paints the pixels of a shape's box that selected picks; it sees positions relative to the box.
    fn shape(
        &mut self,
        target: &Target,
        shape: &Shape,
        selected: impl Fn(i64, i64) -> bool,
    ) -> AppResult<()> {
        let area = self.shape_rect(target, shape.area, "Rectangle")?;
        let ink = Ink::new(&shape.paint, &self.doc)?;
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            if selected(x - area.x, y - area.y) {
                pen.paint(x, y, &ink)?;
            }
        }
        Ok(())
    }

    /// The pixels a fill or an outline looks at.
    fn reference(&self, target: &Target, reference: Option<Reference>) -> Cow<'_, [u8]> {
        if reference == Some(Reference::Composite) {
            Cow::Owned(composite_indices(&self.doc, &self.doc.frames[target.frame]))
        } else {
            Cow::Borrowed(self.pixels(target))
        }
    }
}

/// The smallest and the largest of some values.
fn bounds(values: impl Iterator<Item = i64> + Clone) -> (i64, i64) {
    (values.clone().min().unwrap_or(0), values.max().unwrap_or(0))
}
