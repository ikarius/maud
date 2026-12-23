//! C13 — font fallback; C45 — theme palette.

use gpui::WindowAppearance;
use maud_doc::AlertKind;
use maud_doc::syntax::Token;

use super::*;
use crate::config::{Config, Mode};

fn picker() -> FontPicker {
    let installed = ["Inter", "Noto Sans", "Noto Sans Mono", "Fira Code"].map(String::from);
    FontPicker::new(installed, |c| {
        Some(match c {
            Category::Sans => "Noto Sans".into(),
            Category::Mono => "Noto Sans Mono".into(),
        })
    })
}

// C13 — an installed font is not replaced.
#[test]
fn c13_installed_font_is_kept() {
    assert_eq!(picker().pick("Fira Code", Category::Mono), ("Fira Code".into(), None));
}

// C13 — missing: the system font of the same category, warned about once.
#[test]
fn c13_missing_font_falls_back_by_category_and_warns_once() {
    let mut p = picker();
    let (code, warning) = p.pick("JetBrains Mono", Category::Mono);
    assert_eq!(code, "Noto Sans Mono", "le code garde une police à chasse fixe");
    assert_eq!(
        warning.as_deref(),
        Some("police « JetBrains Mono » introuvable : « Noto Sans Mono » (monospace du système) à la place")
    );
    assert_eq!(p.pick("JetBrains Mono", Category::Mono), ("Noto Sans Mono".into(), None), "une seule fois");
    assert_eq!(p.pick("Inter Display", Category::Sans).0, "Noto Sans");
}

// C13 — with no known system font, the requested family stays, with a warning.
#[test]
fn c13_no_system_font_keeps_request_and_warns() {
    let mut p = FontPicker::new(["Inter".to_string()], |_| Some("Absente Mono".into()));
    let (family, warning) = p.pick("JetBrains Mono", Category::Mono);
    assert_eq!(family, "JetBrains Mono");
    assert!(warning.is_some_and(|w| w.contains("aucune police monospace")));
}

// C13 — the resolved configuration: code in monospace, body and headings in sans.
#[test]
fn c13_look_resolves_each_face_in_its_category() {
    let (look, warnings) = Look::new(&Config::default(), &mut picker(), WindowAppearance::Light);
    assert_eq!(look.body, "Inter");
    assert_eq!(look.heading, "Inter", "titre sans sa police : celle du corps");
    assert_eq!(look.code, "Noto Sans Mono");
    assert_eq!(warnings.len(), 1, "le titre par défaut absent ne se signale pas : {warnings:?}");
}

// C45 — light and dark force their palette; auto follows the system.
#[test]
fn c45_mode_picks_its_palette() {
    for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
        assert_eq!(palette(Mode::Light, appearance), &LIGHT);
        assert_eq!(palette(Mode::Dark, appearance), &DARK);
    }
    assert_eq!(palette(Mode::Auto, WindowAppearance::Light), &LIGHT);
    assert_eq!(palette(Mode::Auto, WindowAppearance::VibrantLight), &LIGHT);
    assert_eq!(palette(Mode::Auto, WindowAppearance::Dark), &DARK);
    assert_eq!(palette(Mode::Auto, WindowAppearance::VibrantDark), &DARK);
}

// C45 — the dark palette really is dark: dark background, light text, and every
// token, link and alert stands out from the background.
#[test]
fn c45_dark_palette_is_dark_and_readable() {
    let lum = |c: u32| 0.299 * ((c >> 16) & 0xff) as f32 + 0.587 * ((c >> 8) & 0xff) as f32 + 0.114 * (c & 0xff) as f32;
    for (p, dark) in [(&LIGHT, false), (&DARK, true)] {
        assert_eq!(lum(p.background) < 128., dark);
        assert_eq!(lum(p.ink) > 128., dark);
        let mut fg = vec![p.link, p.muted];
        fg.extend(
            [
                Token::Keyword,
                Token::String,
                Token::Function,
                Token::Type,
                Token::Constant,
                Token::Tag,
                Token::Added,
                Token::Removed,
            ]
            .map(|t| p.token(t)),
        );
        fg.extend(
            [AlertKind::Note, AlertKind::Tip, AlertKind::Important, AlertKind::Warning, AlertKind::Caution]
                .map(|k| p.alert(k)),
        );
        for c in fg {
            assert!((lum(c) - lum(p.background)).abs() > 60., "{c:06x} trop proche du fond {:06x}", p.background);
        }
    }
    assert_ne!(DARK.token(Token::Added), DARK.token(Token::Removed));
}

