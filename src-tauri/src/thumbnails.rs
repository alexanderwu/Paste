//! Serves small previews of images to the webview.

use crate::{files::Content, library::Library};
use image::{ImageFormat, imageops};
use std::{
    collections::HashMap,
    hash::{BuildHasher, BuildHasherDefault, DefaultHasher},
    io::Cursor,
    sync::Mutex,
};
use tauri::http::{Response, StatusCode, header::CONTENT_TYPE};

/// Twice the size shown, for scaled displays.
const SIZE: u32 = 56;
const MAX_CACHED: usize = 1000;

/// Decoding a photo can take 64 MiB, so only a few run at once.
static SLOTS: [Mutex<()>; 4] = [const { Mutex::new(()) }; 4];

#[derive(Default)]
pub struct Thumbnails(Mutex<HashMap<String, Vec<u8>>>);

impl Thumbnails {
    /// The key is a snippet's `thumbnail` field: its ID, `?` and its version.
    pub fn respond(&self, library: &Library, key: &str) -> Response<Vec<u8>> {
        match self.get(library, key) {
            Some(png) => Response::builder()
                .header(CONTENT_TYPE, "image/png")
                .body(png),
            None => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::new()),
        }
        .expect("the response is valid")
    }

    fn get(&self, library: &Library, key: &str) -> Option<Vec<u8>> {
        let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(key);
        let _slot = SLOTS[hash as usize % SLOTS.len()].lock();
        if let Some(png) = self.0.lock().ok()?.get(key) {
            return Some(png.clone());
        }
        let (id, _) = key.split_once('?')?;
        let Content::Image(image) = library.read(id).ok()?.1 else {
            return None;
        };
        let (width, height) = image.dimensions();
        let longest = width.max(height).max(SIZE);
        let scale = |side: u32| (side * SIZE / longest).max(1);
        let small = imageops::thumbnail(&image, scale(width), scale(height));
        let mut png = Cursor::new(Vec::new());
        small.write_to(&mut png, ImageFormat::Png).ok()?;
        let png = png.into_inner();

        let mut cache = self.0.lock().ok()?;
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        cache.insert(key.to_owned(), png.clone());
        Some(png)
    }
}
