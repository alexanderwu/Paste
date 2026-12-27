//! Decides what a file is and reads it.

use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use serde::Serialize;
use std::{fs, io, path::Path};

const MAX_TEXT_BYTES: u64 = 1 << 20;
const MAX_IMAGE_BYTES: u64 = 20 << 20;
const MAX_RGBA_BYTES: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
    Other,
}

pub enum Content {
    Text(String),
    Image(RgbaImage),
    Other,
}

impl Content {
    pub fn kind(&self) -> Kind {
        match self {
            Content::Text(_) => Kind::Text,
            Content::Image(_) => Kind::Image,
            Content::Other => Kind::Other,
        }
    }
}

/// Checks only the header of an image, because decoding a whole library would
/// be slow. Damage further in is reported when the image is copied.
pub fn kind(path: &Path) -> io::Result<Kind> {
    if has_image_extension(path) {
        return Ok(match image_fits(path)? {
            true => Kind::Image,
            false => Kind::Other,
        });
    }
    Ok(match read_text(path)? {
        Some(_) => Kind::Text,
        None => Kind::Other,
    })
}

pub fn read(path: &Path) -> io::Result<Content> {
    if has_image_extension(path) {
        return Ok(match image_fits(path)? {
            true => Content::Image(decode(path).map_err(io::Error::other)?),
            false => Content::Other,
        });
    }
    Ok(match read_text(path)? {
        Some(text) => Content::Text(text),
        None => Content::Other,
    })
}

fn has_image_extension(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["png", "jpg", "jpeg", "gif", "webp"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn image_fits(path: &Path) -> io::Result<bool> {
    if fs::metadata(path)?.len() > MAX_IMAGE_BYTES {
        return Ok(false);
    }
    let size = ImageReader::open(path)?
        .with_guessed_format()?
        .into_dimensions();
    Ok(
        size.is_ok_and(|(width, height)| {
            u64::from(width) * u64::from(height) <= MAX_RGBA_BYTES / 4
        }),
    )
}

/// Decodes the first frame, turned the way a camera's orientation tag asks.
fn decode(path: &Path) -> image::ImageResult<RgbaImage> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image.into_rgba8())
}

fn read_text(path: &Path) -> io::Result<Option<String>> {
    if fs::metadata(path)?.len() > MAX_TEXT_BYTES {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    if bytes.contains(&0) {
        return Ok(None);
    }
    let text = String::from_utf8(bytes).ok();
    Ok(text.map(|text| match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_follows_the_content_rules() {
        let dir = tempfile::tempdir().unwrap();
        let check = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            assert_eq!(read(&path).unwrap().kind(), kind(&path).unwrap());
            kind(&path).unwrap()
        };
        assert_eq!(check("no-extension", b"hello"), Kind::Text);
        assert_eq!(check("empty.txt", b""), Kind::Text);
        assert_eq!(check("nul.txt", b"a\0b"), Kind::Other);
        assert_eq!(check("latin1.txt", b"caf\xe9"), Kind::Other);
        assert_eq!(check("limit.txt", &vec![b'a'; 1 << 20]), Kind::Text);
        assert_eq!(check("over.txt", &vec![b'a'; (1 << 20) + 1]), Kind::Other);
        assert_eq!(check("fake.png", b"not an image"), Kind::Other);

        let photo = dir.path().join("photo.PNG");
        RgbaImage::new(3, 2)
            .save_with_format(&photo, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(kind(&photo).unwrap(), Kind::Image);
        assert!(matches!(read(&photo).unwrap(), Content::Image(i) if i.dimensions() == (3, 2)));
    }

    #[test]
    fn text_keeps_whitespace_but_loses_the_byte_order_mark() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "\u{feff} a\r\n\n").unwrap();
        assert!(matches!(read(&path).unwrap(), Content::Text(t) if t == " a\r\n\n"));
    }
}
