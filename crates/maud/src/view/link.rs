//! Where a link leads, said in a corner of the page while the mouse rests on
//! it (C176–C182).

use std::path::Path;

use gpui::{
    Context, ParentElement, Pixels, Point, SharedString, Size, Styled, TextRun, Window, div, font, prelude::*, px, rgb,
};
use maud_doc::{WIKI, percent_decode, resolve};

use super::{Reader, TOC_WIDTH, is_external, is_markdown, status};

/// How long the mouse rests on a link before its label shows (C176).
pub(super) const LINK_AFTER: std::time::Duration = std::time::Duration::from_millis(300);

/// Between the label and the edges of the page; between its text and its own.
const INSET: f32 = 8.;

/// No label is wider than this many characters: what is beyond is not measured.
const LONGEST: usize = 1000;

/// The link under the mouse, and its label once the mouse has rested on it.
pub(super) struct Hover {
    url: String,
    /// The document it belongs to.
    doc: usize,
    /// The mouse is in the corner of the label, which goes to the other (C181).
    aside: bool,
    pub(super) label: Option<Destination>,
    _task: gpui::Task<()>,
}

/// What a label says: `scheme` and `lead` in ink, then `rest`, muted.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Destination {
    pub(super) scheme: &'static str,
    /// Too long, it loses its start: the end tells the domain or the file.
    pub(super) lead: String,
    /// Too long, it loses its end, unless the link is `dead`.
    pub(super) rest: String,
    /// A click does not follow the link: `rest` says why, whole.
    dead: bool,
}

impl Destination {
    fn new(lead: &str, rest: &str) -> Self {
        let skip = lead.chars().count().saturating_sub(LONGEST);
        Destination {
            scheme: "",
            lead: lead.chars().skip(skip).map(shown).collect(),
            rest: rest.chars().take(LONGEST).map(shown).collect(),
            dead: false,
        }
    }

    /// A heading or a note of this document, by its text.
    fn text(kind: &str, text: &str) -> Self {
        let text = text.chars().take(LONGEST).map(shown_in_text).collect::<String>();
        Destination { rest: format!(" {text}"), ..Destination::new(kind, "") }
    }

    /// A file or a note, and its heading if there is one.
    fn at(file: &str, anchor: Option<&str>) -> Self {
        let anchor = anchor.filter(|a| !a.is_empty()).map(|a| format!(" § {}", percent_decode(a)));
        Destination::new(file, &anchor.unwrap_or_default())
    }

    /// A link a click does not follow, and why (C179).
    fn dead(link: &str, why: &str) -> Self {
        let why = maud_doc::tr!(" : {why}", ": {why}");
        Destination { dead: true, ..Destination::new(&percent_decode(link), &why) }
    }

    /// `http(s)://…`: the host the browser goes to, then the rest (C177).
    fn web(url: &str) -> Self {
        // As a browser reads it: without tabs or line breaks, `\` like `/`,
        // and as many of them as one likes before the host.
        let url: String = url.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
        let (scheme, after) = url.split_once("://").unwrap_or(("", &url));
        let after = after.trim_start_matches(['/', '\\']);
        let (authority, rest) = after.split_at(after.find(['/', '?', '#', '\\']).unwrap_or(after.len()));
        // `https://github.com@evil.com` goes to evil.com.
        let host = authority.rsplit('@').next().unwrap_or(authority);
        if host.is_empty() {
            return Destination::new(&url, "");
        }
        // `https://setup.md` is a site, not the file `setup.md`.
        let name = host.split(':').next().unwrap_or(host).trim_end_matches('.');
        let scheme = if scheme.eq_ignore_ascii_case("http") {
            "http://"
        } else if is_markdown(Path::new(name)) {
            "https://"
        } else {
            ""
        };
        Destination { scheme, ..Destination::new(host, if rest == "/" { "" } else { rest }) }
    }

    /// `mailto:`: everyone the message would go to, copies included (C178).
    fn mail(url: &str) -> Self {
        let to = url.split_once(':').map_or(url, |(_, to)| to);
        let (to, query) = to.split_once('?').unwrap_or((to, ""));
        let copies = query.split('&').filter_map(|field| {
            let (key, value) = field.split_once('=')?;
            let key = percent_decode(key);
            ["to", "cc", "bcc"].iter().any(|k| key.eq_ignore_ascii_case(k)).then_some(value)
        });
        let all: Vec<_> = std::iter::once(to).chain(copies).map(percent_decode).filter(|a| !a.is_empty()).collect();
        match all.split_first() {
            Some((first, others)) => {
                Destination::new(first, &others.iter().map(|a| format!(", {a}")).collect::<String>())
            }
            None => Destination::new(url, ""),
        }
    }

