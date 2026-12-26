use crate::snippets::Content;
use clipboard_win::{
    Clipboard, SysResult, formats::CF_DIBV5, options::NoClear, raw, register_format,
};
use image::{ImageFormat, RgbaImage};
use std::{io::Cursor, thread, time::Duration};

pub fn copy(content: Content, exclude_from_history: bool) -> Result<(), String> {
    // Prepare images first so that a failure leaves the clipboard untouched.
    let image = match content {
        Content::Png(png) => Some(encode(&decode(png)?)?),
        Content::Text(_) => None,
    };

    let _open = open()?;
    raw::empty().map_err(describe)?;
    if exclude_from_history {
        // Set before the content, so that a failure here copies nothing.
        set("CanIncludeInClipboardHistory", &0u32.to_ne_bytes())?;
    }
    match (content, image) {
        (Content::Text(text), _) => raw::set_string_with(text, NoClear).map_err(describe),
        (_, Some((png, dib))) => {
            // PNG goes first because some apps take the first format they find.
            set("PNG", &png)?;
            raw::set_without_clear(CF_DIBV5, &dib).map_err(describe)
        }
        (Content::Png(_), None) => unreachable!("images are encoded above"),
    }
}

/// Retries briefly, because other apps often hold the clipboard for a moment.
fn open() -> Result<Clipboard, String> {
    for _ in 0..10 {
        if let Ok(clipboard) = Clipboard::new() {
            return Ok(clipboard);
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err("Another app is using the clipboard. Try again.".into())
}

fn set(format: &str, data: &[u8]) -> Result<(), String> {
    let id = register_format(format).ok_or("Could not register a clipboard format.")?;
    let result: SysResult<()> = raw::set_without_clear(id.get(), data);
    result.map_err(describe)
}

fn decode(png: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory_with_format(png, ImageFormat::Png)
        .map(|image| image.into_rgba8())
        .map_err(|e| format!("Could not decode the image: {e}"))
}

fn encode(image: &RgbaImage) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| format!("Could not encode the image: {e}"))?;
    Ok((png.into_inner(), dib_v5(image)))
}

/// Builds a BITMAPV5HEADER followed by BGRA rows. Rows run bottom to top because
/// Word cannot paste a bitmap with a negative height.
fn dib_v5(image: &RgbaImage) -> Vec<u8> {
    const HEADER_SIZE: usize = 124;
    const BI_BITFIELDS: u32 = 3;
    const LCS_SRGB: u32 = 0x7352_4742;
    const LCS_GM_IMAGES: u32 = 4;

    let (width, height) = image.dimensions();
    let mut dib = vec![0; HEADER_SIZE];
    let mut put = |offset: usize, value: u32| {
        dib[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    };
    put(0, HEADER_SIZE as u32);
    put(4, width);
    put(8, height);
    put(12, 1 | 32 << 16); // One plane, 32 bits per pixel.
    put(16, BI_BITFIELDS);
    put(20, width * height * 4);
    put(40, 0x00ff_0000); // Red, green, blue and alpha masks.
    put(44, 0x0000_ff00);
    put(48, 0x0000_00ff);
    put(52, 0xff00_0000);
    put(56, LCS_SRGB);
    put(108, LCS_GM_IMAGES);

    for row in image.rows().rev() {
        for pixel in row {
            let [r, g, b, a] = pixel.0;
            dib.extend([b, g, r, a]);
        }
    }
    dib
}

fn describe(error: clipboard_win::ErrorCode) -> String {
    format!("Could not copy: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_png_keeps_transparency() {
        let Some(Content::Png(png)) = crate::snippets::content("transparent-logo") else {
            panic!("sample is not a PNG");
        };
        let (png, _) = encode(&decode(png).unwrap()).unwrap();
        let image = decode(&png).unwrap();
        for wanted in [0, 128, 255] {
            assert!(image.pixels().any(|p| p[3] == wanted), "alpha {wanted}");
        }
    }

    #[test]
    fn bitmap_is_bgra_from_the_bottom_row() {
        let image = RgbaImage::from_raw(1, 2, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        let dib = dib_v5(&image);
        assert_eq!(dib[..12], [124, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(dib[124..], [7, 6, 5, 8, 3, 2, 1, 4]);
    }
}
