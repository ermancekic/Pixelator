//! Pure drawing helpers the operations share: dither patterns, dithered gradients and curves. The editor keeps a
//! TypeScript copy in web/core/paint.ts that computes the same pixels.
use serde::{Deserialize, Serialize};

/// A dither pattern aligned to the canvas: the primary color where it applies, the secondary color (or nothing)
/// elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pattern {
    #[serde(rename = "solid")]
    Solid,
    #[serde(rename = "checker")]
    Checker,
    #[serde(rename = "bayer-12")]
    Bayer12,
    #[serde(rename = "bayer-25")]
    Bayer25,
    #[serde(rename = "bayer-75")]
    Bayer75,
    #[serde(rename = "lines-h")]
    LinesH,
    #[serde(rename = "lines-v")]
    LinesV,
    #[serde(rename = "diagonal")]
    Diagonal,
}

/// Ordered 4×4 Bayer thresholds 0..15.
pub const BAYER: [[i64; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

fn bayer(x: i64, y: i64) -> i64 {
    BAYER[(y & 3) as usize][(x & 3) as usize]
}

/// Whether the pattern paints the primary color at a canvas position.
pub fn pattern_at(pattern: Pattern, x: i64, y: i64) -> bool {
    match pattern {
        Pattern::Solid => true,
        Pattern::Checker => (x + y) % 2 == 0,
        Pattern::Bayer12 => bayer(x, y) < 2,
        Pattern::Bayer25 => bayer(x, y) < 4,
        Pattern::Bayer75 => bayer(x, y) < 12,
        Pattern::LinesH => y % 2 == 0,
        Pattern::LinesV => x % 2 == 0,
        Pattern::Diagonal => (x + y) % 4 == 0,
    }
}

/// Where a gradient runs: down goes from the top edge to the bottom edge, and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Down,
    Up,
    Right,
    Left,
}

/// The position of a color in a gradient of `count` colors over `length` pixels, at `position` (0-based). Without
/// dithering every pixel takes the nearest color, which gives even bands; with it, a 4×4 Bayer threshold at the
/// canvas position (x, y) mixes neighboring colors. Integer arithmetic, so both engines agree exactly.
pub fn gradient_step(
    position: i64,
    length: i64,
    count: i64,
    dither: bool,
    x: i64,
    y: i64,
) -> usize {
    if length <= 1 || count <= 1 {
        return 0;
    }
    let span = length - 1;
    let scaled = position * (count - 1);
    let index = scaled / span;
    let rest = scaled - index * span;
    let next = if dither {
        rest * 16 > bayer(x, y) * span
    } else {
        rest * 2 >= span
    };
    (index + i64::from(next)).min(count - 1) as usize
}

/// A Bresenham line from (x1, y1) to (x2, y2), both end points included.
pub fn line_points(mut x1: i64, mut y1: i64, x2: i64, y2: i64) -> Vec<(i64, i64)> {
    let dx = (x2 - x1).abs();
    let dy = -(y2 - y1).abs();
    let sx = if x1 < x2 { 1 } else { -1 };
    let sy = if y1 < y2 { 1 } else { -1 };
    let mut error = dx + dy;
    let mut out = Vec::new();
    loop {
        out.push((x1, y1));
        if x1 == x2 && y1 == y2 {
            return out;
        }
        let twice = 2 * error;
        if twice >= dy {
            error += dy;
            x1 += sx;
        }
        if twice <= dx {
            error += dx;
            y1 += sy;
        }
    }
}

/// A 1 px quadratic (three points) or cubic (four points) Bézier curve from the first to the last point; the middle
/// points pull the curve without lying on it. The path is connected and pixel-perfect: no L-shaped corners.
pub fn curve_points(points: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let length: i64 = points
        .windows(2)
        .map(|pair| {
            (pair[1].0 - pair[0].0)
                .abs()
                .max((pair[1].1 - pair[0].1).abs())
        })
        .sum();
    let steps = (length * 4).max(1);
    let at = |t: f64| -> (i64, i64) {
        let u = 1.0 - t;
        let (x, y) = if points.len() == 3 {
            let [a, b, c] = [points[0], points[1], points[2]];
            (
                u * u * a.0 as f64 + 2.0 * u * t * b.0 as f64 + t * t * c.0 as f64,
                u * u * a.1 as f64 + 2.0 * u * t * b.1 as f64 + t * t * c.1 as f64,
            )
        } else {
            let [a, b, c, d] = [points[0], points[1], points[2], points[3]];
            (
                u * u * u * a.0 as f64
                    + 3.0 * u * u * t * b.0 as f64
                    + 3.0 * u * t * t * c.0 as f64
                    + t * t * t * d.0 as f64,
                u * u * u * a.1 as f64
                    + 3.0 * u * u * t * b.1 as f64
                    + 3.0 * u * t * t * c.1 as f64
                    + t * t * t * d.1 as f64,
            )
        };
        ((x + 0.5).floor() as i64, (y + 0.5).floor() as i64)
    };
    let mut path: Vec<(i64, i64)> = Vec::new();
    for step in 0..=steps {
        let point = at(step as f64 / steps as f64);
        let Some(&last) = path.last() else {
            path.push(point);
            continue;
        };
        if last == point {
            continue;
        }
        // Samples are about a pixel apart; a line bridges the rare larger jump so the path stays connected.
        path.extend(
            line_points(last.0, last.1, point.0, point.1)
                .into_iter()
                .skip(1),
        );
    }
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(path.len());
    for point in path {
        if let [.., a, b] = out[..] {
            // b is an L-shaped corner when a and the next point touch diagonally around it.
            if (a.0 == b.0 || a.1 == b.1)
                && (b.0 == point.0 || b.1 == point.1)
                && (a.0 - point.0).abs() == 1
                && (a.1 - point.1).abs() == 1
            {
                out.pop();
            }
        }
        out.push(point);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_steps_cover_every_color_in_order() {
        let steps: Vec<usize> = (0..8)
            .map(|position| gradient_step(position, 8, 4, false, 0, 0))
            .collect();
        assert_eq!(steps, vec![0, 0, 1, 1, 2, 2, 3, 3]);
        assert_eq!(gradient_step(7, 8, 4, true, 3, 3), 3);
        assert_eq!(gradient_step(0, 8, 4, true, 3, 3), 0);
    }

    #[test]
    fn curves_start_and_end_on_their_end_points_without_corners() {
        let points = curve_points(&[(0, 0), (8, 0), (8, 8)]);
        assert_eq!(points.first(), Some(&(0, 0)));
        assert_eq!(points.last(), Some(&(8, 8)));
        for pair in points.windows(2) {
            assert!((pair[0].0 - pair[1].0).abs() <= 1 && (pair[0].1 - pair[1].1).abs() <= 1);
        }
        for triple in points.windows(3) {
            let [a, b, c] = [triple[0], triple[1], triple[2]];
            let corner = (a.0 == b.0 || a.1 == b.1)
                && (b.0 == c.0 || b.1 == c.1)
                && (a.0 - c.0).abs() == 1
                && (a.1 - c.1).abs() == 1;
            assert!(!corner, "L corner at {b:?}");
        }
    }
}