// Out-of-range values brought back to readable ones.
#[test]
fn look_clamps_unreadable_values() {
    let cases: [(fn(&mut Config, f32), fn(&Look) -> f32, f32, f32); 14] = [
        (|c, v| c.fonts.toc.size = v, |l| l.toc_size, 0., 8.),
        (|c, v| c.fonts.toc.size = v, |l| l.toc_size, 500., 48.),
        (|c, v| c.fonts.status.size = v, |l| l.status_size, 0., 8.),
        (|c, v| c.fonts.status.size = v, |l| l.status_size, 500., 48.),
        (|c, v| c.fonts.body.size = v, |l| l.body_size, 0., 8.),
        (|c, v| c.fonts.body.size = v, |l| l.body_size, 500., 48.),
        (|c, v| c.fonts.heading.weight = v, |l| l.heading_weight, 0., 100.),
        (|c, v| c.fonts.heading.weight = v, |l| l.heading_weight, 2000., 900.),
        (|c, v| c.fonts.code.size = v, |l| l.code_size, 0., 8.),
        (|c, v| c.fonts.code.size = v, |l| l.code_size, 500., 48.),
        (|c, v| c.layout.max_width = v, |l| l.max_width, 0., 20.),
        (|c, v| c.layout.max_width = v, |l| l.max_width, 5000., 400.),
        (|c, v| c.layout.line_height = v, |l| l.line_height, 0., 1.),
        (|c, v| c.layout.line_height = v, |l| l.line_height, 10., 3.),
    ];
    for (set, get, value, want) in cases {
        let mut c = Config::default();
        set(&mut c, value);
        let (look, warnings) = Look::new(&c, &mut picker(), WindowAppearance::Light);
        assert_eq!(get(&look), want, "{value}");
        assert!(warnings.iter().any(|w| w.contains("hors de")), "borne appliquée sans le dire : {warnings:?}");
    }
}

// C12 refusal — a non-finite value takes its default and says so; control: an ordinary value applies.
#[test]
fn c12_non_finite_values_take_their_default() {
    let cases: [(fn(&mut Config, f32), fn(&Look) -> f32, f32); 7] = [
        (|c, v| c.fonts.toc.size = v, |l| l.toc_size, 14.),
        (|c, v| c.fonts.status.size = v, |l| l.status_size, 13.),
        (|c, v| c.fonts.body.size = v, |l| l.body_size, 16.),
        (|c, v| c.fonts.heading.weight = v, |l| l.heading_weight, 650.),
        (|c, v| c.fonts.code.size = v, |l| l.code_size, 14.),
        (|c, v| c.layout.max_width = v, |l| l.max_width, 72.),
        (|c, v| c.layout.line_height = v, |l| l.line_height, 1.6),
    ];
    for (set, get, default) in cases {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut c = Config::default();
            set(&mut c, bad);
            let (look, warnings) = Look::new(&c, &mut picker(), WindowAppearance::Light);
            assert_eq!(get(&look), default, "{bad}");
            assert!(warnings.iter().any(|w| w.contains("pas un nombre fini")), "{warnings:?}");
        }
    }
    let mut c = Config::default();
    c.fonts.heading.weight = 800.;
    c.fonts.code.size = 12.;
    c.layout.line_height = 1.4;
    let (look, warnings) = Look::new(&c, &mut picker(), WindowAppearance::Light);
    assert_eq!((look.heading_weight, look.code_size, look.line_height), (800., 12., 1.4), "témoin");
    assert!(warnings.iter().all(|w| !w.contains("fini") && !w.contains("hors")));
}

// C13 — names that gpui advertises without having them do not count as installed.
#[test]
fn c13_gpui_phantoms_are_not_installed_fonts() {
    let gpui = ["Inter", "Helvetica", "Arial", ".ZedMono", "Noto Sans"].map(String::from);
    let installed: std::collections::HashSet<String> = ["Inter", "Noto Sans"].map(String::from).into();
    assert_eq!(real_fonts(gpui.clone(), Some(&installed)), ["Inter", "Noto Sans"]);
    assert_eq!(real_fonts(gpui, None), ["Inter"], "sans fontconfig, aucun nom de repli n'est sûr");
}

// C13 — a heading font explicitly requested but missing takes the body font, and says so.
#[test]
fn c13_missing_custom_heading_font_takes_body_and_warns() {
    let mut c = Config::default();
    c.fonts.heading.family = "Absente Serif".into();
    let (look, warnings) = Look::new(&c, &mut picker(), WindowAppearance::Light);
    assert_eq!(look.heading, "Inter");
    assert!(warnings.iter().any(|w| w.contains("Absente Serif")), "{warnings:?}");
}

