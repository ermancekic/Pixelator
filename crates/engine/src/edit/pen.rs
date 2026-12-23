//! Where a batch may write, and the pen that every drawing operation sets pixels with.
use crate::document::blank_raster;
use crate::errors::{AppResult, require};
use crate::operations::Paint;
use crate::paint::{Pattern, line_points, pattern_at};
use crate::rules::fail;
use crate::types::{EditScope, PixelDocument, Rect};

/// The pixels a batch may change: inside the scope rectangle and, with a mask, its "#" cells; everywhere without one.
pub(super) struct WriteArea {
    pub(super) rect: Option<Rect>,
    mask: Option<Vec<bool>>,
}

impl WriteArea {
    pub(super) fn new(scope: &EditScope, canvas: Rect) -> AppResult<Self> {
        if let Some(rect) = scope.rect {
            check_rect(rect, canvas, "Rectangle")?;
        }
        let mask = match &scope.mask {
            None => None,
            Some(rows) => {
                let fits = scope.rect.is_some_and(|rect| {
                    rows.len() as i64 == rect.height
                        && rows.iter().all(|row| {
                            row.len() as i64 == rect.width
                                && row.bytes().all(|b| b == b'.' || b == b'#')
                        })
                });
                require(fits, "INVALID_SCOPE", || {
                    "mask needs rect and one row of # (writable) and . (protected) per rect row."
                        .to_string()
                })?;
                let cells = rows.iter().flat_map(|row| row.bytes());
                Some(cells.map(|b| b == b'#').collect())
            }
        };
        Ok(Self {
            rect: scope.rect,
            mask,
        })
    }

    pub(super) fn writable(&self, x: i64, y: i64) -> bool {
        let Some(rect) = self.rect else { return true };
        rect.contains(x, y)
            && self
                .mask
                .as_ref()
                .is_none_or(|mask| mask[((y - rect.y) * rect.width + x - rect.x) as usize])
    }
}

pub(super) fn check_rect(rect: Rect, canvas: Rect, what: &str) -> AppResult<Rect> {
    require(rect.within(canvas), "INVALID_RECT", || {
        format!(
            "{what} (x {}, y {}, {}×{}) must have positive integer dimensions inside the {}×{} canvas.",
            rect.x, rect.y, rect.width, rect.height, canvas.width, canvas.height
        )
    })?;
    Ok(rect)
}

/// The canvas and one canvas size beyond each edge: as far as clipped geometry may extend.
pub(super) fn reach(canvas: Rect) -> Rect {
    let Rect { width, height, .. } = canvas;
    Rect::new(-width, -height, 3 * width, 3 * height)
}

pub(super) fn check_clip_point(canvas: Rect, x: i64, y: i64) -> AppResult<()> {
    require(reach(canvas).contains(x, y), "OUT_OF_BOUNDS", || {
        format!(
            "With clip, points may lie at most one canvas size beyond the {}×{} canvas.",
            canvas.width, canvas.height
        )
    })
}

/// A palette index of a request.
pub(super) fn color(value: i64, palette_len: usize) -> AppResult<u8> {
    match u8::try_from(value) {
        Ok(index) if usize::from(index) < palette_len => Ok(index),
        _ => fail(
            "INVALID_COLOR",
            format!(
                "Color {value} must be an existing palette index (0..{}).",
                palette_len - 1
            ),
        ),
    }
}

/// A checked color to paint with: the primary color where the pattern applies, elsewhere the secondary color or nothing.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub(super) color: u8,
    secondary: Option<u8>,
    pub(super) pattern: Pattern,
}

impl Ink {
    pub(super) fn new(paint: &Paint, doc: &PixelDocument) -> AppResult<Self> {
        let palette_len = doc.palette.len();
        Ok(Self {
            color: color(paint.color, palette_len)?,
            secondary: paint
                .secondary
                .map(|value| color(value, palette_len))
                .transpose()?,
            pattern: paint.pattern.unwrap_or(Pattern::Solid),
        })
    }

    pub(super) fn solid(color: u8) -> Self {
        Self {
            color,
            secondary: None,
            pattern: Pattern::Solid,
        }
    }