    /// `lead` and `rest` as they fit in `width` (C177, C179).
    fn fit(&self, width: f32, measure: &dyn Fn(&str) -> f32) -> (String, String) {
        let width = width - measure(self.scheme);
        if self.dead {
            let rest = cut(&self.rest, width - measure("…"), false, measure);
            (cut(&self.lead, width - measure(&rest), true, measure), rest)
        } else {
            // At least the `…` of the rest has its place.
            let kept = if self.rest.is_empty() { 0. } else { measure("…").min(measure(&self.rest)) };
            let lead = cut(&self.lead, width - kept, true, measure);
            let rest = cut(&self.rest, width - measure(&lead), false, measure);
            (lead, rest)
        }
    }
}

/// `s` in `width`: what does not fit goes, from the start or from the end.
fn cut(s: &str, width: f32, from_start: bool, measure: &dyn Fn(&str) -> f32) -> String {
    if s.is_empty() || measure(s) <= width {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let kept = |n: usize| -> String {
        if from_start {
            std::iter::once('…').chain(chars[chars.len() - n..].iter().copied()).collect()
        } else {
            chars[..n].iter().copied().chain(std::iter::once('…')).collect()
        }
    };
    let (mut fits, mut over) = (0, chars.len());
    while over - fits > 1 {
        let n = (fits + over) / 2;
        if measure(&kept(n)) <= width { fits = n } else { over = n }
    }
    kept(fits)
}

/// A character of an address or a name, shown if it hides, or reorders others
/// (C182).
fn shown(c: char) -> char {
    let hides = c.is_control()
        || c.is_whitespace() && c != ' '
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}');
    if hides { '\u{fffd}' } else { c }
}

/// The same in a text on one line: emoji and some scripts need the characters
/// that join or choose a shape (C182).
fn shown_in_text(c: char) -> char {
    match c {
        '\n' => ' ',
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '\u{fffd}',
        c if c.is_control() => '\u{fffd}',
        c => c,
    }
}

/// A scheme before `:`, `file` aside; one letter is not one.
fn has_other_scheme(url: &str) -> bool {
    url.split_once(':').is_some_and(|(s, _)| {
        s.len() > 1
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && !s.eq_ignore_ascii_case("file")
    })
}

