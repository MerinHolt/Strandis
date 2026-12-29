//! Synthetic RGB frame generator for the channel spike.
//!
//! Each frame starts from a static gradient-plus-speckle background (copied
//! once per frame) and is then modified by several moving, high-frequency
//! elements so consecutive frames differ substantially and compress like real
//! video instead of like a near-static slide deck:
//!
//! * a colourful block travelling along a Lissajous-style path,
//! * a rotating clock-like hand stamped around the frame centre,
//! * a scrolling checker strip along the bottom edge,
//! * a 320x240 pseudo-random noise patch that jumps every frame,
//! * a 16-bit frame counter badge in the top-left corner.

const RENDER_SEED: u32 = 0x51A7_3D2B;
const NOISE_SIDE: usize = 256;

fn lcg_next(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

/// Folds `value` into `0..span` with a ping-pong (triangle) shape.
fn triangle(value: usize, span: usize) -> usize {
    if span == 0 {
        return 0;
    }
    let period = span * 2;
    let v = value % period;
    if v < span {
        v
    } else {
        period - 1 - v
    }
}

pub struct PatternGenerator {
    width: usize,
    height: usize,
    base: Vec<u8>,
    noise: Vec<u8>,
    frame: Vec<u8>,
}

impl PatternGenerator {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width as usize;
        let h = height as usize;
        let mut rng = RENDER_SEED;

        let mut base = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 3;
                let speckle = (lcg_next(&mut rng) >> 24) as i32 - 128;
                let fx = (x * 255 / w.max(1)) as i32;
                let fy = (y * 255 / h.max(1)) as i32;
                let r = (fx + fy / 2 + speckle / 8).clamp(0, 255) as u8;
                let g = ((fx * 3 + fy * 5) / 8 + 64 + speckle / 10).clamp(0, 255) as u8;
                let b = (255 - fx / 2 + fy / 3 + speckle / 12).clamp(0, 255) as u8;
                base[idx] = r;
                base[idx + 1] = g;
                base[idx + 2] = b;
            }
        }

        let mut noise = vec![0u8; NOISE_SIDE * NOISE_SIDE * 3];
        for byte in noise.iter_mut() {
            *byte = (lcg_next(&mut rng) >> 24) as u8;
        }

        Self {
            width: w,
            height: h,
            base,
            noise,
            frame: vec![0u8; w * h * 3],
        }
    }

    pub fn pixels(&self) -> &[u8] {
        &self.frame
    }

    pub fn render(&mut self, frame_index: u32) {
        self.frame.copy_from_slice(&self.base);
        self.draw_moving_block(frame_index);
        self.draw_clock_hand(frame_index);
        self.draw_scrolling_strip(frame_index);
        self.draw_noise_patch(frame_index);
        self.draw_frame_counter(frame_index);
    }

    fn draw_moving_block(&mut self, frame_index: u32) {
        let w = self.width;
        let h = self.height;
        let block_w = (w / 7).max(32);
        let block_h = (h / 6).max(32);
        let span_x = w.saturating_sub(block_w).max(1);
        let span_y = h.saturating_sub(block_h).max(1);
        let t = frame_index as usize;
        let bx = triangle(t.wrapping_mul(11), span_x);
        let by = triangle(t.wrapping_mul(7), span_y);
        let phase = frame_index.wrapping_mul(5);

        for yy in 0..block_h {
            let row = (by + yy) * w;
            for xx in 0..block_w {
                let idx = (row + bx + xx) * 3;
                let r =
                    ((phase.wrapping_add((xx * 3 + yy * 5) as u32) & 0xFF) as u8).wrapping_add(40);
                let g = (((xx * 255 / block_w) as u32) ^ frame_index.wrapping_mul(9)) as u8;
                let b = (((yy * 255 / block_h) as u32).wrapping_add(frame_index.wrapping_mul(17)))
                    as u8;
                self.frame[idx] = r;
                self.frame[idx + 1] = g;
                self.frame[idx + 2] = b;
            }
        }
    }

    fn draw_clock_hand(&mut self, frame_index: u32) {
        let w = self.width as i64;
        let h = self.height as i64;
        let cx = w / 2;
        let cy = h / 2;
        let radius = (h / 3).max(8);
        let angle = frame_index as f64 * 0.11;
        let (sin_a, cos_a) = angle.sin_cos();
        let half = (h / 200).max(2);
        let side = (2 * half + 1) as usize;
        let steps = radius * 2;

        for step in 0..steps {
            let dist = step as f64 * 0.5;
            let px = cx + (dist * cos_a) as i64;
            let py = cy + (dist * sin_a) as i64;
            let shade = (205.0 - dist * 110.0 / radius as f64).clamp(70.0, 205.0) as u8;
            self.fill_rect(
                px - half,
                py - half,
                side,
                side,
                [shade, shade.saturating_sub(45), 36],
            );
        }

        // Static dial hub so the hand visibly pivots around a fixed shape.
        let hub = (h / 36).max(6);
        self.fill_rect(
            cx - hub,
            cy - hub,
            (hub * 2) as usize,
            (hub * 2) as usize,
            [245, 245, 250],
        );
    }

    fn draw_scrolling_strip(&mut self, frame_index: u32) {
        let w = self.width;
        let h = self.height;
        let strip_h = (h / 18).max(8);
        let scroll = frame_index.wrapping_mul(13);
        for y in (h - strip_h)..h {
            let row = y * w;
            for x in 0..w {
                let idx = (row + x) * 3;
                let cell = ((x as u32).wrapping_add(scroll) / 12) & 1;
                if cell == 0 {
                    self.frame[idx] = 250;
                    self.frame[idx + 1] = 200;
                    self.frame[idx + 2] = 30;
                } else {
                    self.frame[idx] = 20;
                    self.frame[idx + 1] = 40;
                    self.frame[idx + 2] = 90;
                }
            }
        }
    }

    fn draw_noise_patch(&mut self, frame_index: u32) {
        let w = self.width;
        let h = self.height;
        let patch_w = 320.min(w);
        let patch_h = 240.min(h);
        let span_x = w.saturating_sub(patch_w).max(1);
        let span_y = h.saturating_sub(patch_h).max(1);
        let t = frame_index as usize;
        let x0 = triangle(t.wrapping_mul(23), span_x);
        let y0 = triangle(t.wrapping_mul(19), span_y);
        let shift = (frame_index as usize).wrapping_mul(29);

        for yy in 0..patch_h {
            let dst_row = (y0 + yy) * w;
            let src_row = ((yy + shift) % NOISE_SIDE) * NOISE_SIDE;
            for xx in 0..patch_w {
                let dst = (dst_row + x0 + xx) * 3;
                let src = (src_row + (xx + shift) % NOISE_SIDE) * 3;
                self.frame[dst..dst + 3].copy_from_slice(&self.noise[src..src + 3]);
            }
        }
    }

    fn draw_frame_counter(&mut self, frame_index: u32) {
        for bit in 0..16u32 {
            let on = (frame_index >> bit) & 1 == 1;
            let color = if on { [255, 255, 255] } else { [12, 12, 16] };
            let x = 16 + bit as i64 * 20;
            self.fill_rect(x, 16, 14, 36, color);
        }
    }

    fn fill_rect(&mut self, x0: i64, y0: i64, rw: usize, rh: usize, color: [u8; 3]) {
        let w = self.width as i64;
        let h = self.height as i64;
        let xs = x0.max(0);
        let ys = y0.max(0);
        let xe = (x0 + rw as i64).min(w);
        let ye = (y0 + rh as i64).min(h);
        if xs >= xe || ys >= ye {
            return;
        }
        for y in ys..ye {
            for x in xs..xe {
                let idx = ((y * w + x) * 3) as usize;
                self.frame[idx..idx + 3].copy_from_slice(&color);
            }
        }
    }
}