    fn at(&self, x: i64, y: i64) -> Option<u8> {
        if pattern_at(self.pattern, x, y) {
            Some(self.color)
        } else {
            self.secondary
        }
    }
}

/// One raster being drawn on, with the rules every write follows.
pub(super) struct Pen<'a> {
    pixels: &'a mut [u8],
    canvas: Rect,
    area: &'a WriteArea,
    /// Drop opaque pixels beyond the canvas and count them, instead of failing.
    clip: bool,
    clipped: &'a mut i64,
    /// One bit per position across the 3×3 canvases reachable with clip, allocated on the first loss.
    clipped_positions: Vec<u8>,
}

impl<'a> Pen<'a> {
    pub(super) fn new(
        pixels: &'a mut [u8],
        canvas: Rect,
        area: &'a WriteArea,
        clip: bool,
        clipped: &'a mut i64,
    ) -> Self {
        Self {
            pixels,
            canvas,
            area,
            clip,
            clipped,
            clipped_positions: Vec::new(),
        }
    }

    pub(super) fn inside(&self, x: i64, y: i64) -> bool {
        self.canvas.contains(x, y)
    }

    pub(super) fn writable(&self, x: i64, y: i64) -> bool {
        self.area.writable(x, y)
    }

    /// Position of a pixel inside the canvas.
    fn at(&self, x: i64, y: i64) -> usize {
        (y * self.canvas.width + x) as usize
    }

    pub(super) fn get(&self, x: i64, y: i64) -> u8 {
        self.pixels[self.at(x, y)]
    }

    pub(super) fn write(&mut self, x: i64, y: i64, value: u8) -> AppResult<()> {
        if !self.inside(x, y) {
            return self.write_outside(x, y, value);
        }
        let index = self.at(x, y);
        if self.pixels[index] == value {
            return Ok(());
        }
        require(self.writable(x, y), "SCOPE_VIOLATION", || {
            format!("Operation changes the pixel at ({x}, {y}) outside the edit rectangle or mask.")
        })?;
        self.pixels[index] = value;
        Ok(())
    }

    /// The same clipping limit applies to explicit points and destinations computed by moves and stamps.
    fn write_outside(&mut self, x: i64, y: i64, value: u8) -> AppResult<()> {
        let Rect { width, height, .. } = self.canvas;
        if self.clip {
            check_clip_point(self.canvas, x, y)?;
        }
        if value == 0 {
            return Ok(());
        }
        require(self.clip, "OUT_OF_BOUNDS", || {
            format!(
                "Operation would clip an opaque pixel at ({x}, {y}); the canvas is {width}×{height}."
            )
        })?;
        if self.clipped_positions.is_empty() {
            self.clipped_positions = blank_raster(((9 * width * height) as usize).div_ceil(8))?;
        }
        let bit = ((y + height) * 3 * width + x + width) as usize;
        let byte = &mut self.clipped_positions[bit / 8];
        let mask = 1 << (bit % 8);
        if *byte & mask == 0 {
            *byte |= mask;
            *self.clipped += 1;
        }
        Ok(())
    }

    /// Paints one pixel with an ink; a pattern gap without a secondary color stays as it is.
    pub(super) fn paint(&mut self, x: i64, y: i64, ink: &Ink) -> AppResult<()> {
        match ink.at(x, y) {
            Some(value) => self.write(x, y, value),
            None => Ok(()),
        }
    }

    /// A Bresenham line, both end points included. With clip the caller has checked the end points.
    pub(super) fn line(
        &mut self,
        (x1, y1): (i64, i64),
        (x2, y2): (i64, i64),
        ink: &Ink,
    ) -> AppResult<()> {
        require(
            self.clip || (self.inside(x1, y1) && self.inside(x2, y2)),
            "OUT_OF_BOUNDS",
            || "Line endpoints must be inside the canvas.".to_string(),
        )?;
        for (x, y) in line_points(x1, y1, x2, y2) {
            self.paint(x, y, ink)?;
        }
        Ok(())
    }
}
