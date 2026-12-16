use crate::{Error, Result};
use std::path::Path;

pub const MAX_FILES: usize = 10;
pub const MAX_TOTAL_BYTES: u64 = 10 * 1024 * 1024;

pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

pub struct Upload {
    pub filename: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

pub fn read_images(paths: &[impl AsRef<Path>]) -> Result<Vec<Upload>> {
    if paths.len() > MAX_FILES {
        return Err(Error::Invalid(format!("At most {MAX_FILES} images per message.")));
    }
    let mut total = 0u64;
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        let p = p.as_ref();
        let filename = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "image".into());
        let fail = |e: std::io::Error| Error::Invalid(format!("Cannot read {filename}: {e}"));
        total = total.saturating_add(std::fs::metadata(p).map_err(fail)?.len());
        if total > MAX_TOTAL_BYTES {
            return Err(Error::Invalid("Attachments exceed 10 MiB in total.".into()));
        }
        let bytes = std::fs::read(p).map_err(fail)?;
        let mime = sniff_image(&bytes).ok_or_else(|| {
            Error::Invalid(format!("{filename} is not a PNG, JPEG, GIF or WebP image."))
        })?;
        out.push(Upload { filename, mime, bytes });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffing() {
        assert_eq!(sniff_image(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(sniff_image(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(sniff_image(b"GIF89a.."), Some("image/gif"));
        assert_eq!(sniff_image(b"RIFF0000WEBP"), Some("image/webp"));
        assert_eq!(sniff_image(b"MZ executable"), None);
        assert_eq!(sniff_image(b""), None);
    }
}
