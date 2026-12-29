//! Local visual change detection: a 96 x 54 brightness picture with an edge map, compared in 48 tiles of 12 x 9 pixels.
//! It runs on this computer without a model call. A blinking cursor or an unchanged frame stays quiet; a popup, a page
//! that loaded, a panel that opened or a window that switched is a change.
use crate::screen::Canvas;

pub const CV_W: usize = 96;
pub const CV_H: usize = 54;
pub const TILE_COLS: usize = 8;
pub const TILE_ROWS: usize = 6;
pub const TOTAL_TILES: usize = TILE_COLS * TILE_ROWS;

/// A small brightness and edge picture of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Window handle, or 0 for the whole screen. A different handle means the window switched.
    pub window: isize,
    /// 96 x 54 Rec.601 brightness values.
    pub luma: Vec<u8>,
    /// 96 x 54 gradient strengths.
    pub edges: Vec<u8>,
}

/// How much two frames differ.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Delta {
    /// Mean absolute brightness difference over the whole frame, from 0 to 255.
    pub global_mad: f32,
    /// Mean absolute edge difference over the whole frame.
    pub edge_mad: f32,
    /// How many of the 48 tiles changed clearly.
    pub changed_tiles: usize,
    /// The largest brightness change in one tile.
    pub max_tile_mad: f32,
    /// The two frames came from different windows.
    pub window_switched: bool,
}

impl Delta {
    /// Whether this is a real change in what the window shows, not cursor blink or compression noise.
    pub fn is_visual_change(&self) -> bool {
        self.window_switched || self.changed_tiles >= 2 || self.global_mad >= 3.2 || self.edge_mad >= 4.0 || self.max_tile_mad >= 14.0
    }

    /// Whether an animation or a load has finished: nothing moved since the last look.
    pub fn is_settled(&self) -> bool {
        !self.window_switched && self.changed_tiles == 0 && self.global_mad < 1.8 && self.edge_mad < 2.2
    }

    /// One short line for a trace, telling whether the screen changed and whether it settled.
    pub fn summary_tag(&self) -> String {
        if self.is_visual_change() {
            format!(
                "[CV: screen changed ({}/{} tiles{}, {})]",
                self.changed_tiles,
                TOTAL_TILES,
                if self.window_switched { ", window switched" } else { "" },
                if self.is_settled() { "settled" } else { "updating" },
            )
        } else {
            "[CV: no visual screen change]".to_string()
        }
    }
}

impl Frame {
    /// Builds a frame from a 96 x 54 BGRA buffer, or from any size that is scaled down to it.
    pub fn from_bgra(window: isize, pixels: &[u8], width: usize, height: usize) -> Result<Frame, String> {
        if width == 0 || height == 0 {
            return Err("There is nothing to compare.".into());
        }
        let needed = width * height * 4;
        if pixels.len() < needed {
            return Err(format!("The picture is too small for its size: {} < {needed}", pixels.len()));
        }
        let mut luma = vec![0u8; CV_W * CV_H];
        for y in 0..CV_H {
            let sy = (y * height) / CV_H;
            for x in 0..CV_W {
                let sx = (x * width) / CV_W;
                let i = (sy * width + sx) * 4;
                let (b, g, r) = (u32::from(pixels[i]), u32::from(pixels[i + 1]), u32::from(pixels[i + 2]));
                luma[y * CV_W + x] = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
            }
        }
        let edges = edge_map(&luma);
        Ok(Frame { window, luma, edges })
    }

    /// Builds a frame from a captured canvas. Negative screen origins and mixed scaling are already handled by the
    /// canvas, so only its width and height matter here.
    pub fn from_canvas(window: isize, canvas: &Canvas) -> Result<Frame, String> {
        Frame::from_bgra(window, canvas.pixels(), canvas.width.max(0) as usize, canvas.height.max(0) as usize)
    }

    /// Builds a frame from brightness values alone. Used by tests.
    pub fn from_luma(window: isize, luma: Vec<u8>) -> Frame {
        let edges = edge_map(&luma);
        Frame { window, luma, edges }
    }

    pub fn diff(&self, other: &Frame) -> Delta {
        let switched = self.window != 0 && other.window != 0 && self.window != other.window;
        let (tw, th) = (CV_W / TILE_COLS, CV_H / TILE_ROWS);
        let tile_pixels = (tw * th) as f32;
        let (mut luma_sum, mut edge_sum) = (0u64, 0u64);
        let (mut changed_tiles, mut max_tile_mad) = (0usize, 0.0f32);
        for row in 0..TILE_ROWS {
            for col in 0..TILE_COLS {
                let (mut tile_luma, mut tile_edge) = (0u32, 0u32);
                for y in row * th..(row + 1) * th {
                    for x in col * tw..(col + 1) * tw {
                        let i = y * CV_W + x;
                        tile_luma += u32::from(self.luma[i].abs_diff(other.luma[i]));
                        tile_edge += u32::from(self.edges[i].abs_diff(other.edges[i]));
                    }
                }
                luma_sum += u64::from(tile_luma);
                edge_sum += u64::from(tile_edge);
                let luma_mad = tile_luma as f32 / tile_pixels;
                let edge_mad = tile_edge as f32 / tile_pixels;
                max_tile_mad = max_tile_mad.max(luma_mad);
                if luma_mad >= 7.0 || edge_mad >= 9.0 {
                    changed_tiles += 1;
                }
            }
        }
        let total = (CV_W * CV_H) as f32;
        Delta {
            global_mad: luma_sum as f32 / total,
            edge_mad: edge_sum as f32 / total,
            changed_tiles,
            max_tile_mad,
            window_switched: switched,
        }
    }
}

