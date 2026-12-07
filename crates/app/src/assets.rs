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
