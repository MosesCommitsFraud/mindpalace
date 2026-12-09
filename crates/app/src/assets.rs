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

/// The ink coverage (0..1) of a Lucide icon on an `n`×`n` grid, row by row, for drawing it as a dot matrix with
/// the dot rasterizer. Cached per icon and grid.
pub fn icon_coverage(name: &str, n: usize) -> Option<std::sync::Arc<Vec<f32>>> {
    use resvg::{tiny_skia, usvg};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    static CACHE: OnceLock<Mutex<HashMap<(String, usize), Arc<Vec<f32>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(c) = cache.lock().ok()?.get(&(name.to_string(), n)) {
        return Some(c.clone());
    }
    let raw = gpui_kit::assets::AllAssets.load(&format!("icons/{name}.svg")).ok()??;
    // Lucide draws with 2px strokes on 24: thicken a touch so thin lines still light whole cells
    let src = String::from_utf8_lossy(&raw).replace("stroke-width=\"2\"", "stroke-width=\"2.4\"");
    let tree = usvg::Tree::from_data(src.as_bytes(), &usvg::Options::default()).ok()?;
    let (vw, vh) = (tree.size().width(), tree.size().height());
    const SS: usize = 10;
    let px_n = (n * SS) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(px_n, px_n)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(px_n as f32 / vw, px_n as f32 / vh), &mut pixmap.as_mut());
    let data = pixmap.data();
    let mut cov = vec![0.0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            let mut sum = 0u32;
            for y in j * SS..(j + 1) * SS {
                for x in i * SS..(i + 1) * SS {
                    sum += data[(y * n * SS + x) * 4 + 3] as u32;
                }
            }
            cov[j * n + i] = sum as f32 / (255.0 * (SS * SS) as f32);
        }
    }
    let cov = Arc::new(cov);
    cache.lock().ok()?.insert((name.to_string(), n), cov.clone());
    Some(cov)
}
