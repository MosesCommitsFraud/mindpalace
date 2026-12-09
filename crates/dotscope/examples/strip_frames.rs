//! Renders frame sequences of every strip effect into PPM files, on the app's dark and light page colours, to
//! compare the effects without running the app: `cargo run -p mindpalace-dotscope --example strip_frames -- <dir>`.

use mindpalace_dotscope::fx::{self, Fx};
use mindpalace_dotscope::raster::{self, Frame, Look};

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let (w, h, rows, pitch) = (680usize, 24usize, 2usize, 5usize);
    let columns = (w - pitch) / pitch + 1;
    let x0 = ((w as f32 - (columns as f32 - 1.0) * pitch as f32) / 2.0).floor() + 0.5;
    let y0 = ((h as f32 - (rows as f32 - 1.0) * pitch as f32) / 2.0).floor() + 0.5;
    let looks = [
        ("dark", [0.047, 0.047, 0.051], Look { dark: true, base: [0.62, 0.62, 0.65], core: [0.957, 0.957, 0.961], plate: [0.0; 4], rim: [0.0; 4], shadow: [0.0; 4] }, 0.12, 0.12),
        ("light", [0.988, 0.988, 0.988], Look { dark: false, base: [0.33, 0.33, 0.36], core: [0.094, 0.094, 0.106], plate: [0.0; 4], rim: [0.0; 4], shadow: [0.0; 4] }, 0.09, 0.02),
    ];
    let effects = [("braid", Fx::Braid), ("moire", Fx::Moire), ("ripple", Fx::Ripple), ("twinkle", Fx::Twinkle), ("breathe", Fx::Breathe), ("flicker", Fx::Flicker), ("comet", Fx::Comet), ("wave", Fx::Wave)];
    // 8 frames 0.25 s apart; the comet's from inside its run
    for (name, fx) in effects {
        let start = if fx == Fx::Comet { 7.0 } else { 3.0 };
        for (theme, bg, look, floor, bloom_k) in &looks {
            let frames = 8;
            let mut out = vec![0u8; w * h * frames * 3];
            for f in 0..frames {
                let time = start + f as f32 * if fx == Fx::Comet { 0.16 } else { 0.25 };
                let (mut dots, mut light) = (vec![], vec![]);
                fx::strip(fx, columns, rows, columns as f32 * 0.8, time, &mut dots, &mut light);
                let bloom: Vec<f32> = (0..w)
                    .map(|x| {
                        let c = ((x as f32 + 0.5 - x0) / pitch as f32).round().clamp(0.0, (columns - 1) as f32) as usize;
                        bloom_k * light[c]
                    })
                    .collect();
                let mut buf = vec![0u8; w * h * 4];
                raster::strip(Frame { w, h, out: &mut buf }, columns, rows, pitch, x0, y0, &dots, &bloom, *floor, look);
                for y in 0..h {
                    for x in 0..w {
                        let s = &buf[(y * w + x) * 4..][..4];
                        let a = s[3] as f32 / 255.0;
                        let o = ((f * h + y) * w + x) * 3;
                        for (c, bgr) in [2usize, 1, 0].into_iter().enumerate() {
                            out[o + c] = ((s[bgr] as f32 / 255.0 * a + bg[c] * (1.0 - a)) * 255.0 + 0.5) as u8;
                        }
                    }
                }
            }
            // cost of one frame (effect + shading), averaged
            let t0 = std::time::Instant::now();
            let n = 200;
            let (mut dots, mut light, mut buf) = (vec![], vec![], vec![0u8; w * h * 4]);
            for f in 0..n {
                fx::strip(fx, columns, rows, columns as f32 * 0.8, f as f32 / 30.0, &mut dots, &mut light);
                raster::strip(Frame { w, h, out: &mut buf }, columns, rows, pitch, x0, y0, &dots, &[], *floor, look);
            }
            println!("{name} {theme}: {:.3} ms/frame ({w}x{h} px)", t0.elapsed().as_secs_f64() * 1000.0 / n as f64);
            let mut file = format!("P6\n{w} {}\n255\n", h * frames).into_bytes();
            file.extend_from_slice(&out);
            std::fs::write(format!("{dir}/strip_{name}_{theme}.ppm"), file).expect("write frames");
        }
    }
}
