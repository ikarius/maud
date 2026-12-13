//! Copying an image to the clipboard (C137). gpui 0.2.2 only reads images from
//! the Wayland clipboard: it offers nothing but text when writing. The image
//! goes through `wl-copy` (wl-clipboard), with its original bytes and type.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

/// What puts bytes of a MIME type on the clipboard: `wl-copy` in the
/// application; the tests put a recorder in its place.
pub(super) type Clipboard = Arc<dyn Fn(&str, &[u8]) -> Result<(), String> + Send + Sync>;

/// `wl-copy --type <mime>`, the bytes on its standard input. It keeps serving
/// the clipboard in the background once it has read them.
pub(super) fn wl_copy() -> Clipboard {
    through(PathBuf::from("wl-copy"))
}

/// The same through `program`, which the tests replace by a fake `wl-copy`.
fn through(program: PathBuf) -> Clipboard {
    Arc::new(move |mime, bytes| {
        let mut child = Command::new(&program)
            .args(["--type", mime])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("wl-copy: {e}"))?;
        let written = child.stdin.take().map(|mut stdin| stdin.write_all(bytes));
        let status = child.wait().map_err(|e| format!("wl-copy: {e}"))?;
        match written {
            Some(Ok(())) if status.success() => Ok(()),
            Some(Err(e)) => Err(format!("wl-copy: {e}")),
            _ => Err(format!("wl-copy: {status}")),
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

    /// A fake `wl-copy`, a shell script with `body`, in a folder of its own.
    fn fake(name: &str, body: &str) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("maud-wl-copy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("wl-copy");
        std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        (dir, program)
    }

    // C140 — wl-copy gets the type and the bytes; one that exits in error, or
    // is not there, is a failure that names it.
    #[test]
    fn c140_wl_copy_success_and_failures() {
        let (dir, program) =
            fake("ok", "printf '%s ' \"$@\" > \"$(dirname \"$0\")/args\"; cat > \"$(dirname \"$0\")/got\"");
        let bytes = b"\x89PNG\r\n\x1a\n quelques octets".to_vec();
        assert_eq!(through(program)("image/png", &bytes), Ok(()));
        assert_eq!(std::fs::read(dir.join("got")).unwrap() == bytes, true, "octets reçus différents");
        assert_eq!(std::fs::read_to_string(dir.join("args")).unwrap(), "--type image/png ");
        let (bad, program) = fake("exit", "cat > /dev/null; exit 1");
        let refused = through(program)("image/png", &bytes);
        assert!(refused.as_ref().is_err_and(|e| e.contains("wl-copy")), "statut non nul accepté : {refused:?}");
        let absent = through(dir.join("absent"))("image/png", &bytes);
        assert!(absent.as_ref().is_err_and(|e| e.contains("wl-copy")), "programme absent accepté : {absent:?}");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&bad).ok();
    }

    // C140 — a file that is no known image does not go: the clipboard is not
    // called, and the error says why.
    #[test]
    fn c140_unknown_format_refused() {
        let dir = std::env::temp_dir().join(format!("maud-put-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.png");
        std::fs::write(&path, "pas une image").unwrap();
        let called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let c = called.clone();
        let clipboard: Clipboard = Arc::new(move |_, _| {
            c.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        });
        let put = put(&path, &clipboard);
        assert!(put.as_ref().is_err_and(|e| e.contains("format d'image inconnu")), "format inconnu accepté : {put:?}");
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst), "le presse-papiers a reçu un fichier inconnu");
        std::fs::remove_dir_all(&dir).ok();
    }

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