impl Reader {
    /// The mouse is at `at` in the page: the link under it, if it changed, gets
    /// its label after `LINK_AFTER` (C176).
    pub(super) fn point_at(&mut self, at: Point<Pixels>, view: Size<Pixels>, cx: &mut Context<Self>) {
        let url = if self.dragging || self.layouts.is_empty() { None } else { self.link_at(at) };
        let Some(url) = url else { return self.leave_link(cx) };
        let aside = self.in_label_corner(at, view);
        if let Some(h) = self.hover.as_mut().filter(|h| h.url == url) {
            if h.aside != aside {
                h.aside = aside;
                cx.notify();
            }
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LINK_AFTER).await;
            this.update(cx, |r, cx| {
                if let Some(url) = r.hover.as_ref().map(|h| h.url.clone()) {
                    let label = r.destination(&url);
                    r.hover.iter_mut().for_each(|h| h.label = Some(label.clone()));
                    cx.notify();
                }
            })
            .ok();
        });
        self.hover = Some(Hover { url, doc: self.doc_gen, aside, label: None, _task: task });
        // The cursor is decided when painting (C67).
        cx.notify();
    }

    /// The mouse is no longer on a link of the page.
    pub(super) fn leave_link(&mut self, cx: &mut Context<Self>) {
        if self.hover.take().is_some() {
            cx.notify();
        }
    }

    /// The page moved or changed under the still mouse: its link is no longer
    /// `url`, the one now under the mouse (C180).
    pub(super) fn left_link(&self, url: Option<&str>) -> bool {
        self.hover.as_ref().is_some_and(|h| Some(h.url.as_str()) != url || h.doc != self.doc_gen)
    }

    /// Where a click on `url` leads (C177, C178), or why it leads nowhere
    /// (C179): decided in the order of `mouse_up`.
    fn destination(&self, url: &str) -> Destination {
        use maud_doc::lang::tr;
        let missing = tr("introuvable", "not found");
        if url.is_empty() {
            return Destination::new(tr("lien vide", "empty link"), "");
        }
        if is_external(url) {
            let mail = url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:"));
            return if mail { Destination::mail(url) } else { Destination::web(url) };
        }
        let (file, anchor) = url.split_once('#').map_or((url, None), |(f, a)| (f, Some(a)));
        if let Some(name) = file.strip_prefix(WIKI)
            && self.vault().is_some()
        {
            return Destination::at(name, anchor);
        }
        if self.markdown_link(url).is_some() {
            return Destination::at(&percent_decode(file), anchor);
        }
        if let (true, Some(fragment)) = (file.is_empty(), anchor) {
            let Some(leaf) = self.doc.target(fragment) else { return Destination::dead(url, missing) };
            let heading = self.doc.toc().iter().any(|e| e.leaf == leaf);
            return Destination::text(if heading { "§" } else { tr("note", "note") }, &self.doc.text(leaf).content);
        }
        if has_other_scheme(url) {
            return Destination::dead(url, tr("lien non suivi", "link not followed"));
        }
        match resolve(file, &self.dir) {
            maud_doc::ImageSrc::Local(path) if !path.exists() => Destination::dead(file, missing),
            _ => Destination::dead(file, tr("Maud n'ouvre que le Markdown", "Maud only opens Markdown")),
        }
    }

    /// The left edge of the page, and the height of what lies under it.
    fn page_corner(&self) -> (f32, f32) {
        let left = if self.toc { TOC_WIDTH } else { 0. };
        let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
        (left, bottom)
    }

    /// The mouse is where the label goes, at the bottom left (C181).
    fn in_label_corner(&self, mouse: Point<Pixels>, view: Size<Pixels>) -> bool {
        let (left, bottom) = self.page_corner();
        let low = f32::from(view.height) - bottom - 2. * INSET - self.base.status_size * 2.5;
        f32::from(mouse.y) > low && f32::from(mouse.x) < (left + f32::from(view.width)) / 2.
    }

    /// The label, at the bottom left of the page; at the right when the mouse
    /// is in that corner (C181). It takes no mouse event: what it covers stays
    /// clickable.
    pub(super) fn link_label(&self, window: &Window) -> Option<gpui::Div> {
        let hover = self.hover.as_ref()?;
        let label = hover.label.as_ref()?;
        let (p, size) = (self.base.palette, self.base.status_size);
        let (left, bottom) = self.page_corner();
        // At most half of the page: on the other side, it is never under the mouse.
        let room = (f32::from(window.viewport_size().width) - left) / 2. - 2. * INSET;
        let body = font(self.look.body.clone());
        let measure = |s: &str| {
            let run = TextRun {
                len: s.len(),
                font: body.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(SharedString::from(s.to_owned()), px(size), &[run], None);
            f32::from(line.width).ceil()
        };
        // Its inner margins and its border.
        let (lead, rest) = label.fit(room - 2. * INSET - 2., &measure);
        Some(
            div()
                .debug_selector(|| "link-label".into())
                .absolute()
                .bottom(px(bottom + INSET))
                .map(|d| if hover.aside { d.right(px(2. * INSET)) } else { d.left(px(left + INSET)) })
                .flex()
                .whitespace_nowrap()
                .px(px(INSET))
                .py(px(3.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(p.rule))
                .bg(rgb(p.code_background))
                .text_size(px(size))
                .line_height(gpui::relative(1.4))
                .child(div().flex_none().text_color(rgb(p.ink)).child(format!("{}{lead}", label.scheme)))
                .when(!rest.is_empty(), |d| d.child(div().flex_none().text_color(rgb(p.muted)).child(rest))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(url: &str) -> (String, String) {
        let d = Destination::web(url);
        (format!("{}{}", d.scheme, d.lead), d.rest)
    }

    // C177 — the host the browser goes to, then the rest.
    #[test]
    fn c177_web_address() {
        let cases = [
            ("https://github.com/ikarius/maud?a=1#b", "github.com", "/ikarius/maud?a=1#b"),
            ("https://x.org/", "x.org", ""),
            ("https://x.org", "x.org", ""),
            ("HTTPS://x.org:8443/a", "x.org:8443", "/a"),
            ("http://x.org/a", "http://x.org", "/a"),
            ("https://github.com@evil.com/a", "evil.com", "/a"),
            ("https://github.com:p@b@evil.com", "evil.com", ""),
            ("https://evil.com?@github.com", "evil.com", "?@github.com"),
            ("https://evil.com#@github.com", "evil.com", "#@github.com"),
            ("https://evil.com\\@github.com", "evil.com", "\\@github.com"),
            ("https://evil.com/@github.com", "evil.com", "/@github.com"),
        ];
        for (url, lead, rest) in cases {
            assert_eq!(web(url), (lead.into(), rest.into()), "{url}");
        }
    }

    // C177 — what a browser skips before the host is skipped; without a host,
    // the whole address.
    #[test]
    fn c177_skipped_before_the_host() {
        for url in
            ["https:///evil.com/x", "https://\\/evil.com/x", "https://\t/\nevil.c\rom/x", "https:////a@evil.com/x"]
        {
            assert_eq!(web(url), ("evil.com".into(), "/x".into()), "{url:?}");
        }
        for url in ["https://", "https:///", "https://a@", "https://?q"] {
            assert_eq!(web(url), (url.into(), String::new()), "{url:?}");
        }
    }

    // C177 — a site that would pass for a Markdown file says `https://`.
    #[test]
    fn c177_site_named_like_a_file() {
        for host in ["setup.md", "SETUP.MD", "setup.md:443", "setup.md."] {
            assert_eq!(web(&format!("https://{host}/a")), (format!("https://{host}"), "/a".into()));
        }
        assert_eq!(web("https://x.org/setup.md"), ("x.org".into(), "/setup.md".into()), "témoin");
    }

    // C177, C179 — one unit per character: what is cut, and on which side.
    #[test]
    fn c177_c179_what_is_cut() {
        let count = |s: &str| s.chars().count() as f32;
        let fit = |d: Destination, width: f32| d.fit(width, &count);
        let site = || Destination::web("http://github.com.evil.org/abcdef");
        assert_eq!(fit(site(), 33.), ("github.com.evil.org".into(), "/abcdef".into()), "tient : rien de coupé");
        assert_eq!(fit(site(), 30.), ("github.com.evil.org".into(), "/ab…".into()), "fin de l'adresse");
        assert_eq!(fit(site(), 16.), ("…vil.org".into(), "…".into()), "hôte");
        let dead = Destination::dead("dossier/très/long.md", "non");
        assert_eq!(fit(dead, 14.), ("…long.md".into(), dead_reason()), "raison coupée");
    }

    fn dead_reason() -> String {
        maud_doc::tr!(" : {}", ": {}", "non")
    }

    // C178 — everyone the message would go to.
    #[test]
    fn c178_recipients() {
        let cases = [
            ("mailto:a@b.c?subject=x", "a@b.c", ""),
            ("mailto:a@b.c?subject=x&cc=d@e.f&%42cc=g%40h.i", "a@b.c", ", d@e.f, g@h.i"),
            ("mailto:?to=a@b.c", "a@b.c", ""),
            ("mailto:?subject=x", "mailto:?subject=x", ""),
        ];
        for (url, lead, rest) in cases {
            let d = Destination::mail(url);
            assert_eq!((d.lead.as_str(), d.rest.as_str()), (lead, rest), "{url}");
        }
    }

    // C182 — a character that hides or reorders the others is shown.
    #[test]
    fn c182_invisible_characters_are_shown() {
        for c in "\u{202e}\u{2066}\u{200b}\u{200d}\u{200f}\u{ad}\u{feff}\u{7}\u{61c}\u{a0}\u{2028}\u{34f}\u{3164}\u{2800}\u{fe0f}\u{e0041}".chars() {
            assert_eq!(web(&format!("https://x{c}.org/a{c}b")), ("x\u{fffd}.org".into(), "/a\u{fffd}b".into()), "{c:?}");
        }
        assert_eq!(web("https://é.org/ü—ñ"), ("é.org".into(), "/ü—ñ".into()), "témoin");
        // In a heading, those emoji and Persian need stay.
        let family = "👨\u{200d}👩 ❤\u{fe0f} می\u{200c}شود";
        assert_eq!(Destination::text("§", family).rest, format!(" {family}"));
        assert_eq!(Destination::text("§", "a\nb\u{202e}c\u{7}").rest, " a b\u{fffd}c\u{fffd}");
    }

    // C179 — a scheme Maud does not follow is not taken for a file, nor a file
    // for a scheme.
    #[test]
    fn c179_schemes() {
        for url in ["ftp://x", "javascript:alert(1)", "obsidian://open", "tel:123"] {
            assert!(has_other_scheme(url), "{url}");
        }
        for url in ["a.md", "file:///a.md", "dossier/a:b.md", "c:x", "a b:c.md", "1a:b"] {
            assert!(!has_other_scheme(url), "{url}");
        }
    }
}
