//! Embedded artwork, data and fonts, plus an egui texture cache.

use eframe::egui::{self, TextureHandle, TextureOptions};
use include_dir::{include_dir, Dir};
use std::cell::RefCell;
use std::collections::HashMap;

static ASSETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/assets");

pub fn bytes(path: &str) -> Option<&'static [u8]> {
    ASSETS.get_file(path).map(|file| file.contents())
}

/// Decode the application crest into RGBA for the window/tray icon.
pub fn app_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let bytes = bytes("generated/ui/crest.png")?;
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some((image.into_raw(), width, height))
}

/// Lazily decoded PNG textures. Interior mutability lets UI code borrow the
/// cache while iterating over tree data.
#[derive(Default)]
pub struct TextureCache {
    handles: RefCell<HashMap<String, TextureHandle>>,
}

impl TextureCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the texture id together with its pixel size.
    pub fn get(&self, ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Vec2)> {
        if let Some(handle) = self.handles.borrow().get(path) {
            return Some((handle.id(), handle.size_vec2()));
        }
        let bytes = bytes(path)?;
        eprintln!("[dbg] texture decode {path}");
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        eprintln!("[dbg] texture decoded {path}");
        let size = [image.width() as usize, image.height() as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let handle = ctx.load_texture(path.to_owned(), color_image, TextureOptions::NEAREST);
        eprintln!("[dbg] texture loaded {path}");
        let out = (handle.id(), handle.size_vec2());
        self.handles
            .borrow_mut()
            .insert(path.to_owned(), handle);
        Some(out)
    }
}
