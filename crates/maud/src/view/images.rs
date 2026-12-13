//! Copying an image to the clipboard (C137). gpui 0.2.2 only reads images from
//! the Wayland clipboard: it offers nothing but text when writing. The image
//! goes through `wl-copy` (wl-clipboard), with its original bytes and type.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

/// What puts bytes of a MIME type on the clipboard: `wl-copy` in the
/// application; the tests put a recorder in its place.
pub(super) type Clipboard = Arc<dyn Fn(&str, &[u8]) -> Result<(), String> + Send + Sync>;

/// `wl-copy --type <mime>`, the bytes on its standard input. It keeps serving
/// the clipboard in the background once it has read them.
pub(super) fn wl_copy() -> Clipboard {
    Arc::new(|mime, bytes| {
        let mut child = Command::new("wl-copy")
            .args(["--type", mime])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("wl-copy : {e}"))?;
        let written = child.stdin.take().map(|mut stdin| stdin.write_all(bytes));
        let status = child.wait().map_err(|e| format!("wl-copy : {e}"))?;
        match written {
            Some(Ok(())) if status.success() => Ok(()),
            Some(Err(e)) => Err(format!("wl-copy : {e}")),
            _ => Err(format!("wl-copy : {status}")),
        }
    })
}

/// The MIME type of an image: from its first bytes, which a misnamed file
/// does not fool; SVG, which has no signature, from its extension.
pub(super) fn mime(path: &Path, bytes: &[u8]) -> Option<&'static str> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return Some("image/svg+xml");
    }
    image::guess_format(bytes).ok().map(|f| f.to_mime_type())
}

/// Reads the image at `path` and hands its bytes to `clipboard` with their
/// type; the error says why it could not go.
pub(super) fn put(path: &Path, clipboard: &Clipboard) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mime = mime(path, &bytes)
        .ok_or_else(|| maud_doc::tr!("format d'image inconnu", "unknown image format").to_string())?;
    clipboard(mime, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    // C137 — the type comes from the bytes, whatever the extension; SVG from
    // its extension.
    #[test]
    fn c137_mime_from_the_bytes() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0";
        let gif = b"GIF89a\x01\0\x01\0";
        let webp = b"RIFF\x24\0\0\0WEBPVP8 ";
        assert_eq!(mime(Path::new("a.png"), png), Some("image/png"));
        assert_eq!(mime(Path::new("a.png"), jpeg), Some("image/jpeg"), "l'extension a primé sur les octets");
        assert_eq!(mime(Path::new("a"), gif), Some("image/gif"));
        assert_eq!(mime(Path::new("a.webp"), webp), Some("image/webp"));
        assert_eq!(mime(Path::new("logo.SVG"), b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), Some("image/svg+xml"));
        assert_eq!(mime(Path::new("a.png"), b"pas une image"), None);
    }
}
