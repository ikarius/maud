//! The status bar (C82, C83): the file being read, and what one reads in it.

use maud_doc::lang::{Lang, tr};
use std::path::Path;
use std::time::{Duration, SystemTime};

use gpui::{
    Context, Corners, InteractiveElement, IntoElement, ParentElement, Pixels, Styled, div, prelude::FluentBuilder, px,
    rgb,
};
use maud_doc::{Block, Document};

use super::{Reader, TOC_WIDTH};

/// The height of the bar, twice that of its text (C83, C84); the page
/// reserves at least as much at the bottom, so that it does not cover the
/// last line.
pub(super) fn status_height(size: f32) -> f32 {
    (size * 2.).round()
}

/// The modification date is restated every 30 s (C83).
pub(super) const STATUS_TICK: Duration = Duration::from_secs(30);

/// What the bar says about the file, taken at each read (C82).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FileInfo {
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub bom: bool,
    pub endings: &'static str,
}

pub(super) fn file_info(path: &Path) -> Option<FileInfo> {
    let bytes = std::fs::read(path).ok()?;
    let meta = std::fs::metadata(path).ok()?;
    Some(FileInfo {
        size: meta.len(),
        modified: meta.modified().ok(),
        bom: bytes.starts_with(&[0xef, 0xbb, 0xbf]),
        endings: endings(&bytes),
    })
}

/// `LF`, `CRLF`, or `mixte` (`mixed`) if there are both; without a line ending, `LF`.
fn endings(bytes: &[u8]) -> &'static str {
    let crlf = bytes.windows(2).filter(|w| w == b"\r\n").count();
    let lf = bytes.iter().filter(|&&b| b == b'\n').count() - crlf;
    match (crlf, lf) {
        (0, _) => "LF",
        (_, 0) => "CRLF",
        _ => maud_doc::lang::tr("mixte", "mixed"),
    }
}

/// In powers of 1000, like Files: `512 o`, `7,5 Ko`, `1,2 Mo` (`512 B`, `7.5 KB`, `1.2 MB`).
fn size_label(n: u64) -> String {
    let fr = maud_doc::lang::current() == Lang::Fr;
    let one =
        |v: f64, unit: &str| if fr { format!("{v:.1} {unit}").replace('.', ",") } else { format!("{v:.1} {unit}") };
    match n {
        0..1000 => maud_doc::tr!("{n} o", "{n} B"),
        1000..1_000_000 => one(n as f64 / 1e3, tr("Ko", "KB")),
        _ => one(n as f64 / 1e6, tr("Mo", "MB")),
    }
}

/// The words read: excluding front matter, code, diagrams and formulas.
fn words(doc: &Document) -> usize {
    let skipped: Vec<usize> = doc
        .flat()
        .into_iter()
        .filter_map(|b| match b {
            Block::Code { leaf, .. } | Block::Mermaid { leaf } | Block::Math { leaf } => Some(*leaf),
            _ => None,
        })
        .collect();
    doc.leaves
        .iter()
        .enumerate()
        .skip(doc.front_matter)
        .filter(|(i, _)| !skipped.contains(i))
        .map(|(_, l)| l.text.content.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count())
        .sum()
}

