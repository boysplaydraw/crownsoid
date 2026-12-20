use crate::{gfx::*, BG};
use std::f32::consts::TAU;
const D: usize = 960;
pub fn make() -> Texture {
    // Rasterize once, at twice the design resolution. Lines share a smoothly
    // varying surface so that their spacing follows the folds of the ribbon.
    let mut pixels = vec![rgb(BG); D * D];
    let mut light = vec![[0f32; 3]; D * D];
    for v in 0..148 {
        let t = v as f32 / 148. * TAU;
        for u in 0..5400 {
            let a = u as f32 / 5400. * TAU;
            let twist = t + 2. * a;
            let r = 137.
                + (twist.cos() * 53. + (a * 3. + 0.7).sin() * 19.) * (0.9 + 0.17 * (a - 0.9).sin());
            let x = 2. * (240. + r * a.cos() + 18. * (a * 2. + t + 1.).sin());
            let y = 2. * (240. + r * a.sin() + 31. * twist.sin() - 19. * a.cos());
            let depth = 0.5 + 0.5 * twist.sin();
            let blend = 0.5 + 0.5 * (a + 0.7 * twist.sin()).cos();
            let sparkle = 0.12 + 0.88 * (0.5 + 0.5 * (t - 0.8).sin()).powf(2.);
            let k = (0.06 + 0.4 * depth) * sparkle;
            let col = [
                k * (0.04 + 0.12 * blend),
                k * (0.42 + 0.64 * blend),
                k * (1.05 - 0.32 * blend),
            ];
            let px = x as usize;
            let py = y as usize;
            if px + 1 >= D || py + 1 >= D {
                continue;
            }
            let (dx, dy) = (x.fract(), y.fract());
            for (i, w) in [
                (0, (1. - dx) * (1. - dy)),
                (1, dx * (1. - dy)),
                (D, (1. - dx) * dy),
                (D + 1, dx * dy),
            ] {
                let cell = &mut light[py * D + px + i];
                for c in 0..3 {
                    cell[c] += col[c] * w
                }
            }
        }
    }
    for (i, p) in pixels.iter_mut().enumerate() {
        let x = (i % D) as f32 / 480. - 1.;
        let y = (i / D) as f32 / 480. - 1.;
        let glow = (1. - (x * x + y * y)).max(0.).powi(2);
        let [r, g, b] = light[i];
        let color = |val: f32, bg: f32| (bg + (255. - bg) * (1. - (-val).exp())) as u8;
        *p = u32::from_ne_bytes([
            color(r, 12.),
            color(g + 0.09 * glow, 15.),
            color(b + 0.13 * glow, 21.),
            255,
        ]);
    }
    unsafe {
        let texture =
            LoadTextureFromImage(Image(pixels.as_mut_ptr().cast(), D as i32, D as i32, 1, 7));
        SetTextureFilter(texture, 1);
        texture
    }
}
pub fn draw(texture: Texture) {
    unsafe {
        DrawTexturePro(
            texture,
            Rect(0., 0., 960., 960.),
            Rect(635., 94., 460., 460.),
            V(0., 0.),
            0.,
            rgb(0xffffff),
        )
    }
}