// C13 — code asks fontconfig for `monospace`, the body for `sans-serif`.
#[test]
fn c13_fontconfig_patterns_keep_code_monospace() {
    assert_eq!(fc_pattern(Category::Mono), "monospace");
    assert_eq!(fc_pattern(Category::Sans), "sans-serif");
}

// C13 — fontconfig is queried only once per category.
#[test]
fn c13_system_answer_is_cached() {
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = calls.clone();
    let mut p = FontPicker::new(["Noto Sans Mono".to_string()], move |_| {
        counted.set(counted.get() + 1);
        Some("Noto Sans Mono".into())
    });
    for _ in 0..3 {
        p.pick("Absente Mono", Category::Mono);
    }
    assert_eq!(calls.get(), 1);
}

// C45 — each alert kind has its own color, in each palette.
#[test]
fn c45_alert_colors_by_kind() {
    let kinds = [AlertKind::Note, AlertKind::Tip, AlertKind::Important, AlertKind::Warning, AlertKind::Caution];
    assert_eq!(kinds.map(|k| LIGHT.alert(k)), [0x0969da, 0x1a7f37, 0x8250df, 0x9a6700, 0xcf222e]);
    assert_eq!(kinds.map(|k| DARK.alert(k)), [0x4493f8, 0x3fb950, 0xab7df8, 0xd29922, 0xf85149]);
}

/// The look of the reading mode for the configuration `toml`, without any of
/// its fonts installed, and its warnings.
fn reading(toml: &str) -> (Look, Vec<String>) {
    let (c, _) = crate::config::parse(std::path::Path::new("/c"), toml).unwrap();
    Look::new(&c, &mut picker(), WindowAppearance::Light).0.reading(&c)
}

// C167 — the reading mode names its own families, installed or not.
#[test]
fn c167_reading_look_names_the_embedded_families() {
    let (look, warnings) = reading("");
    assert_eq!(look.body, "Atkinson Hyperlegible Next");
    assert_eq!(look.heading, "Atkinson Hyperlegible Next");
    assert_eq!(look.code, "Atkinson Hyperlegible Mono");
    assert_eq!(look.heading_weight, 700., "titres : seule graisse grasse embarquée");
    assert!(warnings.is_empty(), "police embarquée dite introuvable : {warnings:?}");
}

// C167 — gpui's real text system (headless: no window, no display) finds the
// embedded fonts, regular and bold.
#[test]
fn c167_embedded_fonts_reach_the_text_system() {
    let ran = std::rc::Rc::new(std::cell::Cell::new(false));
    let done = ran.clone();
    gpui::Application::headless().run(move |cx| {
        let text = cx.text_system();
        embed_fonts(text).expect("polices embarquées");
        let names = text.all_font_names();
        for family in ["Atkinson Hyperlegible Next", "Atkinson Hyperlegible Mono"] {
            assert!(names.iter().any(|n| n == family), "{family} inconnue du moteur de texte");
            let regular = text.resolve_font(&gpui::font(family));
            let bold = text.resolve_font(&gpui::font(family).bold());
            assert_ne!(regular, bold, "{family} : pas de gras");
        }
        done.set(true);
        // From the loop: a `quit` before it starts is lost.
        cx.spawn(async move |cx| cx.update(|cx| cx.quit())).detach();
    });
    assert!(ran.get(), "le moteur de texte n'a pas été interrogé");
}

// C168 — the values of the mode, then those of `[reading]`; the ordinary look
// keeps its own.
#[test]
fn c168_reading_sizes() {
    let sizes = |l: &Look| (l.body_size, l.line_height, l.max_width);
    let other = "[fonts.body]\nsize = 12\n[layout]\nline_height = 1.2\nmax_width = 100\n";
    let (look, _) = reading(other);
    assert_eq!(sizes(&look), (20., 1.8, 60.));
    assert_eq!(look.code_size, 17.5);
    let (look, warnings) = reading("[reading]\nbody_size = 28\nline_height = 2\nmax_width = 45\n");
    assert_eq!(sizes(&look), (28., 2., 45.));
    assert!(warnings.is_empty(), "{warnings:?}");
    // Never smaller than the ordinary text, unless `[reading]` says so.
    let large = "[fonts]\nbody = { size = 28 }\ncode = { size = 30 }\n";
    let (look, _) = reading(large);
    assert_eq!(look.body_size, 28., "corps rapetissé");
    assert_eq!(look.code_size, 30., "code rapetissé");
    let (look, _) = reading(&format!("{large}[reading]\nbody_size = 16\n"));
    assert_eq!((look.body_size, look.code_size), (16., 14.), "valeur explicite ignorée");
    let (look, warnings) = reading(&format!("{large}[reading]\nbody_size = 100\n"));
    assert_eq!((look.body_size, warnings.len()), (28., 1), "hors bornes : la valeur du mode");
}

