//! Assets: the app's own icons (brand marks, LobeHub model icons) on top of gpui-kit's Lucide set.

use gpui_kit::{AssetSource, Result, SharedString};
use rust_embed::RustEmbed;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::OnceLock;

#[derive(RustEmbed)]
#[folder = "assets/"]
#[include = "brand/*.svg"]
#[include = "model-icons/*.svg"]
struct Embedded;

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(f) = Embedded::get(path) {
            return Ok(Some(f.data));
        }
        // "dot-icons/<name>.svg": the Lucide icon redrawn as a dot matrix, made on first use (only the few large
        // icons that ask for it, see `ui::dot_icon`); "icons/…" stays the crisp line icon for small sizes.
        if let Some(name) = path.strip_prefix("dot-icons/") {
            let raw = gpui_kit::assets::AllAssets.load(&format!("icons/{name}"))?;
            if std::env::var_os("MINDPALACE_PLAIN_ICONS").is_none()
                && let Some(svg) = raw.as_deref().and_then(dot_matrix_svg)
            {
                return Ok(Some(Cow::Owned(svg)));
            }
            return Ok(raw);
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v: Vec<SharedString> = Embedded::iter().filter(|p| p.starts_with(path)).map(|p| p.to_string().into()).collect();
        v.extend(gpui_kit::assets::AllAssets.list(path)?);
        Ok(v)
    }
}

/// Keys of the bundled model icons ("qwen", "deepseek", ...).
pub fn model_icon_keys() -> &'static BTreeSet<String> {
    static KEYS: OnceLock<BTreeSet<String>> = OnceLock::new();
    KEYS.get_or_init(|| {
        Embedded::iter()
            .filter_map(|p| p.strip_prefix("model-icons/").and_then(|f| f.strip_suffix(".svg")).map(str::to_owned))
            .collect()
    })
}

/// Dots across a 24-unit Lucide icon: at 16px a dot every ~1.7 device pixels; coarser grids (8-10) read more
/// "matrix" but lose the glyph. MINDPALACE_ICON_GRID / MINDPALACE_ICON_DOT override grid and dot size.
const ICON_GRID: usize = 12;

/// Redraws an outline icon as a dot matrix: the icon is rasterised, every grid cell's ink coverage decides
/// whether it gets a dot and how big it is (Hex's lit dots grow with brightness). The result is again an SVG,
/// so every place that tints, sizes or animates icons keeps working.
fn dot_matrix_svg(src: &[u8]) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(src, &usvg::Options::default()).ok()?;
    let (vw, vh) = (tree.size().width(), tree.size().height());
    const SS: usize = 12; // raster pixels per grid cell
    let n = std::env::var("MINDPALACE_ICON_GRID").ok().and_then(|v| v.parse().ok()).unwrap_or(ICON_GRID);
    let dot: f32 = std::env::var("MINDPALACE_ICON_DOT").ok().and_then(|v| v.parse().ok()).unwrap_or(0.7);
    let px_n = (n * SS) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(px_n, px_n)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(px_n as f32 / vw, px_n as f32 / vh), &mut pixmap.as_mut());
    let data = pixmap.data();
    let pitch = 24.0 / n as f32;
    let mut out = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="black">"#);
    let mut any = false;
    for j in 0..n {
        for i in 0..n {
            let mut sum = 0u32;
            for y in j * SS..(j + 1) * SS {
                for x in i * SS..(i + 1) * SS {
                    sum += data[(y * n * SS + x) * 4 + 3] as u32;
                }
            }
            let cov = sum as f32 / (255.0 * (SS * SS) as f32);
            if cov < 0.2 {
                continue;
            }
            any = true;
            let r = pitch * 0.5 * dot * (0.8 + 0.2 * (cov * 1.4).min(1.0));
            let (cx, cy) = ((i as f32 + 0.5) * pitch, (j as f32 + 0.5) * pitch);
            out.push_str(&format!(r#"<circle cx="{cx:.2}" cy="{cy:.2}" r="{r:.2}"/>"#));
        }
    }
    out.push_str("</g></svg>");
    any.then(|| out.into_bytes())
}
