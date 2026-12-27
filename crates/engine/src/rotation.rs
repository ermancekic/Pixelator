//! Turning pixel art by any angle without new colors. Each pixel of the result reads one point of the source, which is
//! first refined nine times with Scale3x, so slanted edges come out as clean steps. `web/core/engine/rotation.ts` does the
//! same; both count in whole numbers, so that they always pick the same pixel.
use crate::document::opaque_area;
use crate::types::Rect;

/// Sine and cosine are counted in steps of 1/65536, positions in sixteenths of a pixel.
const UNIT: f64 = 65_536.0;
const PARTS: i64 = 16;
/// How often the source is refined threefold, and the size of a pixel after that.
const LEVELS: u32 = 2;
const FINE: i64 = 9;

/// The pixels of one area of a raster; around it nothing shows.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub pixels: &'a [u8],
    /// Width of the whole raster.
    pub width: i64,
    pub area: Rect,
}

impl Source<'_> {
    fn pixel(&self, x: i64, y: i64) -> u8 {
        if self.area.contains(x, y) {
            self.pixels[(y * self.width + x) as usize]
        } else {
            0
        }
    }

    /// A pixel of the source after refining it level times.
    fn refined(&self, level: u32, x: i64, y: i64) -> u8 {
        if level == 0 {
            return self.pixel(x, y);
        }
        let (cx, cy) = (x.div_euclid(3), y.div_euclid(3));
        let at = |dx: i64, dy: i64| self.refined(level - 1, cx + dx, cy + dy);
        let own = at(0, 0);
        let (column, row) = (x.rem_euclid(3) - 1, y.rem_euclid(3) - 1);
        if column == 0 && row == 0 {
            return own;
        }
        let (top, left, right, bottom) = (at(0, -1), at(-1, 0), at(1, 0), at(0, 1));
        if top == bottom || left == right {
            return own;
        }
        let side = |dx: i64| if dx < 0 { left } else { right };
        let end = |dy: i64| if dy < 0 { top } else { bottom };
        if column != 0 && row != 0 {
            // A corner takes the color of the two neighbors it touches when they agree.
            return if side(column) == end(row) {
                side(column)
            } else {
                own
            };
        }
        // The middle of an edge follows the corner beside it, unless the corner behind that has the own color.
        let edge = if row == 0 { side(column) } else { end(row) };
        let follows = [-1, 1].into_iter().any(|step| {
            let (near, far) = if row == 0 {
                (end(step), at(column, -step))
            } else {
                (side(step), at(-step, row))
            };
            near == edge && far != own
        });
        if follows { edge } else { own }
    }
}

/// A turn around a pivot, which it can also carry to another place.
#[derive(Clone, Copy, Debug)]
pub struct Rotation {
    sin: i64,
    cos: i64,
    pivot: (i64, i64),
    /// Whole pixels, so that a part which does not turn keeps its pixels.
    shift: (i64, i64),
}

impl Rotation {
    /// Clockwise degrees around a point in canvas pixels; x + 0.5 is the middle of pixel x.
    pub fn new(degrees: f64, pivot: (f64, f64), shift: (i64, i64)) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        // Halves go up, like Math.round in the editor; f64::round takes negative ones down.
        let parts = |value: f64| (value * PARTS as f64 + 0.5).floor() as i64;
        Self {
            sin: (sin * UNIT).round() as i64,
            cos: (cos * UNIT).round() as i64,
            pivot: (parts(pivot.0), parts(pivot.1)),
            shift,
        }
    }

    /// Every opaque pixel of the turned source with its position, row by row.
    pub fn draw(&self, source: &Source) -> Vec<(i64, i64, u8)> {
        // A limb is small and its layer mostly empty. Around the drawn pixels nothing shows either way.
        let Some(area) = opaque_area(source.pixels, source.width, source.area) else {
            return Vec::new();
        };
        let source = Source { area, ..*source };
        let Rect {
            x,
            y,
            width,
            height,
        } = area;
        let (px, py) = self.pivot;
        let corners = [
            (x, y),
            (x + width, y),
            (x, y + height),
            (x + width, y + height),
        ]
        .map(|(corner_x, corner_y)| {
            let (dx, dy) = (corner_x * PARTS - px, corner_y * PARTS - py);
            (
                px * UNIT as i64 + self.cos * dx - self.sin * dy,
                py * UNIT as i64 + self.sin * dx + self.cos * dy,
            )
        });
        let pixel = PARTS * UNIT as i64;
        let first = |values: [i64; 4]| values.into_iter().min().unwrap_or(0).div_euclid(pixel);
        let last = |values: [i64; 4]| values.into_iter().max().unwrap_or(0).div_euclid(pixel);
        let (columns, rows) = (
            corners.map(|corner| corner.0),
            corners.map(|corner| corner.1),
        );
        let mut out = Vec::new();
        for to_y in first(rows)..=last(rows) {
            for to_x in first(columns)..=last(columns) {
                // The middle of the pixel, turned back.
                let dx = to_x * PARTS + PARTS / 2 - px;
                let dy = to_y * PARTS + PARTS / 2 - py;
                let from_x = px * UNIT as i64 + self.cos * dx + self.sin * dy;
                let from_y = py * UNIT as i64 - self.sin * dx + self.cos * dy;
                let value = source.refined(
                    LEVELS,
                    (from_x * FINE).div_euclid(pixel),
                    (from_y * FINE).div_euclid(pixel),
                );
                if value != 0 {
                    out.push((to_x + self.shift.0, to_y + self.shift.1, value));
                }
            }
        }
        out
    }
}
