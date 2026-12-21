//! Name and compound extension associations take precedence over a generic shell icon.
use gpui_kit::*;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Theme {
    file_names: HashMap<String, String>,
    file_extensions: HashMap<String, String>,
    folder_names: HashMap<String, String>,
    icons: HashMap<String, String>,
}
fn theme() -> &'static Theme {
    static DATA: OnceLock<Theme> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(&include_bytes!("../assets/file-icons.json.gz")[..]))
            .expect("embedded file icons")
    })
}
fn key(name: &str, folder: bool) -> Option<&'static str> {
    let t = theme();
    if folder {
        return Some(t.folder_names.get(name).map(String::as_str).unwrap_or("folder"));
    }
    if let Some(k) = t.file_names.get(name) {
        return Some(k);
    }
    name.match_indices('.')
        .find_map(|(i, _)| t.file_extensions.get(&name[i + 1..]).map(String::as_str))
}
pub fn known(name: &str) -> bool {
    key(name, false).is_some()
}
pub fn icon(name: &str, folder: bool) -> AnyElement {
    static IMAGES: OnceLock<Mutex<HashMap<&'static str, Arc<Image>>>> = OnceLock::new();
    let name = name.to_lowercase();
    let kind = key(&name, folder);
    #[cfg(windows)]
    if kind.is_none()
        && let Some((_, ext)) = name.rsplit_once('.')
        && let Some(image) = shell::icon(ext)
    {
        return img(image).size_5().into_any_element();
    }
    let kind = kind.unwrap_or("file");
    let image = IMAGES
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(kind)
        .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, theme().icons[kind].as_bytes().to_vec())))
        .clone();
    img(image).size_5().into_any_element()
}

#[cfg(windows)]
mod shell {
    use super::*;
    use windows::{
        Win32::{
            Graphics::Gdi::*,
            Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            UI::{
                Shell::*,
                WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx},
            },
        },
        core::HSTRING,
    };
    type Cache = Mutex<HashMap<String, Option<Arc<RenderImage>>>>;
    pub(super) fn icon(ext: &str) -> Option<Arc<RenderImage>> {
        static ICONS: OnceLock<Cache> = OnceLock::new();
        if ext.is_empty() || ext.len() > 40 || !ext.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) {
            return None;
        }
        let mut cache = ICONS.get_or_init(Default::default).lock().ok()?;
        if cache.len() >= 256 {
            cache.clear()
        }
        cache.entry(ext.into()).or_insert_with(|| load(ext)).clone()
    }
    fn load(ext: &str) -> Option<Arc<RenderImage>> {
        // Query only a synthetic filename, never the resource itself (possibly on a network drive).
        let mut info = SHFILEINFOW::default();
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 32,
            biHeight: -32,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // Each shell/GDI handle is released after drawing, including on failure.
        unsafe {
            if SHGetFileInfoW(
                &HSTRING::from(format!("file.{ext}")),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_USEFILEATTRIBUTES,
            ) == 0
            {
                return None;
            }
            let dc = CreateCompatibleDC(None);
            let mut result = None;
            if !dc.is_invalid()
                && let Ok(bitmap) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                let old = SelectObject(dc, bitmap.into());
                if !old.is_invalid() {
                    std::ptr::write_bytes(bits.cast::<u8>(), 0, 4096);
                    if DrawIconEx(dc, 0, 0, info.hIcon, 32, 32, 0, None, DI_NORMAL).is_ok() {
                        let _ = GdiFlush();
                        let bytes = std::slice::from_raw_parts(bits.cast::<u8>(), 4096).to_vec();
                        if bytes.chunks_exact(4).any(|p| p[3] != 0) {
                            result = image::RgbaImage::from_raw(32, 32, bytes)
                                .map(|buf| Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(image::Frame::new(buf), 1))));
                        }
                    }
                    SelectObject(dc, old);
                }
                let _ = DeleteObject(bitmap.into());
            }
            if !dc.is_invalid() {
                let _ = DeleteDC(dc);
            }
            let _ = DestroyIcon(info.hIcon);
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn associations() {
        assert_eq!(key("dockerfile", false), Some("docker"));
        assert_eq!(key("main.rs", false), Some("rust"));
        assert_eq!(key("main.py", false), Some("python"));
        assert_ne!(key("src", true), key("src", false));
        assert!(key("unknown.mindpalaceunknown", false).is_none());
        for (k, svg) in &theme().icons {
            let tree = resvg::usvg::Tree::from_str(svg, &Default::default()).unwrap_or_else(|e| panic!("{k}: {e}"));
            assert!(!tree.root().children().is_empty(), "{k}");
        }
    }
}