/// `2 140`: thousands separated by a narrow no-break space; in English,
/// by a comma (C118).
fn thousands(n: usize) -> String {
    let sep = tr("\u{202f}", ",");
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// `2 140 mots · ~10 min` (`2,140 words · ~10 min`), at 230 words per minute, rounded up.
fn reading(words: usize) -> String {
    match words {
        0 => String::new(),
        1 => tr("1 mot · ~1 min", "1 word · ~1 min").into(),
        n => maud_doc::tr!("{} mots · ~{} min", "{} words · ~{} min", thousands(n), n.div_ceil(230)),
    }
}

/// "just now", then "N min / h / days / months / years ago".
fn ago(modified: SystemTime, now: SystemTime) -> String {
    let s = now.duration_since(modified).unwrap_or_default().as_secs();
    let (n, unit) = match s {
        0..60 => return tr("modifié à l'instant", "modified just now").into(),
        60..3600 => (s / 60, "min"),
        3600..86_400 => (s / 3600, "h"),
        86_400..2_592_000 => (s / 86_400, tr("j", if s / 86_400 > 1 { "days" } else { "day" })),
        2_592_000..31_536_000 => (s / 2_592_000, tr("mois", if s / 2_592_000 > 1 { "months" } else { "month" })),
        _ => (s / 31_536_000, if s / 31_536_000 > 1 { tr("ans", "years") } else { tr("an", "year") }),
    };
    maud_doc::tr!("modifié il y a {n} {unit}", "modified {n} {unit} ago")
}

/// The path, `~/` for the home folder.
fn home_relative(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

impl Reader {
    /// The text of the bar: on the left the file and what one reads in it, on
    /// the right what is known about it (C82, C83).
    pub(super) fn status_texts(&self) -> (String, String) {
        let mut left = Vec::new();
        if let Some(path) = &self.path {
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            left.push(home_relative(path, home.as_deref()));
        }
        if let Some(i) = self.current_heading() {
            left.push(self.doc.toc()[i].text.to_string());
        }
        let max = f32::from(self.scroll.max_offset().height);
        let percent = if max <= 0. {
            100
        } else {
            (f32::from(-self.scroll.offset().y) / max * 100.).clamp(0., 100.).round() as u32
        };
        left.push(maud_doc::tr!("{percent} %", "{percent}%"));

        let mut right = Vec::new();
        if self.zoom != 10 {
            right.push(maud_doc::tr!("zoom {} %", "zoom {}%", self.zoom * 10));
        }
        let reading = reading(words(&self.doc));
        if !reading.is_empty() {
            right.push(reading);
        }
        if let Some(f) = &self.file {
            right.push(size_label(f.size));
            right.push(format!("{} · {}", if f.bom { "UTF-8 BOM" } else { "UTF-8" }, f.endings));
            if let Some(m) = f.modified {
                right.push(ago(m, SystemTime::now()));
            }
        }
        (left.join("  ·  "), right.join("  ·  "))
    }

    /// The bar, stuck to the bottom; with the table open, to its right (C83).
    pub(super) fn status_bar(&self, round: Corners<Pixels>, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.base.palette;
        let (left, right) = self.status_text.clone();
        div()
            .id("status")
            .debug_selector(|| "status".into())
            .occlude()
            .absolute()
            .bottom_0()
            .right_0()
            .left(px(if self.toc { TOC_WIDTH } else { 0. }))
            .h(px(status_height(self.base.status_size)))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(24.))
            .border_t_1()
            .border_color(rgb(p.rule))
            // A light grey, that of code blocks, in both themes.
            .bg(rgb(p.code_background))
            // The corners of the window: the left one belongs to the table when
            // it is open.
            .rounded_br(round.bottom_right)
            .when(!self.toc, |d| d.rounded_bl(round.bottom_left))
            // The configured size, not the zoomed one.
            .text_size(px(self.base.status_size))
            .text_color(rgb(p.muted))
            .child(div().debug_selector(|| "status-left".into()).flex_1().min_w(px(0.)).truncate().child(left))
            .child(div().flex_none().whitespace_nowrap().child(right))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // C82 — what the bar says about the file.
    #[test]
    fn c82_file_labels() {
        assert_eq!(home_relative(Path::new("/home/x/notes/a.md"), Some(Path::new("/home/x"))), "~/notes/a.md");
        assert_eq!(home_relative(Path::new("/srv/a.md"), Some(Path::new("/home/x"))), "/srv/a.md");
        assert_eq!([size_label(512), size_label(7_480), size_label(1_234_567)], ["512 o", "7,5 Ko", "1,2 Mo"]);
        assert_eq!([size_label(999), size_label(1000)], ["999 o", "1,0 Ko"], "1000-byte boundary");
        assert_eq!(
            [endings(b"a\nb\n"), endings(b"a\r\nb\r\n"), endings(b"a\r\nb\n"), endings(b"a")],
            ["LF", "CRLF", "mixte", "LF"]
        );
        let dir = std::env::temp_dir().join(format!("maud-status-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bom = dir.join("bom.md");
        std::fs::write(&bom, b"\xef\xbb\xbf# T\r\n").unwrap();
        let info = file_info(&bom).unwrap();
        assert_eq!((info.size, info.bom, info.endings), (8, true, "CRLF"));
        std::fs::write(&bom, b"# T\n").unwrap();
        assert!(!file_info(&bom).unwrap().bom, "BOM seen without a BOM");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn c82_words_and_reading_time() {
        let doc = maud_doc::parse(
            "---\ntitre: un deux\n---\n\nUn deux trois, quatre !\n\n```rust\nfn code() {}\n```\n\n$$x + y$$\n\n```mermaid\ngraph TD\nA --> B\n```\n\n- cinq",
        );
        assert_eq!(words(&doc), 5, "front matter, code, formula or diagram counted");
        assert_eq!(
            [reading(0), reading(1), reading(230), reading(231), reading(2140)],
            ["", "1 mot · ~1 min", "230 mots · ~1 min", "231 mots · ~2 min", "2\u{202f}140 mots · ~10 min"]
        );
        assert_eq!(reading(1_234_567), "1\u{202f}234\u{202f}567 mots · ~5368 min", "each thousand separated");
    }

    #[test]
    fn c82_modified_ago() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000_000);
        let at = |s: u64| ago(now - Duration::from_secs(s), now);
        assert_eq!(
            [at(5), at(150), at(7_200), at(3 * 86_400), at(70 * 86_400), at(400 * 86_400), at(800 * 86_400)],
            [
                "modifié à l'instant",
                "modifié il y a 2 min",
                "modifié il y a 2 h",
                "modifié il y a 3 j",
                "modifié il y a 2 mois",
                "modifié il y a 1 an",
                "modifié il y a 2 ans"
            ]
        );
    }

    // C118 — in English, numbers and units follow the language.
    #[test]
    fn c118_english_numbers() {
        maud_doc::lang::set_local(Some(Lang::En));
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000_000);
        let got = (
            reading(1_234_567),
            reading(1),
            size_label(512),
            size_label(7_480),
            ago(now - Duration::from_secs(7_200), now),
            ago(now, now),
        );
        maud_doc::lang::set_local(None);
        assert_eq!(
            got,
            (
                "1,234,567 words · ~5368 min".into(),
                "1 word · ~1 min".into(),
                "512 B".into(),
                "7.5 KB".into(),
                "modified 2 h ago".into(),
                "modified just now".into()
            )
        );
    }
}
