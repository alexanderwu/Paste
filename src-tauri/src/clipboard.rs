use clipboard_win::{
    Clipboard, SysResult, formats::CF_DIBV5, options::NoClear, raw, register_format,
};
use image::{ImageFormat, RgbaImage};
use std::{io::Cursor, thread, time::Duration};

pub fn copy_text(text: &str, exclude_from_history: bool) -> Result<(), String> {
    let _open = open_empty(exclude_from_history)?;
    raw::set_string_with(text, NoClear).map_err(describe)
}

/// Removes one line break from the end. A CRLF counts as one.
pub fn trim_final_line_break(text: &str) -> &str {
    let trimmed = text.strip_suffix('\n').unwrap_or(text);
    trimmed.strip_suffix('\r').unwrap_or(trimmed)
}

pub fn copy_image(image: &RgbaImage, exclude_from_history: bool) -> Result<(), String> {
    // Encode first so that a failure leaves the clipboard untouched.
    let (png, dib) = encode(image)?;
    let _open = open_empty(exclude_from_history)?;
    // PNG goes first because some apps take the first format they find.
    set("PNG", &png)?;
    raw::set_without_clear(CF_DIBV5, &dib).map_err(describe)
}

fn open_empty(exclude_from_history: bool) -> Result<Clipboard, String> {
    let open = open()?;
    raw::empty().map_err(describe)?;
    if exclude_from_history {
        // Set before the content, so that a failure here copies nothing.
        set("CanIncludeInClipboardHistory", &0u32.to_ne_bytes())?;
    }
    Ok(open)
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
    fn trims_exactly_one_line_break() {
        for (text, wanted) in [("a\r\n\r\n", "a\r\n"), ("a\n\n", "a\n"), ("a ", "a ")] {
            assert_eq!(trim_final_line_break(text), wanted);
        }
    }

    #[test]
    fn png_keeps_transparency() {
        let image = RgbaImage::from_raw(3, 1, (0..12).map(|i| i * 20).collect()).unwrap();
        let (png, _) = encode(&image).unwrap();
        let decoded = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(decoded, image);
    }

    #[test]
    fn bitmap_is_bgra_from_the_bottom_row() {
        let image = RgbaImage::from_raw(1, 2, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        let dib = dib_v5(&image);
        assert_eq!(dib[..12], [124, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(dib[124..], [7, 6, 5, 8, 3, 2, 1, 4]);
    }
}
