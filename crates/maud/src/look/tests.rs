//! C13 — repli des polices ; C45 — palette du thème.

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

// C13 — une police présente n'est pas remplacée.
#[test]
fn c13_installed_font_is_kept() {
    assert_eq!(picker().pick("Fira Code", Category::Mono), ("Fira Code".into(), None));
}

// C13 — absente : la police système de la même catégorie, avertie une fois.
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

// C13 — sans police système connue, la famille demandée reste, avec un avertissement.
#[test]
fn c13_no_system_font_keeps_request_and_warns() {
    let mut p = FontPicker::new(["Inter".to_string()], |_| Some("Absente Mono".into()));
    let (family, warning) = p.pick("JetBrains Mono", Category::Mono);
    assert_eq!(family, "JetBrains Mono");
    assert!(warning.is_some_and(|w| w.contains("aucune police monospace")));
}

// C13 — la configuration résolue : code en chasse fixe, corps et titres en sans.
#[test]
fn c13_look_resolves_each_face_in_its_category() {
    let (look, warnings) = Look::new(&Config::default(), &mut picker(), WindowAppearance::Light);
    assert_eq!(look.body, "Inter");
    assert_eq!(look.heading, "Inter", "titre sans sa police : celle du corps");
    assert_eq!(look.code, "Noto Sans Mono");
    assert_eq!(warnings.len(), 1, "le titre par défaut absent ne se signale pas : {warnings:?}");
}

// C45 — light et dark imposent leur palette ; auto suit le système.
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

// C45 — la palette sombre est bien sombre : fond foncé, texte clair, et chaque
// jeton, lien et alerte se distingue du fond.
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

// Valeurs hors bornes ramenées à des valeurs lisibles.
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

// C12 refus — une valeur non finie prend son défaut et le dit ; témoin : une valeur ordinaire s'applique.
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

// C13 — les noms que gpui annonce sans les avoir ne comptent pas comme présents.
#[test]
fn c13_gpui_phantoms_are_not_installed_fonts() {
    let gpui = ["Inter", "Helvetica", "Arial", ".ZedMono", "Noto Sans"].map(String::from);
    let installed: std::collections::HashSet<String> = ["Inter", "Noto Sans"].map(String::from).into();
    assert_eq!(real_fonts(gpui.clone(), Some(&installed)), ["Inter", "Noto Sans"]);
    assert_eq!(real_fonts(gpui, None), ["Inter"], "sans fontconfig, aucun nom de repli n'est sûr");
}

// C13 — un titre explicitement demandé et absent prend le corps, et le dit.
#[test]
fn c13_missing_custom_heading_font_takes_body_and_warns() {
    let mut c = Config::default();
    c.fonts.heading.family = "Absente Serif".into();
    let (look, warnings) = Look::new(&c, &mut picker(), WindowAppearance::Light);
    assert_eq!(look.heading, "Inter");
    assert!(warnings.iter().any(|w| w.contains("Absente Serif")), "{warnings:?}");
}

// C13 — le code demande `monospace` à fontconfig, le corps `sans-serif`.
#[test]
fn c13_fontconfig_patterns_keep_code_monospace() {
    assert_eq!(fc_pattern(Category::Mono), "monospace");
    assert_eq!(fc_pattern(Category::Sans), "sans-serif");
}

// C13 — fontconfig n'est interrogé qu'une fois par catégorie.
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

// C45 — chaque type d'alerte a sa couleur, dans chaque palette.
#[test]
fn c45_alert_colors_by_kind() {
    let kinds = [AlertKind::Note, AlertKind::Tip, AlertKind::Important, AlertKind::Warning, AlertKind::Caution];
    assert_eq!(kinds.map(|k| LIGHT.alert(k)), [0x0969da, 0x1a7f37, 0x8250df, 0x9a6700, 0xcf222e]);
    assert_eq!(kinds.map(|k| DARK.alert(k)), [0x4493f8, 0x3fb950, 0xab7df8, 0xd29922, 0xf85149]);
}