// C171 — out of bounds or not finite, a value of `[reading]` takes that of the
// mode, and says so; the bounds themselves pass.
#[test]
fn c171_reading_values_out_of_bounds_take_the_modes() {
    let sizes = |l: &Look| [l.body_size, l.line_height, l.max_width];
    let defaults = [20., 1.8, 60.];
    let keys = [("body_size", "7.9", "48.1"), ("line_height", "0.9", "3.1"), ("max_width", "19", "401")];
    for (key, low, high) in keys {
        for (bad, said) in
            [(low, "hors de"), (high, "hors de"), ("nan", "pas un nombre fini"), ("inf", "pas un nombre fini")]
        {
            let (look, warnings) = reading(&format!("[reading]\n{key} = {bad}\n"));
            assert_eq!(sizes(&look), defaults, "{key} = {bad}");
            assert_eq!(warnings.len(), 1, "{key} = {bad} : {warnings:?}");
            assert!(warnings[0].contains(&format!("reading.{key}")) && warnings[0].contains(said), "{warnings:?}");
        }
    }
    for (values, want) in [("8, 1, 20", [8., 1., 20.]), ("48, 3, 400", [48., 3., 400.])] {
        let v: Vec<&str> = values.split(", ").collect();
        let (look, warnings) =
            reading(&format!("[reading]\nbody_size = {}\nline_height = {}\nmax_width = {}\n", v[0], v[1], v[2]));
        assert_eq!(sizes(&look), want, "borne refusée");
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}

/// The WCAG 2 contrast ratio of two colours.
fn contrast(a: u32, b: u32) -> f32 {
    let lum = |c: u32| {
        let [r, g, b] = [16, 8, 0].map(|s| {
            let v = ((c >> s) & 0xff) as f32 / 255.;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// C170 — every text of the reading palettes is at 7:1 (WCAG AAA) on the page
// and on the code background, the ink on every highlight too; the light page
// is tinted.
#[test]
fn c170_reading_palettes_are_aaa() {
    assert!((contrast(0, 0xffffff) - 21.).abs() < 0.01, "témoin : noir sur blanc");
    assert!((contrast(0x767676, 0xffffff) - 4.54).abs() < 0.01, "témoin : gris AA");
    for (name, p) in [("claire", &READING_LIGHT), ("sombre", &READING_DARK)] {
        let mut texts = vec![("encre", p.ink), ("atténué", p.muted), ("lien", p.link)];
        texts.extend([
            ("keyword", p.keyword),
            ("string", p.string),
            ("function", p.function),
            ("ty", p.ty),
            ("constant", p.constant),
            ("tag", p.tag),
            ("added", p.added),
            ("removed", p.removed),
        ]);
        texts.extend(p.alerts.map(|a| ("encadré", a)));
        for (what, c) in texts {
            for (on, b) in [("fond", p.background), ("code", p.code_background), ("en-tête", p.header_background)] {
                assert!(contrast(c, b) >= 7., "{name} : {what} sur {on}, {:.2}:1", contrast(c, b));
            }
        }
        for (on, b) in [("sélection", p.selection), ("trouvé", p.found), ("surligné", p.mark), ("courant", p.current)]
        {
            assert!(contrast(p.ink, b) >= 7., "{name} : encre sur {on}, {:.2}:1", contrast(p.ink, b));
        }
    }
    for (p, slices) in [&READING_LIGHT, &READING_DARK].into_iter().zip(READING_SLICES) {
        for c in slices {
            assert!(contrast(p.ink, c) >= 7., "encre sur la part {c:06x}, {:.2}:1", contrast(p.ink, c));
        }
    }
    assert!(!READING_LIGHT.dark && READING_DARK.dark);
    let [r, _, b] = [16, 8, 0].map(|s| (READING_LIGHT.background >> s) & 0xff);
    assert!(r > b, "fond clair non teinté : {:06x}", READING_LIGHT.background);
}

// C175 — asked for outside the reading mode, the embedded family counts as
// missing unless the system has it: it has no italics.
#[test]
fn c175_embedded_fonts_are_not_installed_ones() {
    let gpui = ["Inter", "Atkinson Hyperlegible Next", "Atkinson Hyperlegible Mono"].map(String::from);
    let mut installed: HashSet<String> = ["Inter".to_string()].into();
    assert_eq!(real_fonts(gpui.clone(), Some(&installed)), ["Inter"]);
    installed.extend(gpui[1..].iter().cloned());
    assert_eq!(real_fonts(gpui.clone(), Some(&installed)), gpui, "installée : elle sert");
}
