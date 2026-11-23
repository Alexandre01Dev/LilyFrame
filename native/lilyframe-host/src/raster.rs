//! Polygons filled to straight-alpha RGBA as the C# host's LilySvg fills them (five samples down each pixel row, exact
//! spans across, non-zero winding): the scrollbar's arrows, and any glyph a host draws as a shape.

const SUB_ROWS: usize = 5;

/// Pixels a polygon is filled into.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    coverage: Vec<f32>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, rgba: vec![0; width * height * 4], coverage: vec![0.0; width] }
    }

    /// Fills the closed polygon `points` (pixel space) in `rgba`, source over.
    pub fn fill(&mut self, contours: &[Vec<(f32, f32)>], rgba: u32) {
        let alpha = (rgba & 0xFF) as f64 / 255.0;
        if alpha <= 0.0 || contours.is_empty() {
            return;
        }
        let (mut top, mut bottom) = (f32::MAX, f32::MIN);
        for c in contours {
            for &(_, y) in c {
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
        let first = (top.floor() as i64).max(0) as usize;
        let last = (bottom.ceil() as i64).min(self.height as i64 - 1);
        if last < 0 {
            return;
        }
        let (r, g, b) = ((rgba >> 24) as f64, ((rgba >> 16) & 0xFF) as f64, ((rgba >> 8) & 0xFF) as f64);
        let mut crossings: Vec<(f32, i32)> = Vec::with_capacity(64);
        for row in first..=last as usize {
            self.coverage.fill(0.0);
            for sub in 0..SUB_ROWS {
                let y = row as f32 + (sub as f32 + 0.5) / SUB_ROWS as f32;
                crossings.clear();
                for c in contours {
                    for i in 0..c.len() {
                        let (ax, ay) = c[i];
                        let (cx, cy) = c[(i + 1) % c.len()];
                        let direction = if ay <= y && cy > y {
                            1
                        } else if cy <= y && ay > y {
                            -1
                        } else {
                            0
                        };
                        if direction != 0 {
                            crossings.push((ax + (cx - ax) * (y - ay) / (cy - ay), direction));
                        }
                    }
                }
                if crossings.len() < 2 {
                    continue;
                }
                crossings.sort_by(|p, q| p.0.total_cmp(&q.0));
                let mut winding = 0;
                for i in 0..crossings.len() - 1 {
                    winding += crossings[i].1;
                    if winding != 0 {
                        self.span(crossings[i].0, crossings[i + 1].0);
                    }
                }
            }
            for x in 0..self.width {
                let coverage = self.coverage[x].min(1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let source = alpha * coverage as f64;
                let at = (row * self.width + x) * 4;
                let below = self.rgba[at + 3] as f64 / 255.0;
                let result = source + below * (1.0 - source);
                if result <= 0.0 {
                    continue;
                }
                let mix = |c: f64, old: u8| ((c * source + old as f64 * below * (1.0 - source)) / result).round_ties_even() as u8;
                self.rgba[at] = mix(r, self.rgba[at]);
                self.rgba[at + 1] = mix(g, self.rgba[at + 1]);
                self.rgba[at + 2] = mix(b, self.rgba[at + 2]);
                self.rgba[at + 3] = (result * 255.0).round_ties_even() as u8;
            }
        }
    }

    fn span(&mut self, x0: f32, x1: f32) {
        let w = self.width as f32;
        let (x0, x1) = (x0.clamp(0.0, w), x1.clamp(0.0, w));
        if x1 <= x0 {
            return;
        }
        let share = 1.0 / SUB_ROWS as f32;
        let (a, b) = (x0 as usize, x1 as usize);
        if a == b {
            self.coverage[a.min(self.width - 1)] += (x1 - x0) * share;
            return;
        }
        self.coverage[a] += (a as f32 + 1.0 - x0) * share;
        for x in a + 1..b {
            self.coverage[x] += share;
        }
        if b < self.width {
            self.coverage[b] += (x1 - b as f32) * share;
        }
    }
}

/// A white polygon over a `w`×`h` canvas whose view box is `view_w`×`view_h`, contained and centred as LilySvg does.
pub fn polygon(points: &[(f32, f32)], view_w: f32, view_h: f32, w: usize, h: usize) -> Vec<u8> {
    let scale = (w as f32 / view_w).min(h as f32 / view_h);
    let (dx, dy) = ((w as f32 - view_w * scale) / 2.0, (h as f32 - view_h * scale) / 2.0);
    let contour: Vec<(f32, f32)> = points.iter().map(|&(x, y)| (x * scale + dx, y * scale + dy)).collect();
    let mut canvas = Canvas::new(w, h);
    canvas.fill(&[contour], 0xFFFFFFFF);
    canvas.rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_covers_its_pixels() {
        let rgba = polygon(&[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)], 4.0, 4.0, 4, 4);
        let alpha = |x: usize, y: usize| rgba[(y * 4 + x) * 4 + 3];
        assert_eq!(alpha(1, 1), 255);
        assert_eq!(alpha(2, 2), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(3, 3), 0);
    }

    #[test]
    fn half_pixels_are_half_covered() {
        let rgba = polygon(&[(0.5, 0.0), (2.0, 0.0), (2.0, 2.0), (0.5, 2.0)], 2.0, 2.0, 2, 2);
        assert_eq!(rgba[3], 128);
        assert_eq!(rgba[7], 255);
    }
}