/// Neighbour brightness difference, averaged, so sharp text and borders stand out and soft light changes do not.
fn edge_map(luma: &[u8]) -> Vec<u8> {
    let mut edges = vec![0u8; CV_W * CV_H];
    for y in 1..CV_H - 1 {
        for x in 1..CV_W - 1 {
            let i = y * CV_W + x;
            let dx = u16::from(luma[i + 1].abs_diff(luma[i - 1]));
            let dy = u16::from(luma[i + CV_W].abs_diff(luma[i - CV_W]));
            edges[i] = ((dx + dy) / 2).min(255) as u8;
        }
    }
    edges
}

/// Whether a window changed clearly since it was last seen. None when the sizes differ, because then the change is
/// already known.
pub fn changed(window: isize, before: &Canvas, after: &Canvas) -> Option<Delta> {
    if before.width != after.width || before.height != after.height {
        return None;
    }
    let a = Frame::from_canvas(window, before).ok()?;
    let b = Frame::from_canvas(window, after).ok()?;
    Some(a.diff(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(fill: u8) -> Frame {
        Frame::from_luma(1, vec![fill; CV_W * CV_H])
    }

    fn bgra(width: usize, height: usize, fill: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::with_capacity(width * height * 4);
        for _ in 0..width * height {
            out.extend_from_slice(&fill);
        }
        out
    }

    #[test]
    fn a_still_picture_is_not_a_change() {
        let a = frame(120);
        let d = a.diff(&a);
        assert_eq!(d.changed_tiles, 0);
        assert_eq!(d.global_mad, 0.0);
        assert!(!d.is_visual_change() && d.is_settled());
        assert!(d.summary_tag().contains("no visual"));
    }

    #[test]
    fn a_block_that_appeared_is_a_change_and_then_settles() {
        let a = frame(30);
        let mut b = frame(30);
        // A light panel appears over the left half.
        for y in 10..34 {
            for x in 5..46 {
                b.luma[y * CV_W + x] = 220;
            }
        }
        b.edges = edge_map(&b.luma);
        let d = a.diff(&b);
        assert!(d.changed_tiles >= 10, "{d:?}");
        assert!(d.is_visual_change() && !d.is_settled());
        assert!(d.summary_tag().contains("screen changed"));
        // Once two frames agree, it has settled.
        assert!(b.diff(&b).is_settled());
    }

    #[test]
    fn a_single_blinking_cursor_stays_quiet() {
        let a = frame(200);
        let mut b = frame(200);
        // Two pixels change inside one tile, as a caret does.
        b.luma[20 * CV_W + 20] = 60;
        b.luma[21 * CV_W + 20] = 60;
        b.edges = edge_map(&b.luma);
        let d = a.diff(&b);
        assert!(!d.is_visual_change(), "{d:?}");
        assert_eq!(d.changed_tiles, 0);
    }

    #[test]
    fn a_window_switch_is_always_a_change() {
        let a = Frame::from_luma(1, vec![50; CV_W * CV_H]);
        let b = Frame::from_luma(2, vec![50; CV_W * CV_H]);
        let d = a.diff(&b);
        assert!(d.window_switched && d.is_visual_change());
        assert!(d.summary_tag().contains("window switched"));
    }

    #[test]
    fn bgra_frames_are_scaled_and_brightness_is_weighted() {
        let white = Frame::from_bgra(7, &bgra(32, 18, [255, 255, 255, 0]), 32, 18).unwrap();
        assert_eq!(white.window, 7);
        assert_eq!(white.luma.len(), CV_W * CV_H);
        assert!(white.luma.iter().all(|&v| v == 255));
        let green = Frame::from_bgra(7, &bgra(4, 4, [0, 255, 0, 0]), 4, 4).unwrap();
        assert!(green.luma.iter().all(|&v| v == 149), "green weighs most");
        let red = Frame::from_bgra(7, &bgra(4, 4, [0, 0, 255, 0]), 4, 4).unwrap();
        assert!(red.luma.iter().all(|&v| v == 76));
        let blue = Frame::from_bgra(7, &bgra(4, 4, [255, 0, 0, 0]), 4, 4).unwrap();
        assert!(blue.luma.iter().all(|&v| v == 28));
        // A picture smaller than its size is refused, not guessed at.
        assert!(Frame::from_bgra(7, &[0; 4], 96, 54).is_err());
        assert!(Frame::from_bgra(7, &[], 0, 0).is_err());
    }

    #[test]
    fn an_unchanged_picture_matches_itself_across_the_scaling() {
        let pixels = bgra(300, 200, [40, 80, 120, 0]);
        let a = Frame::from_bgra(9, &pixels, 300, 200).unwrap();
        let b = Frame::from_bgra(9, &pixels, 300, 200).unwrap();
        assert!(a.diff(&b).is_settled());
        // A different picture of the same size is a change.
        let other = bgra(300, 200, [200, 200, 200, 0]);
        let c = Frame::from_bgra(9, &other, 300, 200).unwrap();
        assert!(a.diff(&c).is_visual_change());
    }
}
