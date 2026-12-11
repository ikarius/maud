//! C28, C31 — la sélection dans une vraie fenêtre GPUI, sans écran.
//!
//! Les points de souris se calculent sur le texte réellement disposé
//! (`position_for_index`), jamais en pixels écrits en dur.

use gpui::{
    ClipboardItem, Entity, FontWeight, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, VisualTestContext, point, px, rgb,
};
use maud_doc::Style;

use super::{Place, Reader, Step, alert_label, alt_label, bind_keys, is_external, line_numbers, marker, run, runs};
use crate::config::{self, Config};
use crate::look::{DARK, FontPicker, LIGHT, Look};
use maud_doc::AlertKind;
use maud_doc::syntax::Token;

/// Toutes les polices demandées existent : l'aspect garde les familles de la configuration.
fn fonts() -> FontPicker {
    FontPicker::new(["Inter", "Inter Display", "JetBrains Mono", "Fira Code", "Noto Serif"].map(String::from), |_| None)
}

fn look(config: &Config) -> Look {
    Look::new(config, &mut fonts(), gpui::WindowAppearance::Light).0
}

fn parse_config(text: &str) -> config::Loaded {
    config::parse(std::path::Path::new("/c/config.toml"), text)
}

const DOC: &str = "# Titre\n\nUn deux trois.\n\nFin ici.";

fn open(cx: &mut TestAppContext) -> (Entity<Reader>, &mut VisualTestContext) {
    open_doc(cx, DOC)
}

fn open_doc<'a>(cx: &'a mut TestAppContext, md: &str) -> (Entity<Reader>, &'a mut VisualTestContext) {
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let (reader, cx) = cx.add_window_view(|window, cx| {
        Reader::new(doc, std::path::PathBuf::from("/tmp"), Config::default(), fonts(), window, cx)
    });
    show_pictures(cx);
    (reader, cx)
}

/// Laisse finir les tâches, puis le délai qui montre les images prêtes
/// (C96).
fn show_pictures(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(super::PICTURES_SETTLE);
    cx.run_until_parked();
}

/// Un clic multiple (double, triple) au point `p`, éventuellement suivi d'un
/// mouvement du bouton enfoncé avant le relâchement.
fn multi_click(cx: &mut VisualTestContext, p: Point<Pixels>, count: usize, tremble_to: Option<Point<Pixels>>) {
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: p,
        modifiers: Modifiers::none(),
        click_count: count,
        first_mouse: false,
    });
    if let Some(to) = tremble_to {
        cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    }
    cx.simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position: p,
        modifiers: Modifiers::none(),
        click_count: count,
    });
}

/// Le bord droit de la dernière ligne du bloc, et le bas du bloc.
fn block_end(reader: &Entity<Reader>, cx: &mut VisualTestContext, block: usize) -> (Pixels, Pixels) {
    reader.read_with(cx, |r, _| {
        let l = r.layouts[block].as_ref().expect("feuille dessinée");
        let end = l.position_for_index(l.len()).expect("fin du bloc");
        (end.x, l.bounds().bottom())
    })
}

/// Le milieu vertical de l'octet `offset` du bloc `block`, un pixel à droite
/// de son bord gauche : au-dessus de ce caractère.
fn at(reader: &Entity<Reader>, cx: &mut VisualTestContext, block: usize, offset: usize) -> Point<Pixels> {
    reader.read_with(cx, |r, _| {
        let layout = r.layouts[block].as_ref().expect("feuille dessinée");
        let p = layout.position_for_index(offset).expect("position dans le bloc");
        point(p.x + px(1.), p.y + layout.line_height() / 2.)
    })
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|c| c.text())
}

fn primary(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.read_from_primary()).and_then(|c| c.text())
}

// C31 — glisser d'un bloc à un autre, puis Ctrl+C.
#[gpui::test]
fn c31_drag_across_blocks_then_copy(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    // Du « t » de « Titre » (octet 2) jusqu'avant « ici » (bloc 2, octet 4).
    let from = at(&reader, cx, 0, 2);
    let to = at(&reader, cx, 2, 4);
    drag(cx, from, to);
    let expected = "tre\n\nUn deux trois.\n\nFin ";
    assert_eq!(primary(cx).as_deref(), Some(expected));
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some(expected));
}

// C31 — Ctrl+A puis Ctrl+C copie tout le document.
#[gpui::test]
fn c31_select_all_then_copy(cx: &mut TestAppContext) {
    let (_reader, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("Titre\n\nUn deux trois.\n\nFin ici."));
}

// C28 — sans sélection, Ctrl+C n'écrit rien ; témoin : un mot double-cliqué est copié.
#[gpui::test]
fn c28_copy_without_selection_writes_nothing(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let p = at(&reader, cx, 1, 4);
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx), None);

    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: p,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: p,
        modifiers: Modifiers::none(),
        click_count: 2,
    });
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("deux"));
}

// C31 — Ctrl+A remplit la primaire ; un simple clic la laisse intacte.
#[gpui::test]
fn c31_select_all_fills_primary_and_a_click_keeps_it(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(primary(cx).as_deref(), Some("Titre\n\nUn deux trois.\n\nFin ici."));
    cx.update(|_, cx| cx.write_to_primary(ClipboardItem::new_string("avant".into())));
    let p = at(&reader, cx, 1, 4);
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(primary(cx).as_deref(), Some("avant"));
}

// C29 — triple-clic : le bloc.
#[gpui::test]
fn c29_triple_click_selects_the_block(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let p = at(&reader, cx, 1, 4);
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("Un deux trois."));
}

// C32 — glisser lâché à droite d'une ligne, sous le dernier bloc, dans un interstice.
#[gpui::test]
fn c32_drag_released_outside_text_reaches_nearest_text(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let from = at(&reader, cx, 1, 0);
    let (right, bottom1) = block_end(&reader, cx, 1);
    let mid1 = at(&reader, cx, 1, 0).y;
    drag(cx, from, point(right + px(50.), mid1));
    assert_eq!(primary(cx).as_deref(), Some("Un deux trois."));

    let (_, bottom2) = block_end(&reader, cx, 2);
    drag(cx, from, point(right, bottom2 + px(4.)));
    assert_eq!(primary(cx).as_deref(), Some("Un deux trois.\n\nFin ici."));

    let from_title = at(&reader, cx, 0, 0);
    drag(cx, from_title, point(right, bottom1 + px(1.)));
    assert_eq!(primary(cx).as_deref(), Some("Titre\n\nUn deux trois."));
}

// C33 — un glisser qui sort de la fenêtre continue, et se termine dehors.
#[gpui::test]
fn c33_drag_out_of_the_window_keeps_following(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let from = at(&reader, cx, 2, 3);
    let over = at(&reader, cx, 1, 3);
    let outside = point(over.x, px(-40.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(over, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_move(outside, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    assert_eq!(primary(cx).as_deref(), Some("Titre\n\nUn deux trois.\n\nFin"));
}

// C34 — après un double-clic, un tremblement garde le mot ; sans bouton, rien.
#[gpui::test]
fn c34_only_a_single_click_drag_moves_the_head(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let in_deux = at(&reader, cx, 1, 4);
    let nearby = at(&reader, cx, 1, 5);
    multi_click(cx, in_deux, 2, Some(nearby));
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("deux"));

    let start = at(&reader, cx, 2, 0);
    cx.simulate_click(start, Modifiers::none());
    let later = at(&reader, cx, 2, 6);
    cx.simulate_mouse_move(later, None, Modifiers::none());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("deux"), "un survol sans bouton ne sélectionne rien");
}

// C34 — chaque garde seule : relâchement perdu puis survol sans bouton ;
// relâchement reçu puis mouvement encore signalé « bouton gauche ».
#[gpui::test]
fn c34_each_guard_alone_stops_the_head(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let start = at(&reader, cx, 2, 0);
    let later = at(&reader, cx, 2, 6);

    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(later, None, Modifiers::none());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx), None, "relâchement perdu : le survol sans bouton ne sélectionne rien");

    cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(later, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx), None, "après le relâchement, le glisser est fini");
}

// Document vide : aucun geste ne plante, rien n'est copié.
#[gpui::test]
fn empty_document_survives_every_gesture(cx: &mut TestAppContext) {
    let (_reader, cx) = open_doc(cx, "");
    multi_click(cx, point(px(100.), px(100.)), 2, None);
    multi_click(cx, point(px(100.), px(100.)), 3, None);
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(clipboard(cx), None);
}

// C30 — un octet marqué se peint de la couleur de sélection.
#[test]
fn c30_selected_runs_take_the_selection_color() {
    let plain = Style::default();
    let code = Style { code: true, ..Style::default() };
    let l = look(&Config::default());
    let bg = |s: &Style, on| run(3, s, FontWeight::NORMAL, on, LIGHT.ink, &"Inter".into(), &l).background_color;
    assert_eq!(bg(&plain, true), Some(rgb(LIGHT.selection).into()));
    assert_eq!(bg(&code, true), Some(rgb(LIGHT.selection).into()));
    assert_eq!(bg(&plain, false), None);
    assert_eq!(bg(&code, false), Some(rgb(LIGHT.code_background).into()));
}

// C37 — un triple-clic dans la 2e cellule sélectionne cette cellule.
#[gpui::test]
fn c37_click_in_second_cell_lands_in_it(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "| un | deux |\n|---|---|\n| trois | quatre |");
    // Feuilles : un, deux, trois, quatre.
    let p = at(&reader, cx, 3, 1);
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("quatre"));
}

// Tous les blocs se dessinent dans une vraie fenêtre, et Ctrl+A copie tout.
#[gpui::test]
fn every_block_kind_renders_and_copies(cx: &mut TestAppContext) {
    let md = "# T\n\n> cité\n\n> [!WARNING]\n> gare\n\n1. a\n2. b\n\n- [x] fait\n\n| x | y |\n|:-:|--:|\n| 1 | 2 |\n\n```rust\nfn f() {}\n```\n\n```mermaid\ngraph TD\n```\n\n---\n\nfin";
    let (_reader, cx) = open_doc(cx, md);
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(
        clipboard(cx).as_deref(),
        Some("T\n\ncité\n\ngare\n\na\nb\n\nfait\n\nx\ty\n1\t2\n\nfn f() {}\n\ngraph TD\n\nfin")
    );
}

/// Le milieu du premier caractère du lien `label` dans la feuille `leaf`.
fn on_text(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize, label: &str) -> Point<Pixels> {
    let offset = reader.read_with(cx, |r, _| r.doc.text(leaf).content.find(label).expect("texte présent"));
    at(reader, cx, leaf, offset + 1)
}

const LINKS: &str = "Voir [le site](https://x.org), [écrire](mailto:a@b.c) ou [plus bas](#suite).";

// C38 — un clic simple ouvre un lien externe.
#[gpui::test]
fn c38_click_on_link_opens_it(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, LINKS);
    let p = on_text(&reader, cx, 0, "le site");
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("https://x.org"));
    let p = on_text(&reader, cx, 0, "écrire");
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("mailto:a@b.c"));
}

// C38 — l'appui seul n'ouvre rien ; un glisser parti d'un lien sélectionne ;
// un lien interne ne sort pas.
#[gpui::test]
fn c38_drag_from_link_selects_and_internal_link_stays(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, LINKS);
    let p = on_text(&reader, cx, 0, "le site");
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
    assert_eq!(cx.opened_url(), None, "rien ne s'ouvre à l'appui");
    let further = on_text(&reader, cx, 0, "ou");
    cx.simulate_mouse_move(further, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(further, MouseButton::Left, Modifiers::none());
    assert_eq!(cx.opened_url(), None, "un glisser n'ouvre pas le lien");
    assert!(primary(cx).is_some_and(|t| t.starts_with("e site")));

    let p = on_text(&reader, cx, 0, "plus bas");
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(cx.opened_url(), None, "un lien interne n'est pas transmis au système");
}

// C41 — chaque feuille de chaque type de bloc est dessinée et cliquable.
#[gpui::test]
fn c41_every_leaf_is_drawn_and_clickable(cx: &mut TestAppContext) {
    let md = "# T\n\n> cité\n\n> [!WARNING] Gare\n> corps\n\n1. a\n2. b\n\n- [x] fait\n\n| x | y |\n|:-:|--:|\n| 1 | 2 |\n\n```rust\nfn f() {}\n```\n\n```mermaid\ngraph TD\n```\n\n---\n\nfin[^n]\n\n[^n]: La note.";
    let (reader, cx) = open_doc(cx, md);
    let texts: Vec<String> = reader.read_with(cx, |r, _| r.doc.leaves.iter().map(|l| l.text.content.clone()).collect());
    assert!(texts.contains(&"La note.".to_owned()) && texts.contains(&"Gare".to_owned()));
    let mermaid = texts.iter().position(|t| t == "graph TD").expect("feuille du diagramme");
    assert!(reader.read_with(cx, |r, _| r.layouts[mermaid].is_none()), "diagramme rendu dessiné comme du texte");
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert!(clipboard(cx).is_some_and(|c| c.contains("graph TD")), "source du diagramme absente de la copie");
    for (i, want) in texts.iter().enumerate().filter(|(i, _)| *i != mermaid) {
        let p = at(&reader, cx, i, 0);
        multi_click(cx, p, 3, None);
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(cx).as_deref(), Some(want.as_str()), "feuille {i}");
    }
}

// C37 — sous le texte d'une cellule courte, la cellule courte.
#[gpui::test]
fn c37_click_below_short_cell_stays_in_it(cx: &mut TestAppContext) {
    let long = "mot ".repeat(80);
    let (reader, cx) = open_doc(cx, &format!("| x | {long}|\n|---|---|\n| a | b |"));
    let (_, bottom_long) = block_end(&reader, cx, 1);
    let x_short = at(&reader, cx, 0, 0).x;
    let p = point(x_short, bottom_long - px(4.));
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("x"));
}

// C38 — un clic à côté du texte d'un lien n'ouvre rien.
#[gpui::test]
fn c38_click_beside_a_link_opens_nothing(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "[site](https://x.org) fin");
    let p = at(&reader, cx, 0, 0);
    cx.simulate_click(point(p.x - px(30.), p.y), Modifiers::none());
    assert_eq!(cx.opened_url(), None);
}

// C38 refus — seuls http(s) et mailto sortent ; témoin : https.
#[test]
fn c38_only_web_and_mail_schemes_leave() {
    for ok in ["https://x", "http://x", "mailto:a@b", "HTTPS://X"] {
        assert!(is_external(ok), "{ok}");
    }
    for no in
        ["file:///etc/passwd", "javascript:alert(1)", "smb://h/s", "docs/x.md", "#a", "#https://x", "x.md?r=https://y"]
    {
        assert!(!is_external(no), "{no}");
    }
}

#[test]
fn markers_labels_and_alerts() {
    assert_eq!(marker(None, Some(3), 1), "4.");
    assert_eq!(marker(None, None, 5), "•");
    assert_eq!(marker(Some(true), Some(3), 0), "☑");
    assert_eq!(marker(Some(false), None, 0), "☐");
    assert_eq!(alt_label("chat"), "[chat]");
    assert_eq!(alt_label(""), "[image]");
    // C120 — les titres des encadrés suivent la langue.
    let labels = || {
        [AlertKind::Note, AlertKind::Tip, AlertKind::Important, AlertKind::Warning, AlertKind::Caution].map(alert_label)
    };
    assert_eq!(labels(), ["Remarque", "Astuce", "Important", "Attention", "Prudence"]);
    maud_doc::lang::set_local(Some(maud_doc::lang::Lang::En));
    let english = labels();
    maud_doc::lang::set_local(None);
    assert_eq!(english, ["Note", "Tip", "Important", "Warning", "Caution"]);
}

/// C10 — le texte dessiné de chaque feuille est celui du modèle, octet pour octet.
fn assert_drawn_is_model(reader: &Entity<Reader>, cx: &mut VisualTestContext) {
    reader.read_with(cx, |r, _| {
        for (i, l) in r.layouts.iter().enumerate() {
            let drawn = l.as_ref().expect("feuille dessinée").text();
            assert!(drawn == r.doc.text(i).content, "feuille {i} : le texte dessiné diffère du modèle");
        }
    });
}

const TABS: &str = "```rust\n\tlet x = 1;\n\tif x {}\n```\n\nfin";

// C10 — tabulations : dessinées telles quelles, une sélection après une
// tabulation copie exactement ses octets.
#[gpui::test]
fn c10_code_is_drawn_and_copied_exactly(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, TABS);
    assert_drawn_is_model(&reader, cx);
    let (from, to) = (at(&reader, cx, 0, 1), at(&reader, cx, 0, 11));
    drag(cx, from, to);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("let x = 1;"));
    let p = at(&reader, cx, 0, 0);
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("\tlet x = 1;\n\tif x {}"));
}

// C42 — une ligne trop longue ne revient pas à la ligne.
#[gpui::test]
fn c42_long_code_line_does_not_wrap(cx: &mut TestAppContext) {
    let long = "mot ".repeat(120);
    let (reader, cx) = open_doc(cx, &format!("```\n{long}\n```"));
    reader.read_with(cx, |r, _| {
        let l = r.layouts[0].as_ref().expect("feuille dessinée");
        let lines = l.bounds().size.height / l.line_height();
        assert!(lines < 1.5, "{lines} lignes dessinées pour une seule ligne de source");
    });
}

// C43 — numéros de ligne : hors du texte, hors de la copie, le code décalé.
#[gpui::test]
fn c43_line_numbers_stay_out_of_the_text(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, TABS);
    let left_without = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().left());
    reader.update(cx, |r, cx| r.reload(parse_config("[code]\nline_numbers = true"), cx));
    cx.run_until_parked();
    assert_drawn_is_model(&reader, cx);
    let left_with = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().left());
    assert!(left_with > left_without, "les numéros ne décalent pas le code");
    let p = at(&reader, cx, 0, 0);
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("\tlet x = 1;\n\tif x {}"));
}

#[test]
fn c43_one_number_per_source_line() {
    assert_eq!(line_numbers("a\nb\nc"), "1\n2\n3");
    assert_eq!(line_numbers(""), "1");
}

// C8 — la vue donne sa couleur au jeton, prise dans la palette ; un lien garde la sienne.
#[test]
fn c8_token_gets_its_color() {
    let kw = Style { code: true, token: Some(Token::Keyword), ..Style::default() };
    let plain = Style { code: true, ..Style::default() };
    let l = look(&Config::default());
    let r = |s: &Style| run(1, s, FontWeight::NORMAL, false, LIGHT.ink, &"Inter".into(), &l).color;
    assert_ne!(r(&kw), r(&plain));
    assert_eq!(r(&kw), rgb(0xcf222e).into());
    let linked = Style { link: Some("https://x".into()), ..kw.clone() };
    assert_eq!(r(&linked), rgb(LIGHT.link).into(), "un lien garde sa couleur");
}

// C8 — chaque catégorie a sa couleur ; un ajout et un retrait se distinguent.
#[test]
fn c8_token_palette() {
    use maud_doc::syntax::Token::*;
    let table = [
        (Keyword, 0xcf222e),
        (String, 0x0a3069),
        (Comment, LIGHT.muted),
        (Function, 0x8250df),
        (Type, 0x953800),
        (Constant, 0x0550ae),
        (Property, 0x0550ae),
        (Tag, 0x116329),
        (Heading, 0x0550ae),
        (Link, 0x0550ae),
        (Added, 0x116329),
        (Removed, 0xcf222e),
    ];
    for (token, color) in table {
        assert_eq!(LIGHT.token(token), color, "{token:?}");
        assert_ne!(LIGHT.token(token), LIGHT.ink, "{token:?} ne se distingue pas du texte");
    }
}

// C42 — une molette horizontale sur un bloc qui déborde le fait défiler.
#[gpui::test]
fn c42_overflowing_block_scrolls(cx: &mut TestAppContext) {
    let long = "mot_".repeat(120);
    let (reader, cx) = open_doc(cx, &format!("```\n{long}\n```"));
    let left = |reader: &Entity<Reader>, cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().left())
    };
    let before = left(&reader, cx);
    let p = at(&reader, cx, 0, 0);
    // La molette va à l'élément survolé : la souris doit être sur le bloc.
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: p,
        delta: gpui::ScrollDelta::Pixels(point(px(-200.), px(0.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
    let after = left(&reader, cx);
    assert!(after < before - px(100.), "le bloc n'a pas défilé : {before:?} → {after:?}");
}

fn text(content: &str, spans: &[(std::ops::Range<usize>, Style)]) -> maud_doc::Text {
    maud_doc::Text {
        content: content.into(),
        spans: spans.iter().map(|(r, st)| maud_doc::Span { range: r.clone(), style: st.clone() }).collect(),
    }
}

// C46 — la projection couvre le texte, police du code sur le code, police du
// bloc ailleurs, sélection coupée au bon endroit.
#[test]
fn c46_runs_cover_the_text_with_the_right_faces() {
    let code = Style { code: true, ..Style::default() };
    let t = text("un `x` deux", &[(0..3, Style::default()), (3..6, code), (6..11, Style::default())]);
    let l = look(&Config::default());
    let rs = runs(&t, Some(1..8), FontWeight(650.), LIGHT.ink, &"Inter Display".into(), &l);
    assert_eq!(rs.iter().map(|r| r.len).sum::<usize>(), t.content.len(), "toutes les plages couvrent le texte");
    let families: Vec<(usize, String, bool)> = rs
        .iter()
        .map(|r| (r.len, r.font.family.to_string(), r.background_color == Some(rgb(LIGHT.selection).into())))
        .collect();
    assert_eq!(
        families,
        [
            (1, "Inter Display".into(), false),
            (2, "Inter Display".into(), true),
            (3, "JetBrains Mono".into(), true),
            (2, "Inter Display".into(), true),
            (3, "Inter Display".into(), false),
        ]
    );
    assert!(
        rs.iter().filter(|r| r.font.family.as_ref() != "JetBrains Mono").all(|r| r.font.weight == FontWeight(650.))
    );
}

// C46 — `ligatures = false` coupe les ligatures du code, et seulement du code.
#[test]
fn c46_ligatures_off_disables_calt_on_code_only() {
    let code = Style { code: true, ..Style::default() };
    let t = text("a->b", &[(0..1, Style::default()), (1..4, code)]);
    let (on, _) = parse_config("").unwrap();
    let (off, _) = parse_config("[fonts.code]\nligatures = false").unwrap();
    let calt = |c: &Config| -> Vec<Option<bool>> {
        runs(&t, None, FontWeight::NORMAL, LIGHT.ink, &"Inter".into(), &look(c))
            .iter()
            .map(|r| r.font.features.is_calt_enabled())
            .collect()
    };
    assert_eq!(calt(&on), [None, None]);
    assert_eq!(calt(&off), [None, Some(false)]);
}

// C45 — un changement d'apparence redessine en `auto`, pas en mode imposé.
// (Le contexte de test de gpui ne simule pas l'événement du système : on
// appelle ce que l'observateur appelle ; son branchement se vérifie sur l'hôte.)
#[gpui::test]
fn c45_appearance_change_switches_palette_in_auto(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    assert_eq!(reader.read_with(cx, |r, _| r.look.palette), &LIGHT);
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| r.look.palette), &DARK);
    reader.update(cx, |r, cx| r.reload(parse_config("[theme]\nmode = \"light\""), cx));
    assert_eq!(reader.read_with(cx, |r, _| r.look.palette), &LIGHT, "mode imposé malgré l'apparence sombre");
}

/// La hauteur d'une ligne et la largeur dessinée du paragraphe `leaf`.
fn line_and_width(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> (Pixels, Pixels) {
    reader.read_with(cx, |r, _| {
        let l = r.layouts[leaf].as_ref().expect("feuille dessinée");
        (l.line_height(), l.bounds().size.width)
    })
}

// C47 — appliquée à la fenêtre ouverte, une configuration change son rendu ;
// invalide, elle laisse l'aspect en cours.
#[gpui::test]
fn c47_reload_applies_to_the_open_window(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Un paragraphe.\n\n```\nx\n```");
    let (line_before, _) = line_and_width(&reader, cx, 0);
    // Le retrait du code par rapport au paragraphe : la colonne, elle, bouge
    // avec la taille du corps.
    let code_left = |reader: &Entity<Reader>, cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| {
            let left = |i: usize| r.layouts[i].as_ref().unwrap().bounds().left();
            left(1) - left(0)
        })
    };
    let left_before = code_left(&reader, cx);
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = 24\n[code]\nline_numbers = true"), cx));
    cx.run_until_parked();
    let (line_after, _) = line_and_width(&reader, cx, 0);
    assert!(line_after > line_before, "taille du corps non appliquée : {line_before:?} → {line_after:?}");
    assert!(code_left(&reader, cx) > left_before, "numéros de ligne non appliqués");
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = \"énorme\""), cx));
    cx.run_until_parked();
    assert_eq!(line_and_width(&reader, cx, 0).0, line_after, "une configuration invalide ne touche pas l'aspect");
    assert!(reader.read_with(cx, |r, _| r.look.line_numbers));
}

// C48 — la largeur de la colonne se compte en caractères ; l'interligne se règle.
#[gpui::test]
fn c48_max_width_counts_characters_and_line_height_applies(cx: &mut TestAppContext) {
    let long = "mot ".repeat(200);
    let (reader, cx) = open_doc(cx, &long);
    reader.update(cx, |r, cx| r.reload(parse_config("[layout]\nmax_width = 40\nline_height = 1.8"), cx));
    cx.run_until_parked();
    let (line, narrow) = line_and_width(&reader, cx, 0);
    assert_eq!(line, px(16. * 1.8));
    // La valeur elle-même : 40 caractères de la police du corps, pas 40 de n'importe quoi.
    let ch = cx.update(|window, _| {
        let ts = window.text_system();
        ts.ch_advance(ts.resolve_font(&gpui::font("Inter")), px(16.)).unwrap()
    });
    assert!((narrow - ch * 40.).abs() < px(1.), "colonne de {narrow:?} pour 40 × {ch:?}");
    reader.update(cx, |r, cx| r.reload(parse_config("[layout]\nmax_width = 80"), cx));
    cx.run_until_parked();
    let (_, wide) = line_and_width(&reader, cx, 0);
    let ratio = wide / narrow;
    assert!((1.9..2.1).contains(&ratio), "{narrow:?} → {wide:?} : rapport {ratio}");
}

/// Les plages peintes de la feuille `leaf` à la dernière image.
fn drawn(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> Vec<gpui::TextRun> {
    reader.read_with(cx, |r, _| r.drawn[leaf].clone().expect("feuille peinte"))
}

// C45 — un changement d'apparence redessine : les plages peintes prennent l'encre sombre.
#[gpui::test]
fn c45_appearance_change_redraws(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    assert_eq!(drawn(&reader, cx, 1)[0].color, rgb(LIGHT.ink).into());
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    assert_eq!(drawn(&reader, cx, 1)[0].color, rgb(DARK.ink).into(), "la fenêtre n'a pas été redessinée");
}

// C45 — apparence et configuration survivent l'une à l'autre.
#[gpui::test]
fn c45_appearance_and_config_survive_each_other(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    reader.update(cx, |r, cx| r.reload(parse_config("[code]\nline_numbers = true"), cx));
    assert_eq!(reader.read_with(cx, |r, _| r.look.palette), &DARK, "relecture en auto revenue au clair");
    reader.update(cx, |r, cx| r.reload(parse_config("[code]\nline_numbers = true\n[theme]\nmode = \"dark\""), cx));
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Light, cx));
    assert_eq!(
        reader.read_with(cx, |r, _| (r.look.palette, r.look.line_numbers)),
        (&DARK, true),
        "changement d'apparence : configuration relue perdue"
    );
}

// C46 — dans la fenêtre : titre en famille et poids des titres, paragraphe en
// famille du corps, encre de la palette.
#[gpui::test]
fn c46_window_paints_heading_and_body_faces(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    let cfg = "[fonts]\nbody = { family = \"Noto Serif\" }\nheading = { family = \"Fira Code\", weight = 800 }\n[theme]\nmode = \"dark\"";
    reader.update(cx, |r, cx| r.reload(parse_config(cfg), cx));
    cx.run_until_parked();
    let title = drawn(&reader, cx, 0);
    assert_eq!(title[0].font.family.as_ref(), "Fira Code");
    assert_eq!(title[0].font.weight, FontWeight(800.));
    let body = drawn(&reader, cx, 1);
    assert_eq!(body[0].font.family.as_ref(), "Noto Serif");
    assert_eq!(body[0].color, rgb(DARK.ink).into());
}

// C12 refus E — `nan` à chaud : la fenêtre tient, la taille reprend son défaut,
// le reste s'applique.
#[gpui::test]
fn c12_non_finite_size_on_reload_does_not_crash(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = nan\n[code]\nline_numbers = true"), cx));
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| (r.look.body_size, r.look.line_numbers)), (16., true));
    assert_eq!(line_and_width(&reader, cx, 1).0, px(16. * 1.6));
}

// C48 — à une autre taille que 16, la colonne suit la largeur du caractère du corps ;
// `code.size` règle la hauteur de ligne du code.
#[gpui::test]
fn c48_width_follows_body_size_and_code_size_applies(cx: &mut TestAppContext) {
    let long = "mot ".repeat(200);
    let (reader, cx) = open_doc(cx, &format!("{long}\n\n```\nx\n```"));
    reader.update(cx, |r, cx| {
        r.reload(parse_config("[fonts.body]\nsize = 24\n[fonts.code]\nsize = 20\n[layout]\nmax_width = 40"), cx)
    });
    cx.run_until_parked();
    let ch = cx.update(|window, _| {
        let ts = window.text_system();
        ts.ch_advance(ts.resolve_font(&gpui::font("Inter")), px(24.)).unwrap()
    });
    let (_, width) = line_and_width(&reader, cx, 0);
    assert!((width - ch * 40.).abs() < px(1.), "colonne de {width:?} pour 40 × {ch:?}");
    assert_eq!(line_and_width(&reader, cx, 1).0, px(20. * 1.5));
}

// C47 E — de bout en bout : écrire le fichier change la fenêtre, deux fois.
#[gpui::test]
fn c47_writing_the_file_changes_the_open_window(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("maud-follow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    let (reader, cx) = open_doc(cx, DOC);
    reader.update(cx, |r, cx| r.watch_config(path.clone(), cx));
    // Le signal vient d'un vrai fil de notify ; l'attente de 50 ms, de l'horloge simulée.
    let wait_for = |cx: &mut VisualTestContext, reader: &Entity<Reader>, want: bool| {
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            cx.executor().advance_clock(std::time::Duration::from_millis(100));
            cx.run_until_parked();
            if reader.read_with(cx, |r, _| r.look.line_numbers) == want {
                return true;
            }
        }
        false
    };
    std::fs::write(&path, "[code]\nline_numbers = true\n").unwrap();
    assert!(wait_for(cx, &reader, true), "première écriture sans effet");
    std::fs::write(&path, "[code]\nline_numbers = false\n").unwrap();
    assert!(wait_for(cx, &reader, false), "seconde écriture sans effet");
    std::fs::remove_dir_all(&dir).ok();
}

/// Un dossier neuf pour un test sur le vrai système de fichiers.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("maud-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Écrit `text` dans `path` comme vim : un fichier voisin renommé par-dessus.
fn write_atomically(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("swp");
    std::fs::write(&tmp, text).unwrap();
    std::fs::rename(&tmp, path).unwrap();
}

/// Le texte de la feuille 0 : un titre, dans ces tests.
fn first_leaf(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> String {
    reader.read_with(cx, |r, _| r.doc.leaves.first().map(|l| l.text.content.clone()).unwrap_or_default())
}

/// Attend, en vrai temps, que `ok` tienne ; rend le temps écoulé. Le signal
/// vient d'un vrai fil de notify, l'attente de 50 ms de l'horloge simulée.
fn wait_until(
    cx: &mut VisualTestContext,
    reader: &Entity<Reader>,
    ok: impl Fn(&Reader) -> bool,
) -> Option<std::time::Duration> {
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        std::thread::sleep(std::time::Duration::from_millis(2));
        cx.executor().advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        if reader.read_with(cx, |r, _| ok(r)) {
            return Some(start.elapsed());
        }
    }
    None
}

// C14 E — une écriture par renommage, à travers un lien, change la fenêtre en
// moins de 300 ms ; une seconde aussi ; le texte peint est le nouveau.
#[gpui::test]
fn c14_writing_the_document_reloads_the_window(cx: &mut TestAppContext) {
    let dir = scratch("doc");
    std::fs::create_dir_all(dir.join("vrai")).unwrap();
    let target = dir.join("vrai").join("doc.md");
    std::fs::write(&target, "# Avant\n").unwrap();
    let link = dir.join("doc.md");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let (reader, cx) = open_doc(cx, "# Avant\n");
    reader.update(cx, |r, cx| r.watch_doc(link.clone(), cx));
    write_atomically(&target, "# Après\n\nNouveau paragraphe.\n");
    let took = wait_until(cx, &reader, |r| r.doc.leaves[0].text.content == "Après").expect("aucun rechargement");
    // L'attente anti-rafale court sur l'horloge simulée : elle se compte à part.
    let total = took + super::DEBOUNCE;
    assert!(total < std::time::Duration::from_millis(300), "rechargé en {total:?}");
    assert_drawn_is_model(&reader, cx);
    write_atomically(&target, "# Encore\n");
    assert!(
        wait_until(cx, &reader, |r| r.doc.leaves[0].text.content == "Encore").is_some(),
        "seconde écriture sans effet"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// C14 — un document illisible garde le contenu affiché ; recréé, il revient.
#[gpui::test]
fn c14_unreadable_document_keeps_the_shown_one(cx: &mut TestAppContext) {
    let dir = scratch("illisible");
    let path = dir.join("doc.md");
    std::fs::write(&path, "# Avant\n").unwrap();
    let (reader, cx) = open_doc(cx, "# Avant\n");
    reader.update(cx, |r, cx| r.watch_doc(path.clone(), cx));
    std::fs::remove_file(&path).unwrap();
    assert!(wait_until(cx, &reader, |r| r.doc.leaves.is_empty()).is_none(), "document vidé par sa suppression");
    assert_eq!(first_leaf(&reader, cx), "Avant");
    let said = reader.read_with(cx, |r, _| r.said.clone());
    assert!(
        said.iter().any(|m| m.contains(&path.display().to_string()) && m.contains("gardé")),
        "suppression tue : {} messages",
        said.len()
    );
    std::fs::write(&path, "# Revenu\n").unwrap();
    assert!(wait_until(cx, &reader, |r| r.doc.leaves[0].text.content == "Revenu").is_some());
    std::fs::remove_dir_all(&dir).ok();
}

/// Un long document : `n` sections, chacune un titre et dix paragraphes.
fn sections(n: usize, prefix: &str) -> String {
    (0..n)
        .map(|i| format!("## Section {i}\n\n{}", "Un paragraphe de texte.\n\n".repeat(10)))
        .fold(prefix.to_owned(), |a, s| a + &s)
}

/// La distance du haut de la vue au titre `anchor`.
fn heading_offset(reader: &Entity<Reader>, cx: &mut VisualTestContext, anchor: &str) -> Pixels {
    let leaf = reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == anchor).expect("titre").leaf);
    top_in_view(reader, cx, leaf)
}

// C15 E — un paragraphe inséré au-dessus : le titre du haut de la vue garde son décalage.
#[gpui::test]
fn c15_reload_keeps_the_heading_at_the_top(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    // Le maintien sur la section (C15), sans le suivi des modifications (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let s5 = heading_offset(&reader, cx, "section-5");
    reader.update(cx, |r, cx| {
        r.scroll.set_offset(point(px(0.), -(s5 + px(40.))));
        cx.notify();
    });
    cx.run_until_parked();
    let before = heading_offset(&reader, cx, "section-5");
    assert!(before < px(0.) && before > px(-80.), "défilement préparatoire raté : {before:?}");
    let longer = sections(20, &"Insertion en tête.\n\n".repeat(8));
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&longer)), cx));
    cx.run_until_parked();
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "titre déplacé : {before:?} → {after:?}");
}

// C49 — après rechargement : sélection vide, glisser oublié, un clic avant
// l'image suivante sur une feuille disparue ne plante pas.
#[gpui::test]
fn c49_reload_forgets_selection_and_old_positions(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "# Un\n\nDeux.\n\nTrois.\n\nQuatre.");
    let p = at(&reader, cx, 3, 1);
    cx.simulate_keystrokes("ctrl-a");
    assert!(!reader.read_with(cx, |r, _| r.selection.is_empty()));
    reader.update_in(cx, |r, window, cx| {
        r.reload_doc(Ok(maud_doc::parse("# Seul")), cx);
        assert!(r.selection.is_empty(), "sélection gardée");
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: p,
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        };
        r.mouse_down(&down, window, cx);
    });
    cx.run_until_parked();
    assert_drawn_is_model(&reader, cx);
}

// C50 — un bloc de code défilé garde son défilement quand un paragraphe
// s'insère au-dessus (son numéro de feuille change).
#[gpui::test]
fn c50_code_scroll_follows_its_content(cx: &mut TestAppContext) {
    let code = format!("```\n{}\n```", "mot_".repeat(120));
    let (reader, cx) = open_doc(cx, &code);
    let left = |reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize| {
        reader.read_with(cx, |r, _| r.layouts[leaf].as_ref().unwrap().bounds().left())
    };
    let start = left(&reader, cx, 0);
    let p = at(&reader, cx, 0, 0);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: p,
        delta: gpui::ScrollDelta::Pixels(point(px(-200.), px(0.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
    assert!(left(&reader, cx, 0) < start - px(100.), "défilement préparatoire raté");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&format!("Au-dessus.\n\n{code}"))), cx));
    cx.run_until_parked();
    assert!(left(&reader, cx, 1) < start - px(100.), "le bloc est revenu au début");
}

// C50 — de même pour un tableau trop large.
#[gpui::test]
fn c50_table_scroll_follows_its_content(cx: &mut TestAppContext) {
    let cols = 30;
    let row = |c: &str| format!("|{}\n", format!(" {c} |").repeat(cols));
    let table = format!("{}{}{}", row("titre_de_colonne"), row("---"), row("cellule_longue"));
    let (reader, cx) = open_doc(cx, &table);
    let left = |reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize| {
        reader.read_with(cx, |r, _| r.layouts[leaf].as_ref().unwrap().bounds().left())
    };
    let start = left(&reader, cx, 0);
    let p = at(&reader, cx, 0, 0);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: p,
        delta: gpui::ScrollDelta::Pixels(point(px(-200.), px(0.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
    assert!(left(&reader, cx, 0) < start - px(100.), "le tableau trop large ne défile pas");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&format!("Au-dessus.\n\n{table}"))), cx));
    cx.run_until_parked();
    assert!(left(&reader, cx, 1) < start - px(100.), "le tableau est revenu au début");
}

/// Défile la vue pour que le titre `anchor` soit 40 px au-dessus de son haut.
fn scroll_above(reader: &Entity<Reader>, cx: &mut VisualTestContext, anchor: &str) -> Pixels {
    // Deux fois : jamais dessiné, le titre n'a d'abord qu'une position
    // estimée, exacte une fois dessiné.
    for _ in 0..2 {
        let y = heading_offset(reader, cx, anchor);
        reader.update(cx, |r, cx| {
            let now = r.scroll.offset().y;
            r.scroll.set_offset(point(px(0.), now - (y + px(40.))));
            cx.notify();
        });
        cx.run_until_parked();
    }
    let before = heading_offset(reader, cx, anchor);
    assert!((before + px(40.)).abs() < px(1.), "défilement préparatoire raté : {before:?}");
    before
}

fn reload(reader: &Entity<Reader>, cx: &mut VisualTestContext, md: &str) {
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(md)), cx));
    cx.run_until_parked();
}

// C15 E — une édition sous le titre de la vue ne la déplace pas.
#[gpui::test]
fn c15_edit_below_the_top_heading_keeps_the_view(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    let before = scroll_above(&reader, cx, "section-5");
    let edited = md.replacen("## Section 5\n\n", &format!("## Section 5\n\n{}", "Ajout.\n\n".repeat(30)), 1);
    reload(&reader, cx, &edited);
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "titre déplacé : {before:?} → {after:?}");
}

// C15 E — un état intermédiaire vide, puis le document plein : la vue tient.
#[gpui::test]
fn c15_empty_intermediate_state_keeps_the_mark(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Le maintien sur la section (C15), sans le suivi des modifications (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let before = scroll_above(&reader, cx, "section-5");
    reload(&reader, cx, "");
    reload(&reader, cx, &md);
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "position perdue : {before:?} → {after:?}");
}

// C15 E — deux rechargements avant une image : la marque d'avant vaut.
#[gpui::test]
fn c15_two_reloads_before_a_frame_keep_the_mark(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Le maintien sur la section (C15), sans le suivi des modifications (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let before = scroll_above(&reader, cx, "section-5");
    let longer = sections(20, &"Insertion en tête.\n\n".repeat(8));
    reader.update(cx, |r, cx| {
        r.reload_doc(Ok(maud_doc::parse(&format!("Autre.\n\n{md}"))), cx);
        r.reload_doc(Ok(maud_doc::parse(&longer)), cx);
    });
    cx.run_until_parked();
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "position perdue : {before:?} → {after:?}");
}

// C15 E — un contenu qui change de taille après le rechargement (ici, la police
// relue) : la vue reste au titre.
#[gpui::test]
fn c15_later_resize_keeps_the_heading(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Le maintien sur la section (C15), sans le suivi des modifications (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let before = scroll_above(&reader, cx, "section-5");
    reload(&reader, cx, &format!("Avant.\n\n{md}"));
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = 24"), cx));
    cx.run_until_parked();
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "titre déplacé : {before:?} → {after:?}");
}

// C15 E — l'utilisateur défile : la vue est à lui, la marque ne la ramène pas.
#[gpui::test]
fn c15_user_scroll_drops_the_mark(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Le maintien sur la section (C15), sans le suivi des modifications (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let before = scroll_above(&reader, cx, "section-5");
    reload(&reader, cx, &format!("Avant.\n\n{md}"));
    let p = point(px(960.), px(500.));
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: p,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-300.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
    let after = heading_offset(&reader, cx, "section-5");
    assert!(
        (after - (before - px(300.))).abs() < px(1.),
        "défilement de l'utilisateur annulé : {before:?} → {after:?}"
    );
    // La mise en page change ensuite : une marque restée ramènerait la vue au titre.
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = 24"), cx));
    cx.run_until_parked();
    let resized = heading_offset(&reader, cx, "section-5");
    assert!((resized - before).abs() > px(50.), "la marque a repris la vue après le défilement : {resized:?}");
}

// C49 — un glisser repris après le rechargement ne sélectionne rien.
#[gpui::test]
fn c49_drag_across_a_reload_selects_nothing(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "# Un\n\nDeux trois quatre.\n\nCinq six.");
    let from = at(&reader, cx, 1, 0);
    let to = at(&reader, cx, 1, 6);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    assert!(!reader.read_with(cx, |r, _| r.selection.is_empty()), "témoin : le glisser sélectionne");
    reload(&reader, cx, "# Un\n\nDeux trois quatre.\n\nCinq six sept.");
    let further = at(&reader, cx, 2, 4);
    cx.simulate_mouse_move(further, Some(MouseButton::Left), Modifiers::none());
    assert!(reader.read_with(cx, |r, _| r.selection.is_empty()), "le glisser a continué dans le nouveau document");
}

// C49 — un lien appuyé avant le rechargement ne s'ouvre pas au relâchement.
#[gpui::test]
fn c49_link_pressed_before_a_reload_does_not_open(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, LINKS);
    let p = at(&reader, cx, 0, 6);
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
    reload(&reader, cx, "Plus de lien ici, rien que du texte.");
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
    assert_eq!(cx.opened_url(), None);
}

// C49 — un document identique ne change rien : la sélection reste.
#[gpui::test]
fn c49_identical_document_keeps_the_selection(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    cx.simulate_keystrokes("ctrl-a");
    reload(&reader, cx, DOC);
    assert!(
        !reader.read_with(cx, |r, _| r.selection.is_empty()),
        "sélection perdue sur un enregistrement sans changement"
    );
}

/// Fait défiler de 200 px vers la droite la feuille `leaf`, souris dessus.
fn scroll_right(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) {
    let p = at(reader, cx, leaf, 0);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: p,
        delta: gpui::ScrollDelta::Pixels(point(px(-200.), px(0.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
}

fn left_of(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> Pixels {
    reader.read_with(cx, |r, _| r.layouts[leaf].as_ref().unwrap().bounds().left())
}

// C50 — un bloc de code inséré au-dessus ne prend pas le défilement d'un autre.
#[gpui::test]
fn c50_code_block_inserted_above_does_not_steal_the_scroll(cx: &mut TestAppContext) {
    let block = |w: &str| format!("```\n{}\n```\n\n", w.repeat(120));
    let (a, b, c) = (block("a_"), block("b_"), block("c_"));
    let (reader, cx) = open_doc(cx, &format!("{a}{b}"));
    let start = left_of(&reader, cx, 1);
    scroll_right(&reader, cx, 1);
    assert!(left_of(&reader, cx, 1) < start - px(100.), "défilement préparatoire raté");
    reload(&reader, cx, &format!("{c}{a}{b}"));
    assert!(left_of(&reader, cx, 2) < start - px(100.), "le bloc défilé est revenu au début");
    assert!((left_of(&reader, cx, 1) - start).abs() < px(1.), "un autre bloc a pris le défilement");
}

// C50 — deux blocs identiques défilent chacun pour soi.
#[gpui::test]
fn c50_identical_blocks_scroll_apart(cx: &mut TestAppContext) {
    let block = format!("```\n{}\n```\n\n", "x_".repeat(120));
    let (reader, cx) = open_doc(cx, &format!("{block}{block}"));
    let start = left_of(&reader, cx, 1);
    scroll_right(&reader, cx, 0);
    assert!(left_of(&reader, cx, 0) < start - px(100.), "défilement préparatoire raté");
    assert!((left_of(&reader, cx, 1) - start).abs() < px(1.), "le jumeau a défilé aussi");
}

// C50 — un tableau étroit garde la largeur de la colonne.
#[gpui::test]
fn c50_narrow_table_fills_the_column(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &format!("{}\n\n| a | b |\n|---|---|\n| c | d |", "mot ".repeat(60)));
    let (para, cell) = reader.read_with(cx, |r, _| {
        let right = |l: usize| r.layouts[l].as_ref().unwrap().bounds().right();
        (right(0), right(2))
    });
    assert!(cell > para - px(40.), "tableau rétréci : dernière cellule à {cell:?}, colonne à {para:?}");
}

const FLOW: &str = "flowchart LR\n  A[Un] --> B[Deux]";

/// La feuille du premier diagramme.
fn mermaid_leaf(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> usize {
    reader
        .read_with(cx, |r, _| {
            r.doc.blocks.iter().find_map(|b| match b {
                maud_doc::Block::Mermaid { leaf } => Some(*leaf),
                _ => None,
            })
        })
        .expect("un diagramme")
}

fn ready_count(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> usize {
    reader.read_with(cx, |r, _| {
        r.pictures
            .keys()
            .into_iter()
            .filter(|k| matches!(r.pictures.get(*k), Some(crate::pictures::Entry::Ready { .. })))
            .count()
    })
}

// C51 — la première image montre la source ; le diagramme la remplace une fois prêt.
#[gpui::test]
fn c51_source_first_then_the_diagram(cx: &mut TestAppContext) {
    use gpui::AppContext as _;
    cx.update(bind_keys);
    let doc = maud_doc::parse(&format!("Avant.\n\n```mermaid\n{FLOW}\n```\n\nAprès."));
    let leaf = 1;
    // Ouverte sans attendre les tâches : la première image, telle quelle.
    let window = cx.update(|cx| {
        cx.open_window(Default::default(), |window, cx| {
            cx.new(|cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), Config::default(), fonts(), window, cx))
        })
        .unwrap()
    });
    let drawn = |cx: &mut TestAppContext| {
        window.update(cx, |r, _, _| (r.layouts[leaf].is_some(), r.layouts[leaf + 1].is_some())).unwrap()
    };
    assert_eq!(drawn(cx), (true, true), "première image : la source n'est pas montrée");
    cx.run_until_parked();
    cx.executor().advance_clock(super::PICTURES_SETTLE);
    cx.run_until_parked();
    assert_eq!(drawn(cx), (false, true), "le diagramme n'a pas remplacé sa source");
    let ready = window
        .update(cx, |r, _, _| {
            matches!(
                r.pictures.get(r.pictures.keys().into_iter().next().unwrap()),
                Some(crate::pictures::Entry::Ready { .. })
            )
        })
        .unwrap();
    assert!(ready);
}

// C51 — un rechargement qui garde le diagramme ne le refait pas ; modifié, il
// est refait ; retiré, il quitte le cache.
#[gpui::test]
fn c51_cache_follows_the_document(cx: &mut TestAppContext) {
    let block = |src: &str| format!("```mermaid\n{src}\n```\n\n");
    let (reader, cx) = open_doc(cx, &format!("Un.\n\n{}", block(FLOW)));
    let renders = |reader: &Entity<Reader>, cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.pictures.renders);
    assert_eq!(renders(&reader, cx), 1);
    reload(&reader, cx, &format!("Un, modifié.\n\n{}", block(FLOW)));
    assert_eq!(renders(&reader, cx), 1, "diagramme inchangé refait");
    reload(&reader, cx, &format!("Un.\n\n{}", block("flowchart LR\n  A[Un] --> C[Trois]")));
    assert_eq!(renders(&reader, cx), 2, "diagramme modifié non refait");
    assert_eq!(ready_count(&reader, cx), 1, "l'ancien diagramme est resté en cache");
    reload(&reader, cx, "Plus de diagramme.");
    assert!(reader.read_with(cx, |r, _| r.pictures.keys().is_empty()), "diagramme retiré resté en cache");
}

// C17 E — un diagramme invalide : sa source dessinée, l'erreur du moteur, le
// reste du document intact.
#[gpui::test]
fn c17_invalid_diagram_shows_its_source(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Avant.\n\n```mermaid\npas un diagramme\n```\n\nAprès.");
    let leaf = mermaid_leaf(&reader, cx);
    reader.read_with(cx, |r, _| {
        assert!(r.layouts[leaf].is_some(), "source non dessinée");
        assert!(r.layouts[leaf + 1].is_some(), "la suite du document n'est pas dessinée");
        let failed: Vec<String> = r
            .pictures
            .keys()
            .into_iter()
            .filter_map(|k| match r.pictures.get(k) {
                Some(crate::pictures::Entry::Failed(e)) => Some(e.clone()),
                _ => None,
            })
            .collect();
        assert!(failed.len() == 1 && failed[0].contains("unexpected token"), "{failed:?}");
    });
    assert_drawn_is_model(&reader, cx);
}

// C18 E — un changement d'apparence redonne le diagramme dans l'autre palette.
#[gpui::test]
fn c18_appearance_change_rerenders_the_diagram(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &format!("```mermaid\n{FLOW}\n```"));
    let keys = |reader: &Entity<Reader>, cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.pictures.keys());
    let light = keys(&reader, cx);
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    let dark = keys(&reader, cx);
    assert_eq!(dark.len(), 1);
    assert!(light.is_disjoint(&dark), "même diagramme gardé après le passage au sombre");
    let scale = cx.update(|window, _| window.scale_factor());
    let want = reader.read_with(cx, |r, _| {
        crate::pictures::Job::Diagram(FLOW.into()).key(&crate::pictures::Looks::new(&r.look), scale)
    });
    assert!(dark.contains(&want), "le diagramme n'est pas celui de la palette sombre");
    assert_eq!(ready_count(&reader, cx), 1);
}

/// Une image PNG unie de `w` × `h` pixels.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// La taille de l'image que gpui garde pour `path`, une fois chargée.
fn cached_size(cx: &mut VisualTestContext, path: &std::path::Path) -> Option<(i32, i32)> {
    let resource = gpui::Resource::Path(path.into());
    cx.update(|window, cx| {
        let image = window.get_asset::<gpui::ImgResourceLoader>(&resource, cx)?.ok()?;
        let size = image.size(0);
        Some((size.width.0, size.height.0))
    })
}

// C53 — au rechargement, une image modifiée sur disque est relue, même quand le
// document est le même.
#[gpui::test]
fn c53_modified_image_is_reread_on_reload(cx: &mut TestAppContext) {
    let dir = scratch("image");
    let img = dir.join("schema.png");
    std::fs::write(&img, png(4, 3)).unwrap();
    let md = "![schéma](schema.png)";
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let d = dir.clone();
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    cx.run_until_parked();
    assert_eq!(cached_size(cx, &img), Some((4, 3)), "témoin : l'image est chargée");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&img, png(8, 5)).unwrap();
    reload(&reader, cx, md);
    assert_eq!(cached_size(cx, &img), Some((8, 5)), "l'ancienne image est restée");
    std::fs::remove_dir_all(&dir).ok();
}

/// La taille affichée du diagramme prêt (largeur, hauteur logiques).
fn ready_size(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> (Pixels, Pixels) {
    reader.read_with(cx, |r, _| {
        r.pictures
            .keys()
            .into_iter()
            .find_map(|k| match r.pictures.get(k) {
                Some(crate::pictures::Entry::Ready { width, height, .. }) => Some((px(*width), px(*height))),
                _ => None,
            })
            .expect("un diagramme prêt")
    })
}

// C52 E — un diagramme plus large que la colonne garde sa taille et défile ;
// un diagramme étroit, à sa taille aussi, sans bandes vides.
#[gpui::test]
fn c52_wide_diagram_keeps_its_size_and_scrolls(cx: &mut TestAppContext) {
    let nodes: Vec<String> = (0..14).map(|i| format!("N{i}[Étape numéro {i}]")).collect();
    let wide = format!("flowchart LR\n  {}", nodes.join(" --> "));
    let (reader, cx) = open_doc(cx, &format!("{}\n\n```mermaid\n{wide}\n```", "mot ".repeat(60)));
    let (width, height) = ready_size(&reader, cx);
    let column = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().size.width);
    assert!(width > column * 2., "témoin : diagramme large ({width:?} pour {column:?})");
    let shown = cx.debug_bounds("diagram").expect("diagramme peint");
    assert!(
        (shown.size.width - width).abs() < px(1.) && (shown.size.height - height).abs() < px(1.),
        "affiché en {:?} au lieu de {width:?}×{height:?}",
        shown.size
    );
    let p = shown.origin + point(px(20.), shown.size.height / 2.);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: p,
        delta: gpui::ScrollDelta::Pixels(point(px(-300.), px(0.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
    let moved = cx.debug_bounds("diagram").unwrap();
    assert!(moved.left() < shown.left() - px(200.), "le diagramme large ne défile pas");
}

#[gpui::test]
fn c52_narrow_diagram_is_shown_at_its_size(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &format!("```mermaid\n{FLOW}\n```"));
    let (width, height) = ready_size(&reader, cx);
    let shown = cx.debug_bounds("diagram").expect("diagramme peint");
    assert!(
        (shown.size.width - width).abs() < px(1.) && (shown.size.height - height).abs() < px(1.),
        "{:?}",
        shown.size
    );
    // La largeur logique ne dépend pas de l'échelle 2 de la fenêtre de test.
    let svg_width = {
        let look = reader.read_with(cx, |r, _| crate::pictures::look(&r.look));
        maud_doc::diagram::rasterize(&maud_doc::diagram::svg(FLOW, &look).unwrap(), 1.).unwrap().width
    };
    assert!((f32::from(width) - svg_width as f32).abs() <= 1., "largeur {width:?} pour un SVG de {svg_width} px");
}

// C53 — une image dans une citation, réécrite avec une date ancienne, est relue.
#[gpui::test]
fn c53_nested_image_with_old_date_is_reread(cx: &mut TestAppContext) {
    let dir = scratch("image-ancienne");
    let img = dir.join("schema.png");
    std::fs::write(&img, png(4, 3)).unwrap();
    let md = "> Voir :\n>\n> ![schéma](schema.png)";
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let d = dir.clone();
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    cx.run_until_parked();
    assert_eq!(cached_size(cx, &img), Some((4, 3)), "témoin : l'image est chargée");
    std::fs::write(&img, png(8, 5)).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
    std::fs::File::options().write(true).open(&img).unwrap().set_modified(old).unwrap();
    reload(&reader, cx, md);
    assert_eq!(cached_size(cx, &img), Some((8, 5)), "image imbriquée ou datée d'hier non relue");
    std::fs::remove_dir_all(&dir).ok();
}

// C54 — chaque colonne prend la largeur de sa cellule la plus longue, bornée ;
// alignée d'une ligne à l'autre ; une cellule trop longue se replie et agrandit
// sa ligne, sans chevaucher la suivante.
#[gpui::test]
fn c54_columns_fit_their_content(cx: &mut TestAppContext) {
    // Certains en-têtes plus longs que leurs voisins, comme à police réelle.
    let head: Vec<String> =
        (1..=8).map(|i| if i % 3 == 0 { format!("Colonne {i}{i}") } else { format!("Colonne {i}") }).collect();
    let long = "mot ".repeat(30);
    let mut body = vec!["valeur".to_string(); 8];
    body[1] = long.trim().to_string();
    // Plus longue que son en-tête, sous la borne : elle élargit sa colonne.
    body[0] = "valeur bien plus longue".to_string();
    let md = format!(
        "| {} |\n|{}\n| {} |\n| {} |",
        head.join(" | "),
        "---|".repeat(8),
        body.join(" | "),
        ["fin"; 8].join(" | ")
    );
    // Une colonne assez large pour le tableau à ses largeurs idéales : trop
    // étroite, il se répartit (C90, rectifié le 2026-12-09).
    cx.update(bind_keys);
    let mut config = Config::default();
    config.layout.max_width = 400.;
    let doc = maud_doc::parse(&md);
    let (reader, cx) = cx
        .add_window_view(|window, cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), config, fonts(), window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    reader.read_with(cx, |r, _| {
        let at = |l: usize| r.layouts[l].as_ref().unwrap();
        let end = |l: usize| {
            let layout = at(l);
            layout.position_for_index(r.doc.text(l).content.len()).unwrap().y + layout.line_height()
        };
        for c in 0..8 {
            let (h, v, f) = (at(c), at(8 + c), at(16 + c));
            assert!(end(c) <= h.bounds().top() + h.line_height() + px(0.5), "colonne {} : en-tête replié", c + 1);
            assert!(end(c) <= v.bounds().top(), "colonne {} : en-tête sur la valeur", c + 1);
            assert!(
                end(8 + c) <= f.bounds().top(),
                "colonne {} : cellule sur la ligne suivante ({:?} > {:?})",
                c + 1,
                end(8 + c),
                f.bounds().top()
            );
            assert!(
                (h.bounds().left() - v.bounds().left()).abs() < px(0.5)
                    && (v.bounds().left() - f.bounds().left()).abs() < px(0.5),
                "colonne {} désalignée",
                c + 1
            );
        }
        assert!(
            end(8) <= at(8).bounds().top() + at(8).line_height() + px(0.5),
            "colonne réglée sur l'en-tête seul : cellule repliée"
        );
        let cell = at(9).bounds();
        // Étiré à la colonne, le tableau dépasse les 360 px de base ; sans la
        // borne, ses trente mots tiendraient pourtant sur une ligne.
        assert!(end(9) > cell.top() + at(9).line_height() * 2., "cellule longue non bornée : {cell:?}");
    });
}

// C54 — un tableau large ne pousse pas la colonne : le texte autour revient
// à la ligne dans la fenêtre.
#[gpui::test]
fn c54_wide_table_does_not_widen_the_column(cx: &mut TestAppContext) {
    let head: Vec<String> = (1..=8).map(|i| format!("Colonne {i}")).collect();
    let md = format!(
        "{}\n\n| {} |\n|{}\n| {} |",
        "mot ".repeat(80),
        head.join(" | "),
        "---|".repeat(8),
        ["valeur"; 8].join(" | ")
    );
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_resize(gpui::size(px(600.), px(500.)));
    cx.run_until_parked();
    let para = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds());
    assert!(para.right() <= px(600.), "paragraphe poussé jusqu'à {:?}", para.right());
}

// C55 — un mot plus long que la colonne, dans une liste ou une note, n'élargit
// ni son bloc ni le document.
#[gpui::test]
fn c55_long_word_in_list_or_note_wraps_in_the_window(cx: &mut TestAppContext) {
    let url = format!("https://example.org/{}", "segment/".repeat(30));
    let md = format!("- court\n- Lien : {url}\n\nTexte[^n].\n\n[^n]: Note : {url}");
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_resize(gpui::size(px(600.), px(500.)));
    cx.run_until_parked();
    reader.read_with(cx, |r, _| {
        let witness = r.layouts[0].as_ref().unwrap().bounds();
        assert!(witness.right() <= px(600.), "témoin : élément court à {:?}", witness.right());
        for (i, l) in r.layouts.iter().enumerate() {
            let b = l.as_ref().unwrap().bounds();
            assert!(
                b.right() <= px(600.),
                "feuille {i} poussée jusqu'à {:?} : {:?}",
                b.right(),
                r.doc.text(i).content.chars().take(20).collect::<String>()
            );
        }
    });
}

// C54 — une cellule longue dans un tableau étroit : bornée, elle se replie, et
// le tableau tient dans la colonne.
#[gpui::test]
fn c54_long_cell_keeps_a_narrow_table_in_the_column(cx: &mut TestAppContext) {
    let md = format!("| Court | Long |\n|---|---|\n| court | {} |", "mot ".repeat(60));
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_resize(gpui::size(px(600.), px(500.)));
    cx.run_until_parked();
    let (short, long) =
        reader.read_with(cx, |r, _| (r.layouts[2].as_ref().unwrap().bounds(), r.layouts[3].as_ref().unwrap().bounds()));
    assert!(short.size.width > px(40.), "témoin : la colonne courte existe ({short:?})");
    assert!(long.right() <= px(600.), "tableau étroit poussé jusqu'à {:?}", long.right());
}

/// La clé de la formule `tex`, à l'encre `ink` (le corps sans `ink`) et à
/// la taille `size` (le corps sans `size`).
fn math_key(
    reader: &Entity<Reader>,
    cx: &mut VisualTestContext,
    tex: &str,
    display: bool,
    ink: Option<u32>,
    size: Option<f32>,
) -> u64 {
    let scale = cx.update(|window, _| window.scale_factor());
    reader.read_with(cx, |r, _| {
        let look =
            maud_doc::math::Look { ink: ink.unwrap_or(r.look.palette.ink), size: size.unwrap_or(r.look.body_size) };
        crate::pictures::Job::Math { tex: tex.into(), display, look }.key(&crate::pictures::Looks::new(&r.look), scale)
    })
}

/// L'image prête de la formule inline `tex` du corps, et ce qu'elle mesure.
fn inline_ready(reader: &Entity<Reader>, cx: &mut VisualTestContext, tex: &str) -> (f32, f32, f32) {
    let key = math_key(reader, cx, tex, false, None, None);
    reader.read_with(cx, |r, _| match r.pictures.get(key) {
        Some(crate::pictures::Entry::Ready { width, height, baseline, .. }) => (*width, *height, *baseline),
        other => {
            panic!("formule {tex} pas prête : {}", if other.is_some() { "en attente ou en échec" } else { "absente" })
        }
    })
}

// C57 — une formule inline prête est dans la ligne, à sa largeur, sur la ligne
// de base du texte ; le texte qui suit est décalé d'autant.
#[gpui::test]
fn c57_inline_formula_sits_on_the_text_baseline(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, r"Avant $\frac{a}{b}$ après.");
    let (width, _, baseline) = inline_ready(&reader, cx, r"\frac{a}{b}");
    let (bounds, start, end, line_top, line_height, splice) = reader.read_with(cx, |r, _| {
        let painted = r.painted.borrow();
        let [(0, bounds)] = painted.as_slice() else { panic!("formule non peinte : {painted:?}") };
        let splice = r.splices[0][0].clone();
        let l = r.layouts[0].as_ref().unwrap();
        let (start, end) =
            (l.position_for_index(splice.display.start).unwrap(), l.position_for_index(splice.display.end).unwrap());
        (*bounds, start, end, start.y, l.line_height(), splice)
    });
    assert_eq!(splice.model, 6..19, "la source dans le modèle");
    // À sa largeur, et le texte qui suit décalé d'autant.
    assert!((f32::from(bounds.size.width) - width).abs() < 0.5);
    // L'espace couvre l'image sans la rogner, à moins d'un caractère près.
    let (room, glyph) = (
        f32::from(end.x - start.x),
        reader.read_with(cx, |r, _| {
            f32::from(r.layouts[0].as_ref().unwrap().position_for_index(splice.display.start + 1).unwrap().x - start.x)
        }),
    );
    assert!(room >= width - 0.5 && room - width <= glyph + 0.5, "espace réservé de {room} pour {width}");
    assert!(bounds.left() >= start.x - px(1.) && bounds.right() <= end.x + px(1.), "formule hors de son espace");
    let (center, room_center) = ((bounds.left() + bounds.right()) / 2., (start.x + end.x) / 2.);
    assert!((center - room_center).abs() <= px(0.5), "formule décentrée : {center:?} pour {room_center:?}");
    // Sa ligne de base sur celle du texte, tirée des métriques de la police.
    let text_base = cx.update(|window, _| {
        let ts = window.text_system();
        let id = ts.resolve_font(&gpui::font("Inter"));
        let size = px(16.);
        let (a, d) = (ts.ascent(id, size), ts.descent(id, size));
        line_top + (line_height - a - d) / 2. + a
    });
    let formula_base = bounds.top() + px(baseline);
    assert!(
        (formula_base - text_base).abs() <= px(1.),
        "ligne de base de la formule à {formula_base:?}, du texte à {text_base:?}"
    );
}

// C57 — une formule ne se coupe jamais entre deux lignes, quelle que soit sa
// place dans la ligne ; témoin : à l'une d'elles, elle passe à la suivante.
#[gpui::test]
fn c57_inline_formula_never_breaks(cx: &mut TestAppContext) {
    let tex = r"\sum_{i=1}^{n} a_i b_i c_i d_i e_i";
    let mut wrapped = false;
    for k in 0..16 {
        let (reader, cx) = open_doc(cx, &format!("{}${tex}$ fin.", "mot ".repeat(k)));
        cx.simulate_resize(gpui::size(px(400.), px(500.)));
        cx.run_until_parked();
        let (_, _, baseline) = inline_ready(&reader, cx, tex);
        reader.read_with(cx, |r, _| {
            let s = &r.splices[0][0];
            let l = r.layouts[0].as_ref().unwrap();
            // Le deuxième caractère : au premier, gpui rend la fin de la ligne d'avant.
            let (first, a, b) = (
                l.position_for_index(0).unwrap(),
                l.position_for_index(s.display.start + 1).unwrap(),
                l.position_for_index(s.display.end - 1).unwrap(),
            );
            assert_eq!(a.y, b.y, "formule coupée entre deux lignes après {k} mots");
            wrapped |= k > 0 && a.y > first.y;
            // Peinte sur sa ligne, pas en fin de la précédente : sa ligne de base y tombe.
            let base = r.painted.borrow()[0].1.top() + px(baseline);
            assert!(base > a.y && base < a.y + l.line_height(), "formule peinte hors de sa ligne après {k} mots");
        });
    }
    assert!(wrapped, "témoin : la formule n'est jamais passée à la ligne suivante");
}

// C57 — une sélection qui traverse la formule copie sa source.
#[gpui::test]
fn c57_selection_across_formula_copies_its_source(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, r"Avant $\frac{a}{b}$ après.");
    inline_ready(&reader, cx, r"\frac{a}{b}");
    let shown = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().len());
    let (from, to) = (at(&reader, cx, 0, 0), at(&reader, cx, 0, shown - 1));
    drag(cx, from, to);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some(r"Avant $\frac{a}{b}$ après"));
}

// C20 — une formule invalide montre sa source, en monospace, au fil du paragraphe.
#[gpui::test]
fn c20_invalid_inline_formula_shows_its_source_in_monospace(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, r"Avant $\frac{a}$ après.");
    reader.read_with(cx, |r, _| {
        let failed = r
            .pictures
            .keys()
            .into_iter()
            .filter(|k| matches!(r.pictures.get(*k), Some(crate::pictures::Entry::Failed(_))))
            .count();
        assert_eq!(failed, 1, "témoin : la formule a échoué");
        let l = r.layouts[0].as_ref().unwrap();
        assert_eq!(l.text(), r"Avant $\frac{a}$ après.", "paragraphe ou source altérés");
        let runs = r.drawn[0].as_ref().unwrap();
        let mut at = 0;
        let mut source_font = None;
        for run in runs {
            if at == 6 {
                source_font = Some(run.font.family.clone());
            }
            at += run.len;
        }
        assert_eq!(source_font.as_ref(), Some(&r.look.code), "source non monospace");
        assert!(r.painted.borrow().is_empty(), "image peinte pour une formule invalide");
    });
}

// C58 — un passage clair/sombre refait les formules à l'encre de la palette ;
// la clé distingue inline et bloc, et un bloc est composé en display.
#[gpui::test]
fn c58_formulas_follow_the_theme(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Soit $x$.\n\n$$\nx\n$$");
    let light = reader.read_with(cx, |r, _| r.pictures.keys());
    let (inline, block) = (math_key(&reader, cx, "x", false, None, None), math_key(&reader, cx, "x", true, None, None));
    assert_ne!(inline, block, "inline et bloc partagent une image");
    assert!(light.contains(&inline) && light.contains(&block), "formules absentes ou bloc composé inline");
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    let dark = reader.read_with(cx, |r, _| r.pictures.keys());
    assert_eq!(dark.len(), 2);
    assert!(light.is_disjoint(&dark), "formules gardées après le passage au sombre");
    let ink = reader.read_with(cx, |r, _| r.look.palette.ink);
    assert_eq!(ink, crate::look::DARK.ink, "témoin : palette sombre");
    assert!(dark.contains(&math_key(&reader, cx, "x", false, Some(ink), None)), "formule hors de l'encre sombre");
    assert_eq!(ready_count(&reader, cx), 2);
}

// C58 — un bloc maths plus large que la colonne garde sa taille et défile.
#[gpui::test]
fn c58_wide_block_formula_scrolls(cx: &mut TestAppContext) {
    let terms: Vec<String> = (1..=30).map(|i| format!("a_{{{i}}}")).collect();
    let (reader, cx) = open_doc(cx, &format!("$$\n{}\n$$", terms.join(" + ")));
    cx.simulate_resize(gpui::size(px(600.), px(500.)));
    cx.run_until_parked();
    assert_eq!(ready_count(&reader, cx), 1);
    let shown = cx.debug_bounds("math").expect("bloc maths peint");
    assert!(shown.size.width > px(600.), "bloc ramené à la colonne : {:?}", shown.size);
}

// C57 — la taille et l'encre d'une formule sont celles de son bloc : l'espace
// réservé reste à la largeur de l'image dans un titre ou une note de bas de page.
#[gpui::test]
fn c57_formula_takes_its_block_size_and_ink(cx: &mut TestAppContext) {
    let (reader, cx) =
        open_doc(cx, "# Titre $a+b$ fin\n\n> Cité $c$ fin.\n\nTexte[^n].\n\n[^n]: Note $\\frac{d}{e}$ fin.");
    let (body, muted) = reader.read_with(cx, |r, _| (r.look.body_size, r.look.palette.muted));
    let keys = reader.read_with(cx, |r, _| r.pictures.keys());
    assert!(
        keys.contains(&math_key(&reader, cx, "a+b", false, None, Some(body * 2.))),
        "formule du titre pas à la taille du titre"
    );
    assert!(
        keys.contains(&math_key(&reader, cx, "c", false, Some(muted), None)),
        "formule citée pas à l'encre de la citation"
    );
    assert!(
        keys.contains(&math_key(&reader, cx, r"\frac{d}{e}", false, Some(muted), Some(body * 0.875))),
        "formule de la note pas à sa taille"
    );
    reader.read_with(cx, |r, _| {
        let painted = r.painted.borrow();
        assert_eq!(painted.len(), 3, "formules peintes : {painted:?}");
        for (leaf, bounds) in painted.iter() {
            let s = &r.splices[*leaf][0];
            let l = r.layouts[*leaf].as_ref().unwrap();
            let (a, b) =
                (l.position_for_index(s.display.start + 1).unwrap(), l.position_for_index(s.display.end).unwrap());
            let lead = f32::from(
                l.position_for_index(s.display.start + 1).unwrap().x - l.position_for_index(s.display.start).unwrap().x,
            );
            let room = b.x - a.x + px(lead);
            assert!(
                room >= bounds.size.width - px(0.5) && room - bounds.size.width <= px(lead) + px(0.5),
                "feuille {leaf} : espace de {room:?} pour une image de {:?}",
                bounds.size.width
            );
        }
    });
}

// C57 — une formule plus haute que la ligne agrandit l'interligne : elle ne
// déborde pas sur les lignes voisines.
#[gpui::test]
fn c57_tall_formula_grows_the_line(cx: &mut TestAppContext) {
    let tex = r"\begin{pmatrix} a \\ b \\ c \end{pmatrix}";
    let (reader, cx) = open_doc(cx, &format!("{}${tex}$ {}", "mot ".repeat(20), "mot ".repeat(40)));
    let (_, height, _) = inline_ready(&reader, cx, tex);
    reader.read_with(cx, |r, _| {
        let l = r.layouts[0].as_ref().unwrap();
        assert!(
            height > f32::from(r.look.body_size * r.look.line_height),
            "témoin : formule plus haute qu'une ligne ({height})"
        );
        let s = &r.splices[0][0];
        let top = l.position_for_index(s.display.start + 1).unwrap().y;
        let bounds = r.painted.borrow()[0].1;
        assert!(
            bounds.top() >= top - px(0.5) && bounds.bottom() <= top + l.line_height() + px(0.5),
            "formule hors de sa ligne : {bounds:?}, ligne {top:?} + {:?}",
            l.line_height()
        );
    });
}

// C57 — plusieurs formules dans une feuille : la copie rend la source exacte.
#[gpui::test]
fn c57_copy_across_two_formulas(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, r"$a$ et $\frac{b}{c}$ fin.");
    inline_ready(&reader, cx, "a");
    inline_ready(&reader, cx, r"\frac{b}{c}");
    let shown = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().len());
    let (from, to) = (at(&reader, cx, 0, 0), at(&reader, cx, 0, shown - 1));
    drag(cx, from, to);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some(r"$a$ et $\frac{b}{c}$ fin"));
}

// C57 — `to_model` cumule les écarts, et ramène un espace réservé à ses bords.
#[test]
fn c57_to_model_accumulates_shifts() {
    use super::{Splice, to_model};
    let splices = [Splice { model: 6..19, display: 6..9 }, Splice { model: 25..30, display: 15..17 }];
    assert_eq!(to_model(&splices, 3), 3, "avant la première formule");
    assert_eq!(to_model(&splices, 6), 6, "début du premier espace");
    assert_eq!(to_model(&splices, 8), 19, "fin du premier espace");
    assert_eq!(to_model(&splices, 9), 19, "juste après la première formule");
    assert_eq!(to_model(&splices, 12), 22, "entre les deux");
    assert_eq!(to_model(&splices, 17), 30, "juste après la seconde");
    assert_eq!(to_model(&splices, 20), 33, "après la seconde");
}

// C57 — un lien après une formule prête s'ouvre au clic.
#[gpui::test]
fn c57_link_after_formula_opens(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, r"$\frac{a}{b}$ voir [le site](https://x.org).");
    inline_ready(&reader, cx, r"\frac{a}{b}");
    let p = reader.read_with(cx, |r, _| {
        let l = r.layouts[0].as_ref().unwrap();
        let at = l.text().find("le site").unwrap() + 2;
        let p = l.position_for_index(at).unwrap();
        point(p.x + px(1.), p.y + l.line_height() / 2.)
    });
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("https://x.org"));
}

// C57 — une sélection qui coupe la source d'une formule en échec ne la duplique pas.
#[gpui::test]
fn c57_partial_selection_of_failed_source(cx: &mut TestAppContext) {
    let md = r"Avant $\frac{a}$ après.";
    let (reader, cx) = open_doc(cx, md);
    reader.update(cx, |r, cx| {
        r.selection = maud_doc::selection::Selection {
            anchor: maud_doc::selection::Pos { leaf: 0, offset: 10 },
            head: maud_doc::selection::Pos { leaf: 0, offset: md.len() },
        };
        cx.notify();
    });
    cx.run_until_parked();
    reader.read_with(cx, |r, _| assert_eq!(r.layouts[0].as_ref().unwrap().text(), md, "source dupliquée ou altérée"));
}

/// Le haut de la feuille `leaf` par rapport au haut de la vue.
/// Dessinée, ses bornes à l'écran, indépendantes du code qui règle les
/// sauts ; hors de la zone dessinée, sa position estimée.
fn top_in_view(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> Pixels {
    reader.read_with(cx, |r, _| match &r.layouts[leaf] {
        Some(layout) => layout.bounds().top() - r.scroll.bounds().top(),
        None => px(r.leaf_y(leaf, None) + f32::from(r.scroll.offset().y)),
    })
}

// C60 — la table des matières : masquée à l'ouverture, Ctrl+T l'affiche et la
// masque, titres indentés selon leur niveau, un clic amène le titre en haut.
#[gpui::test]
fn c60_toc_toggles_indents_and_jumps(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let md = format!("# Un\n\n{filler}\n\n## Deux\n\n{filler}\n\n### Trois\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    assert!(cx.debug_bounds("toc-0").is_none(), "table visible à l'ouverture");
    // À la largeur d'ouverture de la fenêtre, la colonne touche presque le bord.
    cx.simulate_resize(gpui::size(px(900.), px(700.)));
    cx.simulate_keystrokes("ctrl-t");
    let entries: Vec<_> =
        ["toc-0", "toc-1", "toc-2"].into_iter().map(|id| cx.debug_bounds(id).expect("entrée affichée")).collect();
    assert!(
        entries[0].left() < entries[1].left() && entries[1].left() < entries[2].left(),
        "indentation : {entries:?}"
    );
    // À côté de la page : le texte commence après le panneau.
    let text_left = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().left());
    assert!(
        text_left >= entries[0].right(),
        "panneau par-dessus le texte : texte à {text_left:?}, entrée jusqu'à {:?}",
        entries[0].right()
    );
    let leaf = reader.read_with(cx, |r, _| r.doc.toc()[2].leaf);
    assert!(top_in_view(&reader, cx, leaf) > px(400.), "témoin : titre hors de vue");
    cx.simulate_click(entries[2].center(), Modifiers::none());
    assert!(top_in_view(&reader, cx, leaf).abs() <= px(1.), "titre à {:?} du haut", top_in_view(&reader, cx, leaf));
    assert_eq!(reader.read_with(cx, |r, _| r.selection.is_empty()), true, "le clic a sélectionné la page");
    // Masquée, la table ne prend plus les clics (gpui ne vide jamais ses
    // `debug_bounds` : un clic à l'endroit de la première entrée le prouve).
    // Masquer rend sa place à la colonne, qui se recompose : on compare la
    // position avant et après le clic.
    cx.simulate_keystrokes("ctrl-t");
    let hidden = top_in_view(&reader, cx, leaf);
    cx.simulate_click(entries[0].center(), Modifiers::none());
    assert!(
        (top_in_view(&reader, cx, leaf) - hidden).abs() <= px(1.),
        "table toujours affichée : le clic a ramené au premier titre"
    );
}

/// Les morceaux de la feuille `leaf` surlignés par la recherche : (texte, courante).
fn found_runs(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> Vec<(String, bool)> {
    let shown = reader.read_with(cx, |r, _| r.layouts[leaf].as_ref().unwrap().text().to_string());
    let (found, current): (gpui::Hsla, gpui::Hsla) = (rgb(LIGHT.found).into(), rgb(LIGHT.current).into());
    let mut at = 0;
    let mut out = Vec::new();
    for run in drawn(reader, cx, leaf) {
        let piece = shown[at..at + run.len].to_string();
        at += run.len;
        match run.background_color {
            Some(c) if c == found => out.push((piece, false)),
            Some(c) if c == current => out.push((piece, true)),
            _ => {}
        }
    }
    out
}

fn search_label(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> Option<String> {
    reader.read_with(cx, |r, _| r.search.as_ref().map(|s| s.label()))
}

/// L'occurrence courante est dans la vue.
fn current_in_view(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> bool {
    reader.read_with(cx, |r, _| {
        let s = r.search.as_ref().unwrap();
        let f = &s.found[s.current];
        let l = r.layouts[f.leaf].as_ref().unwrap();
        let p = l.position_for_index(f.range.start).unwrap();
        let view = r.scroll.bounds();
        p.y >= view.top() && p.y + l.line_height() <= view.bottom()
    })
}

// C61 — la recherche : saisie, surlignage, courante, bouclage, mise en vue,
// compte, Retour arrière, Échap ; fermée, les touches ne tapent rien.
#[gpui::test]
fn c61_search_highlights_cycles_and_closes(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    // La 3e juste sous la 2e : dessinées ensemble.
    let md = format!("Un chat.\n\n{filler}\n\nDeux CHATS.\n\nTrois chât.\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_input("chat");
    assert_eq!(search_label(&reader, cx), None, "saisie acceptée recherche fermée");
    cx.simulate_keystrokes("ctrl-f");
    assert_eq!(search_label(&reader, cx).as_deref(), Some(""));
    assert!(cx.debug_bounds("search-count").is_some(), "barre absente");
    cx.simulate_input("chax");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("0/0"));
    // Sans occurrence, Entrée ne fait rien ; Ctrl, Alt et Tab ne tapent rien.
    cx.simulate_keystrokes("enter shift-enter ctrl-z alt-x tab");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("0/0"));
    assert_eq!(
        reader.read_with(cx, |r, _| r.search.as_ref().unwrap().query.clone()),
        "chax",
        "touche entrée dans la requête"
    );
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("t");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("1/3"));
    // Chaque occurrence se voit une fois dessinée : seules les feuilles en
    // vue ont une mise en page.
    assert_eq!(found_runs(&reader, cx, 0), [("chat".to_string(), true)]);
    cx.simulate_keystrokes("enter");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("2/3"));
    assert!(current_in_view(&reader, cx), "occurrence 2 hors de vue");
    assert_eq!(found_runs(&reader, cx, 2), [("CHAT".to_string(), true)]);
    cx.simulate_keystrokes("enter");
    assert_eq!(found_runs(&reader, cx, 3), [("chât".to_string(), true)]);
    cx.simulate_keystrokes("enter");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("1/3"), "pas de bouclage vers l'avant");
    assert!(current_in_view(&reader, cx), "occurrence 1 hors de vue");
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("3/3"), "pas de bouclage vers l'arrière");
    assert!(current_in_view(&reader, cx), "occurrence 3 hors de vue");
    // Les autres, dessinées en même temps qu'une courante : pas courantes.
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(found_runs(&reader, cx, 2), [("CHAT".to_string(), true)]);
    assert_eq!(found_runs(&reader, cx, 3), [("chât".to_string(), false)], "toutes courantes");
    cx.simulate_keystrokes("escape");
    assert_eq!(search_label(&reader, cx), None, "recherche toujours ouverte");
    assert!(
        found_runs(&reader, cx, 2).is_empty() && found_runs(&reader, cx, 3).is_empty(),
        "surlignage laissé après Échap"
    );
}

// C61 — une courante déjà visible ne fait pas défiler ; une occurrence
// sélectionnée prend la couleur de la sélection.
#[gpui::test]
fn c61_visible_match_keeps_the_view_and_selection_wins(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let (reader, cx) = open_doc(cx, &format!("{filler}\n\nUn chat.\n\nDeux chats.\n\n{filler}"));
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("chat");
    assert!(current_in_view(&reader, cx), "première occurrence hors de vue");
    let before = reader.read_with(cx, |r, _| r.scroll.offset().y);
    assert!(before < px(0.), "témoin : la vue a défilé jusqu'à la première");
    cx.simulate_keystrokes("enter");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("2/2"));
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), before, "défilement pour une occurrence visible");
    cx.simulate_keystrokes("ctrl-a");
    assert!(
        found_runs(&reader, cx, 1).is_empty() && found_runs(&reader, cx, 2).is_empty(),
        "surlignage par-dessus la sélection"
    );
}

// C61 — un rechargement recalcule les occurrences, la courante bornée.
#[gpui::test]
fn c61_reload_recomputes_matches(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Un chat.\n\nDeux chats.\n\nTrois.");
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("chat");
    cx.simulate_keystrokes("enter");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("2/2"));
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse("Le chat.")), cx));
    cx.run_until_parked();
    assert_eq!(search_label(&reader, cx).as_deref(), Some("1/1"));
    assert_eq!(found_runs(&reader, cx, 0), [("chat".to_string(), true)]);
}

// C61 — après une formule inline prête, l'occurrence courante est amenée en vue.
#[gpui::test]
fn c61_reveal_after_a_formula(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let tex = r"\frac{a}{b} + \frac{c}{d} + \frac{e}{f} + \frac{g}{h}";
    let (reader, cx) = open_doc(cx, &format!("Un chat.\n\n${tex}$ {filler} chat"));
    inline_ready(&reader, cx, tex);
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("chat");
    cx.simulate_keystrokes("enter");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("2/2"));
    let (top, bottom, view) = reader.read_with(cx, |r, _| {
        let s = r.search.as_ref().unwrap();
        let f = &s.found[s.current];
        let l = r.layouts[f.leaf].as_ref().unwrap();
        let p = l.position_for_index(super::to_display(&r.splices[f.leaf], f.range.start)).unwrap();
        (p.y, p.y + l.line_height(), r.scroll.bounds())
    });
    assert!(top >= view.top() && bottom <= view.bottom(), "occurrence à {top:?}, vue {view:?}");
}

// C61 — `to_display`, inverse de `to_model` : un octet d'une formule tombe au
// début de son espace réservé.
#[test]
fn c61_to_display_follows_splices() {
    use super::{Splice, to_display, to_model};
    let splices = [Splice { model: 4..30, display: 4..5 }, Splice { model: 40..45, display: 15..17 }];
    assert_eq!(to_display(&splices, 2), 2, "avant");
    assert_eq!(to_display(&splices, 10), 4, "dans la première");
    assert_eq!(to_display(&splices, 31), 6, "après la première");
    assert_eq!(to_display(&splices, 50), 22, "après la seconde");
    for at in [2, 31, 50] {
        assert_eq!(to_model(&splices, to_display(&splices, at)), at, "aller-retour de {at}");
    }
}

// C62 — Ctrl+Q et Ctrl+W ferment la fenêtre.
#[gpui::test]
fn c62_ctrl_q_and_ctrl_w_close_the_window(cx: &mut TestAppContext) {
    for keys in ["ctrl-q", "ctrl-w"] {
        let (_reader, vcx) = open_doc(cx, "Texte.");
        assert_eq!(vcx.windows().len(), 1, "témoin : une fenêtre ouverte");
        vcx.simulate_keystrokes(keys);
        assert!(vcx.windows().is_empty(), "{keys} : fenêtre toujours ouverte");
    }
}

/// Un document dans une fenêtre qui dessine ses décorations, collée à l'écran
/// sur les côtés de `tiling`.
fn open_client(cx: &mut TestAppContext, tiling: gpui::Tiling) -> (Entity<Reader>, &mut VisualTestContext) {
    let (reader, cx) = open_doc(cx, &"Un paragraphe de texte. ".repeat(40));
    reader.update(cx, |r, cx| {
        r.decorations = Some(gpui::Decorations::Client { tiling });
        cx.notify();
    });
    cx.run_until_parked();
    (reader, cx)
}

fn frames(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> Vec<super::Frame> {
    reader.update(cx, |r, _| std::mem::take(&mut r.frames))
}

// C63 — bande du haut, double-clic, bords et coins ; ailleurs, l'appui
// sélectionne comme avant.
#[gpui::test]
fn c63_client_decorations_move_zoom_and_resize(cx: &mut TestAppContext) {
    use super::Frame;
    use gpui::ResizeEdge;
    let (reader, cx) = open_client(cx, gpui::Tiling::default());
    let strip = cx.debug_bounds("frame-move").expect("bande du haut");
    cx.simulate_mouse_down(strip.center(), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(strip.center(), MouseButton::Left, Modifiers::none());
    assert_eq!(frames(&reader, cx), [Frame::Move]);
    multi_click(cx, strip.center(), 2, None);
    assert!(frames(&reader, cx).contains(&Frame::Zoom), "double-clic sans agrandir");
    assert!(reader.read_with(cx, |r, _| r.selection.is_empty()), "l'appui sur la bande a sélectionné la page");
    let window = cx.update(|window, _| window.viewport_size());
    for (name, edge) in [
        ("frame-top", ResizeEdge::Top),
        ("frame-bottom", ResizeEdge::Bottom),
        ("frame-left", ResizeEdge::Left),
        ("frame-right", ResizeEdge::Right),
        ("frame-top-left", ResizeEdge::TopLeft),
        ("frame-top-right", ResizeEdge::TopRight),
        ("frame-bottom-left", ResizeEdge::BottomLeft),
        ("frame-bottom-right", ResizeEdge::BottomRight),
    ] {
        let b = cx.debug_bounds(name).expect("poignée");
        // Chaque poignée est sur son bord.
        let (left, right) = (name.contains("left"), name.contains("right"));
        let (top, bottom) = (name.ends_with("top") || name.contains("top-"), name.contains("bottom"));
        assert!(!left || b.left() == px(0.), "{name} : pas au bord gauche {b:?}");
        assert!(!right || b.right() == window.width, "{name} : pas au bord droit {b:?}");
        assert!(!top || b.top() == px(0.), "{name} : pas en haut {b:?}");
        assert!(!bottom || b.bottom() == window.height, "{name} : pas en bas {b:?}");
        cx.simulate_mouse_down(b.center(), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(b.center(), MouseButton::Left, Modifiers::none());
        assert_eq!(frames(&reader, cx), [Frame::Resize(edge)], "{name}");
    }
    // Ailleurs, l'appui sélectionne.
    let p = at(&reader, cx, 0, 5);
    multi_click(cx, p, 2, None);
    assert!(frames(&reader, cx).is_empty(), "le texte a déplacé la fenêtre");
    assert!(!reader.read_with(cx, |r, _| r.selection.is_empty()), "double-clic sur le texte sans sélection");
}

// C63 — un côté collé à l'écran ne se redimensionne pas ; collée en haut, la
// bande remonte au bord.
#[gpui::test]
fn c63_tiled_side_has_no_handle(cx: &mut TestAppContext) {
    let all = [
        "frame-top",
        "frame-bottom",
        "frame-left",
        "frame-right",
        "frame-top-left",
        "frame-top-right",
        "frame-bottom-left",
        "frame-bottom-right",
    ];
    for side in ["top", "bottom", "left", "right"] {
        let tiling =
            gpui::Tiling { top: side == "top", bottom: side == "bottom", left: side == "left", right: side == "right" };
        let (_reader, vcx) = open_client(cx, tiling);
        for name in all {
            let touches = name.trim_start_matches("frame-").split('-').any(|s| s == side);
            assert_eq!(vcx.debug_bounds(name).is_some(), !touches, "collé {side} : {name}");
        }
        let strip = vcx.debug_bounds("frame-move").expect("bande");
        assert_eq!(strip.top(), if side == "top" { px(0.) } else { px(super::frame::EDGE) }, "collé {side} : bande");
    }
}

// C63 — décorations du serveur : ni bande, ni bords.
#[gpui::test]
fn c63_server_decorations_have_no_handles(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Texte.");
    reader.update(cx, |r, cx| {
        r.decorations = Some(gpui::Decorations::Server);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("frame-move").is_none() && cx.debug_bounds("frame-top").is_none());
}

// C64 — 900 px de large au plus, 90 % de la hauteur de l'écran ; l'écran est
// le principal, sinon le plus petit.
#[test]
fn c64_opening_size_fits_the_screen() {
    use super::{opening_size, screen_size};
    let (big, small) = (gpui::size(px(2560.), px(1440.)), gpui::size(px(1366.), px(768.)));
    assert_eq!(screen_size(Some(big), &[small]), big, "écran principal ignoré");
    assert_eq!(screen_size(None, &[big, small]), small, "sans principal : le plus petit");
    assert_eq!(screen_size(None, &[small, big]), small, "sans principal : le plus petit");
    assert!((screen_size(None, &[]).height * 0.9 - px(1000.)).abs() < px(0.5), "repli");
    assert_eq!(opening_size(gpui::size(px(1920.), px(1080.))), gpui::size(px(900.), px(972.)));
    assert_eq!(opening_size(gpui::size(px(800.), px(600.))), gpui::size(px(800.), px(540.)));
}

// C65 — PNG, JPEG et SVG locaux : à leur taille, réduits à la colonne si plus
// larges, proportions gardées.
#[gpui::test]
fn c65_local_images_show_at_their_size(cx: &mut TestAppContext) {
    let dir = scratch("images");
    std::fs::write(dir.join("petit.png"), png(40, 30)).unwrap();
    std::fs::write(dir.join("large.png"), png(3000, 300)).unwrap();
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(60, 40, image::Rgb([30, 120, 200]))
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap();
    std::fs::write(dir.join("photo.jpg"), jpeg.into_inner()).unwrap();
    std::fs::write(dir.join("dessin.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="50" height="20"><rect width="50" height="20" fill="teal"/></svg>"#).unwrap();
    let md = "![a](petit.png)\n\n![b](large.png)\n\n![c](photo.jpg)\n\n![d](dessin.svg)\n\nFin.";
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let d = dir.clone();
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let column = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().size.width);
    for (src, (w, h)) in
        [("petit.png", (40., 30.)), ("large.png", (3000., 300.)), ("photo.jpg", (60., 40.)), ("dessin.svg", (50., 20.))]
    {
        let b = cx
            .debug_bounds(Box::leak(format!("image:{src}").into_boxed_str()))
            .unwrap_or_else(|| panic!("{src} non dessinée"));
        let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
        assert!(bw > 0. && bh > 0., "{src} : vide {b:?}");
        assert!(bw <= f32::from(column) + 0.5, "{src} : {bw} plus large que la colonne {column:?}");
        assert!((bw / bh - w / h).abs() < 0.05, "{src} : proportions {bw}×{bh} pour {w}×{h}");
        if w < 600. {
            assert!((bw - w).abs() <= 1., "{src} : {bw} px pour {w}");
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

// C66 — un lien interne amène son titre en haut ; une ancre inconnue ne fait rien.
#[gpui::test]
fn c66_internal_link_jumps_to_its_heading(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let md = format!("Voir [la suite](#la-suite-été) ou [rien](#absent).\n\n{filler}\n\n## La suite été\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    let leaf = reader.read_with(cx, |r, _| r.doc.toc()[0].leaf);
    assert!(top_in_view(&reader, cx, leaf) > px(400.), "témoin : titre hors de vue");
    let p = on_text(&reader, cx, 0, "rien");
    cx.simulate_click(p, Modifiers::none());
    assert!(top_in_view(&reader, cx, leaf) > px(400.), "une ancre inconnue a défilé");
    let p = on_text(&reader, cx, 0, "la suite");
    cx.simulate_click(p, Modifiers::none());
    assert!(top_in_view(&reader, cx, leaf).abs() <= px(1.), "titre à {:?} du haut", top_in_view(&reader, cx, leaf));
    assert_eq!(cx.opened_url(), None, "lien interne transmis au système");
}

// C67 — une main au survol d'un lien, la flèche ailleurs ; pendant un glisser, rien ne change.
#[gpui::test]
fn c67_hand_cursor_over_links(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, LINKS);
    let cursor = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.cursor.get());
    assert_eq!(cursor(cx), gpui::CursorStyle::Arrow);
    let link = on_text(&reader, cx, 0, "le site");
    cx.simulate_mouse_move(link, None, Modifiers::none());
    assert_eq!(cursor(cx), gpui::CursorStyle::PointingHand, "survol non détecté");
    let plain = on_text(&reader, cx, 0, "Voir");
    cx.simulate_mouse_move(plain, None, Modifiers::none());
    assert_eq!(cursor(cx), gpui::CursorStyle::Arrow, "curseur jamais rétabli");
    cx.simulate_mouse_down(plain, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(link, Some(MouseButton::Left), Modifiers::none());
    assert_eq!(cursor(cx), gpui::CursorStyle::Arrow, "curseur changé pendant le glisser");
    cx.simulate_mouse_up(link, MouseButton::Left, Modifiers::none());
}

// C63 — GNOME : la fenêtre dessine ses décorations ; ailleurs, le serveur.
#[test]
fn c63_decorations_requested_per_desktop() {
    use super::window_decorations;
    use gpui::WindowDecorations::{Client, Server};
    assert_eq!(window_decorations(Some("GNOME")), Client);
    assert_eq!(window_decorations(Some("ubuntu:GNOME")), Client);
    assert_eq!(window_decorations(Some("KDE")), Server);
    assert_eq!(window_decorations(None), Server);
}

// C65 — une image illisible ou distante montre son texte alternatif.
#[gpui::test]
fn c65_unreadable_or_remote_image_shows_its_alt(cx: &mut TestAppContext) {
    let dir = scratch("alt");
    std::fs::write(dir.join("casse.png"), b"pas une image").unwrap();
    let md = "![rat](casse.png)\n\n![chat](https://x.org/a.png)\n\nFin.";
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let d = dir.clone();
    let (_reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("alt:[rat]").is_some(), "image illisible sans texte alternatif");
    assert!(cx.debug_bounds("alt:[chat]").is_some(), "image distante sans texte alternatif");
    std::fs::remove_dir_all(&dir).ok();
}

// C67 — après un saut sans mouvement de la souris, le curseur suit ce qui est
// sous elle ; une ancre inconnue ne donne pas la main.
#[gpui::test]
fn c67_cursor_follows_a_jump_and_ignores_dead_links(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let md = format!("Voir [la suite](#la-suite) ou [rien](#absent).\n\n{filler}\n\n## La suite\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    let cursor = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.cursor.get());
    let dead = on_text(&reader, cx, 0, "rien");
    cx.simulate_mouse_move(dead, None, Modifiers::none());
    // Une image redessinée sous la souris immobile décide du curseur.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(cursor(cx), gpui::CursorStyle::Arrow, "main sur une ancre inconnue");
    let link = on_text(&reader, cx, 0, "la suite");
    cx.simulate_mouse_move(link, None, Modifiers::none());
    assert_eq!(cursor(cx), gpui::CursorStyle::PointingHand, "témoin : main sur le lien");
    cx.simulate_click(link, Modifiers::none());
    let leaf = reader.read_with(cx, |r, _| r.doc.toc()[0].leaf);
    assert!(top_in_view(&reader, cx, leaf).abs() <= px(1.), "témoin : saut fait");
    assert_eq!(cursor(cx), gpui::CursorStyle::Arrow, "curseur figé après le saut");
}

// C68 — Home : le haut du document ; End : le bas.
#[gpui::test]
fn c68_home_and_end_reach_the_ends(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let (reader, cx) = open_doc(cx, &format!("# Début\n\n{filler}\n\n{filler}\n\nFin."));
    let state =
        |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| (r.scroll.offset().y, r.scroll.max_offset().height));
    let (_, max) = state(cx);
    assert!(max > px(500.), "témoin : document plus long que la vue");
    cx.simulate_keystrokes("end");
    // Le bas mesuré une fois atteint : l'estimation d'avant a pu changer (C100).
    let (top, max) = state(cx);
    assert_eq!(top, -max, "End n'amène pas le bas");
    cx.simulate_keystrokes("home");
    assert_eq!(state(cx).0, px(0.), "Home n'amène pas le haut");
}

// C70 — coins arrondis d'une fenêtre flottante, carrés là où elle est collée
// ou sous décorations du serveur.
#[test]
fn c70_rounded_corners_when_floating() {
    use super::corners;
    use gpui::{Decorations, Tiling};
    let r = px(super::frame::RADIUS);
    let c = corners(Decorations::Client { tiling: Tiling::default() });
    assert_eq!((c.top_left, c.top_right, c.bottom_left, c.bottom_right), (r, r, r, r), "flottante");
    let c = corners(Decorations::Client { tiling: Tiling { left: true, ..Default::default() } });
    assert_eq!((c.top_left, c.top_right, c.bottom_left, c.bottom_right), (px(0.), r, px(0.), r), "collée à gauche");
    let c = corners(Decorations::Client { tiling: Tiling::tiled() });
    assert_eq!((c.top_left, c.top_right, c.bottom_left, c.bottom_right), (px(0.), px(0.), px(0.), px(0.)), "agrandie");
    let c = corners(Decorations::Server);
    assert_eq!(c.top_left, px(0.), "serveur");
}

// C88 — un liseré sur les côtés libres d'une fenêtre flottante, aucun sinon.
#[test]
fn c88_border_on_free_sides_when_floating() {
    use super::frame::borders;
    use gpui::{Decorations, Edges, Tiling};
    let all = Edges { top: true, right: true, bottom: true, left: true };
    assert_eq!(borders(Decorations::Client { tiling: Tiling::default() }), all, "flottante");
    assert_eq!(
        borders(Decorations::Client { tiling: Tiling { left: true, ..Default::default() } }),
        Edges { left: false, ..all },
        "collée à gauche"
    );
    assert_eq!(borders(Decorations::Client { tiling: Tiling::tiled() }), Edges::default(), "agrandie");
    assert_eq!(borders(Decorations::Server), Edges::default(), "serveur");
}

/// Laisse passer le délai d'une rafale de zoom (C85).
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(super::ZOOM_SETTLE);
    cx.run_until_parked();
}

fn wheel(cx: &mut VisualTestContext, p: Point<Pixels>, delta: gpui::ScrollDelta, modifiers: Modifiers) {
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent { position: p, delta, modifiers, touch_phase: gpui::TouchPhase::Moved });
    cx.run_until_parked();
}

// C71 — Ctrl+= / Ctrl+- / Ctrl+0 et Ctrl+molette : pas de 10 %, bornes de
// 50 % à 300 %, corps et code ensemble, titre du haut tenu, sans défiler.
#[gpui::test]
fn c71_zoom_by_keys_and_wheel(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    // Le zoom d'une rafale s'applique après son délai (C85).
    let sizes = |cx: &mut VisualTestContext| {
        settle(cx);
        reader.read_with(cx, |r, _| (r.look.body_size, r.look.code_size))
    };
    let (body, code) = sizes(cx);
    cx.simulate_keystrokes("ctrl-=");
    assert_eq!(sizes(cx), (body * 1.1, code * 1.1), "Ctrl+= : un pas, corps et code");
    cx.simulate_keystrokes("ctrl--");
    cx.simulate_keystrokes("ctrl--");
    assert_eq!(sizes(cx).0, body * 0.9, "Ctrl+- : un pas");
    cx.simulate_keystrokes("ctrl-0");
    assert_eq!(sizes(cx), (body, code), "Ctrl+0 : taille configurée");
    for _ in 0..40 {
        cx.simulate_keystrokes("ctrl-=");
    }
    assert_eq!(sizes(cx).0, body * 3., "borne haute");
    for _ in 0..40 {
        cx.simulate_keystrokes("ctrl--");
    }
    assert_eq!(sizes(cx).0, body * 0.5, "borne basse");
    cx.simulate_keystrokes("ctrl-0");
    // Le titre du haut de la vue y reste.
    let s5 = heading_offset(&reader, cx, "section-5");
    reader.update(cx, |r, cx| {
        r.scroll.set_offset(point(px(0.), -(s5 + px(40.))));
        cx.notify();
    });
    cx.run_until_parked();
    let before = heading_offset(&reader, cx, "section-5");
    // Ctrl+molette vers le haut : plus grand, sans défiler.
    let p = reader.read_with(cx, |r, _| r.scroll.bounds().center());
    wheel(cx, p, gpui::ScrollDelta::Lines(point(0., 1.)), Modifiers::control());
    assert_eq!(sizes(cx).0, body * 1.1, "Ctrl+molette : un pas");
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "titre déplacé par le zoom : {before:?} → {after:?}");
    // Pavé tactile : un pas tous les 40 px ; vers le bas, plus petit.
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(0.), px(-30.))), Modifiers::control());
    assert_eq!(sizes(cx).0, body * 1.1, "un pas avant 40 px");
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(0.), px(-30.))), Modifiers::control());
    assert_eq!(sizes(cx).0, body, "un pas à 40 px");
    // Sans Ctrl, la molette défile et ne zoome pas.
    let offset = reader.read_with(cx, |r, _| r.scroll.offset().y);
    wheel(cx, p, gpui::ScrollDelta::Lines(point(0., -3.)), Modifiers::none());
    assert_eq!(sizes(cx).0, body, "molette sans Ctrl qui zoome");
    let now = reader.read_with(cx, |r, _| r.scroll.offset().y);
    assert!((now - offset).abs() > px(10.), "témoin : la molette défile ({offset:?} → {now:?})");
}

// C71 — une configuration relue garde le zoom en cours.
#[gpui::test]
fn c71_zoom_survives_config_reload(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Texte.");
    let body = reader.read_with(cx, |r, _| r.look.body_size);
    cx.simulate_keystrokes("ctrl-=");
    settle(cx);
    reader.update(cx, |r, cx| r.reload(Ok((Config::default(), Vec::new())), cx));
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| r.look.body_size), body * 1.1, "zoom perdu à la relecture");
}

// C72 — une molette verticale sur un bloc qui défile horizontalement fait
// défiler la page, pas le bloc ; un geste horizontal défile le bloc.
#[gpui::test]
fn c72_vertical_wheel_over_wide_blocks_scrolls_the_page(cx: &mut TestAppContext) {
    let long = "mot_".repeat(120);
    let filler = "mot ".repeat(1500);
    let cells = "| une cellule assez longue ".repeat(10) + "|";
    let md = format!("```\n{long}\n```\n\n{}|\n{}|\n{cells}\n\n{filler}", "| a ".repeat(10), "|---".repeat(10));
    let (reader, cx) = open_doc(cx, &md);
    // Feuilles : 0 le code, 1–10 l'en-tête, 11 la première cellule.
    for leaf in [0, 11] {
        let left =
            |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.layouts[leaf].as_ref().unwrap().bounds().left());
        reader.update(cx, |r, cx| {
            r.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        cx.run_until_parked();
        let (before, page) = (left(cx), reader.read_with(cx, |r, _| r.scroll.offset().y));
        let p = at(&reader, cx, leaf, 2);
        // Un petit cran : le bloc reste en vue, donc dessiné.
        wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(0.), px(-40.))), Modifiers::none());
        assert_eq!(left(cx), before, "feuille {leaf} : le bloc a défilé horizontalement");
        assert!(reader.read_with(cx, |r, _| r.scroll.offset().y) < page, "feuille {leaf} : la page n'a pas défilé");
        reader.update(cx, |r, cx| {
            r.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        cx.run_until_parked();
        let p = at(&reader, cx, leaf, 2);
        wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(-200.), px(0.))), Modifiers::none());
        assert!(left(cx) < before - px(100.), "feuille {leaf} : le geste horizontal ne défile pas le bloc");
    }
}

// C73 — l'en-tête <picture> d'un README : l'image claire, à la hauteur
// demandée, puis la sombre au passage au thème sombre ; centrée si demandé.
#[gpui::test]
fn c73_html_picture_follows_the_theme(cx: &mut TestAppContext) {
    let dir = scratch("picture");
    let svg = |fill: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="470" height="190"><rect width="470" height="190" fill="{fill}"/></svg>"#
        )
    };
    std::fs::write(dir.join("logo.svg"), svg("#4b2e6f")).unwrap();
    std::fs::write(dir.join("logo-light.svg"), svg("#b497d6")).unwrap();
    std::fs::write(dir.join("c.png"), png(40, 20)).unwrap();
    let md = "<picture>\n  <source media=\"(prefers-color-scheme: dark)\" srcset=\"logo-light.svg\">\n  <img src=\"logo.svg\" alt=\"maud\" height=\"64\">\n</picture>\n\n<p align=\"center\"><img src=\"c.png\"></p>\n\nFin.";
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let d = dir.clone();
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let light = cx.debug_bounds("image:logo.svg").expect("image claire dessinée");
    assert!((light.size.height - px(64.)).abs() <= px(0.5), "hauteur {light:?}");
    assert!((f32::from(light.size.width) / 64. - 470. / 190.).abs() < 0.05, "proportions {light:?}");
    assert!(cx.debug_bounds("image:logo-light.svg").is_none(), "image sombre en thème clair");
    let centered = cx.debug_bounds("image:c.png").expect("image centrée dessinée");
    let column = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds());
    assert!(
        (centered.center().x - column.center().x).abs() <= px(1.),
        "image non centrée : {centered:?} dans {column:?}"
    );
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("image:logo-light.svg").is_some(), "image sombre absente en thème sombre");
    std::fs::remove_dir_all(&dir).ok();
}

// C73 — l'image sombre est surveillée comme la claire : relue au rechargement.
#[test]
fn c73_dark_source_is_watched() {
    let dir = scratch("picture-watch");
    std::fs::write(dir.join("a.png"), png(4, 3)).unwrap();
    std::fs::write(dir.join("a-dark.png"), png(4, 3)).unwrap();
    let doc = maud_doc::parse(
        "<picture>\n<source media=\"(prefers-color-scheme: dark)\" srcset=\"a-dark.png\">\n<img src=\"a.png\">\n</picture>",
    );
    let paths = super::image_paths(&doc, &dir);
    assert_eq!(paths, [dir.join("a.png"), dir.join("a-dark.png")]);
    std::fs::remove_dir_all(&dir).ok();
}

// C74 — les images suivent le zoom : taille d'origine ou demandée, bornée à
// la colonne ; une image remplacée est remesurée.
#[gpui::test]
fn c74_images_follow_the_zoom(cx: &mut TestAppContext) {
    let dir = scratch("image-zoom");
    std::fs::write(dir.join("a.png"), png(100, 50)).unwrap();
    std::fs::write(dir.join("logo.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="470" height="190"><rect width="470" height="190" fill="#4b2e6f"/></svg>"##).unwrap();
    std::fs::write(dir.join("big.png"), png(1500, 30)).unwrap();
    let md = "![a](a.png)\n\n<p>\n<img src=\"logo.svg\" height=\"64\">\n</p>\n\n![big](big.png)\n\nFin.";
    cx.update(bind_keys);
    let d = dir.clone();
    let (reader, cx) =
        cx.add_window_view(|window, cx| Reader::new(maud_doc::parse(md), d, Config::default(), fonts(), window, cx));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    fn bounds(cx: &mut VisualTestContext, s: &'static str) -> gpui::Bounds<Pixels> {
        cx.debug_bounds(s).unwrap_or_else(|| panic!("{s} non dessinée"))
    }
    draw(cx);
    let close = |a: Pixels, b: f32, what: &str| assert!((f32::from(a) - b).abs() <= 1., "{what} : {a:?}, attendu {b}");
    close(bounds(cx, "image:a.png").size.width, 100., "a.png au zoom 100 %");
    close(bounds(cx, "image:logo.svg").size.height, 64., "logo au zoom 100 %");
    reader.update(cx, |r, cx| r.zoom_by(10, cx));
    settle(cx);
    draw(cx);
    // Après le zoom : la colonne, comptée en caractères, s'élargit aussi.
    let column = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds().size.width);
    close(bounds(cx, "image:a.png").size.width, 200., "a.png au zoom 200 %");
    close(bounds(cx, "image:logo.svg").size.height, 128., "logo au zoom 200 %");
    let big = bounds(cx, "image:big.png").size.width;
    assert!(big <= column + px(1.), "big.png déborde de la colonne : {big:?} > {column:?}");
    // Remplacée par une image deux fois plus large : remesurée.
    std::fs::write(dir.join("a.png"), png(200, 50)).unwrap();
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(md)), cx));
    draw(cx);
    let a = bounds(cx, "image:a.png").size.width;
    assert!(a > px(300.), "a.png remplacée non remesurée : {a:?}");
    std::fs::remove_dir_all(&dir).ok();
}

// C75 — un Markdown déposé remplace le document : montré en haut, images de
// son dossier, fenêtre à son nom, et seul surveillé ; un dépôt invalide ne
// change rien et se dit.
#[gpui::test]
fn c75_dropped_markdown_replaces_the_document(cx: &mut TestAppContext) {
    let dir = scratch("drop");
    std::fs::create_dir_all(dir.join("autre")).unwrap();
    let old = dir.join("ancien.md");
    std::fs::write(&old, sections(30, "Ancien")).unwrap();
    let new = dir.join("autre").join("Nouveau.MD");
    std::fs::write(dir.join("autre").join("i.png"), png(4, 3)).unwrap();
    // Assez long pour défiler : la vue doit y être ramenée en haut.
    std::fs::write(&new, format!("# Nouveau\n\n![i](i.png)\n\n{}", sections(30, "Suite"))).unwrap();
    std::fs::write(dir.join("notes.txt"), "# Texte\n").unwrap();
    std::fs::write(dir.join("binaire.md"), [0xff, 0xfe, 0x00, 0x41]).unwrap();
    let (reader, cx) = open_doc(cx, &sections(30, "Ancien"));
    reader.update(cx, |r, cx| {
        r.dir = dir.clone();
        r.watch_doc(old.clone(), cx);
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    reader.update(cx, |r, cx| {
        r.scroll.set_offset(point(px(0.), px(-800.)));
        cx.notify();
    });
    cx.run_until_parked();
    let drop = |cx: &mut VisualTestContext, paths: Vec<std::path::PathBuf>| {
        reader.update_in(cx, |r, window, cx| r.drop_files(paths, window, cx));
        cx.run_until_parked();
    };
    // Invalides : autre extension, pas UTF-8, absent. Rien ne change, et se dit.
    for paths in [vec![dir.join("notes.txt")], vec![dir.join("binaire.md")], vec![dir.join("absent.md")]] {
        let said = reader.read_with(cx, |r, _| r.said.len());
        drop(cx, paths.clone());
        assert!(first_leaf(&reader, cx).starts_with("Ancien"), "{paths:?} a remplacé le document");
        assert!(reader.read_with(cx, |r, _| r.said.len()) > said, "{paths:?} refusé sans le dire");
    }
    // Le premier Markdown parmi plusieurs, extension en capitales.
    drop(cx, vec![dir.join("notes.txt"), new.clone()]);
    assert_eq!(first_leaf(&reader, cx), "Nouveau");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), px(0.), "vue non ramenée en haut");
    assert_eq!(reader.read_with(cx, |r, _| r.title.clone()).as_deref(), Some("Nouveau.MD"));
    assert!(
        cx.debug_bounds("image:i.png").is_some()
            && reader.read_with(cx, |r, _| r.image_stamps.contains_key(&dir.join("autre").join("i.png"))),
        "image non résolue depuis le dossier du nouveau"
    );
    // L'ancien ne recharge plus rien ; le nouveau, si.
    write_atomically(&old, "# Ancien modifié\n");
    assert!(
        wait_until(cx, &reader, |r| r.doc.leaves[0].text.content != "Nouveau").is_none(),
        "l'ancien document est encore surveillé"
    );
    write_atomically(&new, "# Nouveau modifié\n");
    assert!(
        wait_until(cx, &reader, |r| r.doc.leaves[0].text.content == "Nouveau modifié").is_some(),
        "le nouveau document n'est pas surveillé"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// C76 — un lien vers un autre Markdown l'ouvre, sur son ancre s'il en a une,
// sinon en haut ; un lien vers un .md absent ou un autre fichier ne fait rien.
#[gpui::test]
fn c76_link_to_another_markdown_opens_it(cx: &mut TestAppContext) {
    let dir = scratch("md-link");
    std::fs::create_dir_all(dir.join("sous dossier")).unwrap();
    std::fs::write(dir.join("notes.txt"), "texte").unwrap();
    let home = format!(
        "Voir [l'autre](sous%20dossier/autre.md#section-12), [absent](absent.md), [script](notes.txt).\n\n{}",
        sections(30, "")
    );
    std::fs::write(dir.join("doc.md"), &home).unwrap();
    // Le lien de retour juste sous la Section 12, visible une fois l'ancre atteinte.
    let other = format!(
        "Ici.\n\n{}## Section 12\n\nVers [retour](../doc.md).\n\n{}",
        sections(12, ""),
        sections(10, "Fin.\n\n")
    );
    std::fs::write(dir.join("sous dossier").join("autre.md"), other).unwrap();
    let (reader, cx) = open_doc(cx, &home);
    reader.update(cx, |r, _| r.dir = dir.clone());
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    draw(cx);
    let cursor = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.cursor.get());
    for label in ["absent", "script"] {
        let p = on_text(&reader, cx, 0, label);
        cx.simulate_mouse_move(p, None, Modifiers::none());
        assert_eq!(cursor(cx), gpui::CursorStyle::Arrow, "main sur le lien {label}");
        cx.simulate_click(p, Modifiers::none());
        draw(cx);
        assert!(first_leaf(&reader, cx).starts_with("Voir"), "le lien {label} a changé le document");
    }
    assert_eq!(cx.opened_url(), None, "lien local transmis au système");
    let p = on_text(&reader, cx, 0, "l'autre");
    cx.simulate_mouse_move(p, None, Modifiers::none());
    assert_eq!(cursor(cx), gpui::CursorStyle::PointingHand, "pas de main sur le lien vers autre.md");
    cx.simulate_click(p, Modifiers::none());
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Ici"), "autre.md non ouvert : {}", first_leaf(&reader, cx));
    let at = heading_offset(&reader, cx, "section-12");
    assert!(at.abs() <= px(1.), "ancre : Section 12 à {at:?} du haut");
    // Sans ancre, en haut ; `..` se résout depuis le dossier du nouveau document.
    let back = reader.read_with(cx, |r, _| {
        r.doc.leaves.iter().position(|l| l.text.content.starts_with("Vers")).expect("lien de retour")
    });
    let p = on_text(&reader, cx, back, "retour");
    cx.simulate_click(p, Modifiers::none());
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Voir"), "retour non ouvert");
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), px(0.), "sans ancre, la vue n'est pas en haut");
    std::fs::remove_dir_all(&dir).ok();
}

// C77 — Alt+←/Alt+→ et les boutons de la souris parcourent l'historique, à
// l'endroit où on lisait ; un nouveau document efface les suivants ; un
// précédent illisible ne s'ouvre pas et l'historique reste.
#[gpui::test]
fn c77_back_and_forward_through_history(cx: &mut TestAppContext) {
    let dir = scratch("history");
    let home_path = dir.join("doc.md");
    let home = format!("{}## Cible\n\nVers [l'autre](autre.md).\n\n{}", sections(5, "Début.\n\n"), sections(20, ""));
    std::fs::write(&home_path, &home).unwrap();
    std::fs::write(dir.join("autre.md"), format!("Autre.\n\n{}", sections(20, ""))).unwrap();
    let (reader, cx) = open_doc(cx, &home);
    reader.update(cx, |r, cx| {
        r.dir = dir.clone();
        r.watch_doc(home_path.clone(), cx);
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    draw(cx);
    let target = reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == "cible").unwrap().leaf);
    reader.update(cx, |r, cx| r.go_to(target, cx));
    draw(cx);
    assert!(heading_offset(&reader, cx, "cible").abs() <= px(1.), "témoin : Cible en haut");
    let link =
        reader.read_with(cx, |r, _| r.doc.leaves.iter().position(|l| l.text.content.starts_with("Vers")).unwrap());
    let click_link = |cx: &mut VisualTestContext| {
        let p = on_text(&reader, cx, link, "l'autre");
        cx.simulate_click(p, Modifiers::none());
        draw(cx);
    };
    click_link(cx);
    assert!(first_leaf(&reader, cx).starts_with("Autre"), "témoin : autre.md ouvert");
    cx.simulate_keystrokes("alt-left");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Début"), "Alt+← n'a pas rouvert le précédent");
    let at = heading_offset(&reader, cx, "cible");
    assert!(at.abs() <= px(1.), "position de lecture perdue : Cible à {at:?}");
    cx.simulate_keystrokes("alt-right");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Autre"), "Alt+→ n'a pas rouvert le suivant");
    cx.simulate_keystrokes("alt-right");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Autre"), "sans suivant, le document a changé");
    // Le bouton « précédent » de la souris.
    let center = reader.read_with(cx, |r, _| r.scroll.bounds().center());
    cx.simulate_mouse_down(center, MouseButton::Navigate(gpui::NavigationDirection::Back), Modifiers::none());
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Début"), "le bouton précédent de la souris est ignoré");
    // Ctrl+← et Ctrl+→ comme Alt (ajoutés le 2026-12-09).
    cx.simulate_keystrokes("ctrl-right");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Autre"), "Ctrl+→ n'a pas rouvert le suivant");
    cx.simulate_keystrokes("ctrl-left");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Début"), "Ctrl+← n'a pas rouvert le précédent");
    // Un nouveau document efface les suivants.
    click_link(cx);
    assert!(reader.read_with(cx, |r, _| r.forward.is_empty()), "suivants gardés après un nouveau document");
    // Un précédent devenu illisible ne s'ouvre pas ; l'historique reste.
    std::fs::remove_file(&home_path).unwrap();
    let said = reader.read_with(cx, |r, _| r.said.len());
    cx.simulate_keystrokes("alt-left");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Autre"), "précédent illisible ouvert");
    assert!(reader.read_with(cx, |r, _| r.said.len()) > said, "échec tu");
    std::fs::write(&home_path, &home).unwrap();
    cx.simulate_keystrokes("alt-left");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Début"), "historique perdu après un échec");
    std::fs::remove_dir_all(&dir).ok();
}

// C80 — le front matter s'affiche en tête ; Ctrl+M le cache : ni dessiné, ni
// cherché, ni pris par Ctrl+A ; la configuration décide à l'ouverture, et une
// relecture ne défait la bascule que si la clé change.
#[gpui::test]
fn c80_front_matter_shows_hides_and_follows_config(cx: &mut TestAppContext) {
    let md = "---\ntype: plan\nstatut: en-cours\n---\n\n# Titre\n\nUn texte plan ici.";
    let (reader, cx) = open_doc(cx, md);
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    assert_eq!(reader.read_with(cx, |r, _| r.doc.front_matter), 4, "témoin : quatre feuilles de front matter");
    let drawn =
        |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.layouts.first().is_some_and(Option::is_some));
    let found = |cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| r.search.as_ref().unwrap().found.iter().map(|f| f.leaf).collect::<Vec<_>>())
    };
    let anchor = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("ctrl-a");
        reader.read_with(cx, |r, _| r.selection.anchor.leaf)
    };
    draw(cx);
    assert!(drawn(cx), "front matter non dessiné par défaut");
    assert_eq!(anchor(cx), 0);
    cx.simulate_keystrokes("ctrl-f p l a n");
    assert_eq!(found(cx), [1, 5], "témoin : la recherche trouve le front matter montré");
    cx.simulate_keystrokes("escape ctrl-m ctrl-f p l a n");
    draw(cx);
    assert!(!drawn(cx), "Ctrl+M n'a pas caché le front matter");
    assert_eq!(found(cx), [5], "front matter caché trouvé par la recherche");
    cx.simulate_keystrokes("escape");
    assert_eq!(anchor(cx), 4, "front matter caché pris par Ctrl+A");
    // Relue sans changement : la bascule tient.
    reader.update(cx, |r, cx| r.reload(Ok((Config::default(), Vec::new())), cx));
    draw(cx);
    assert!(!drawn(cx), "bascule défaite par une configuration inchangée");
    // La clé changée s'applique.
    cx.simulate_keystrokes("ctrl-m");
    draw(cx);
    assert!(drawn(cx), "Ctrl+M n'a pas remontré le front matter");
    let mut hidden = Config::default();
    hidden.layout.front_matter = crate::config::FrontMatter::Hidden;
    reader.update(cx, |r, cx| r.reload(Ok((hidden.clone(), Vec::new())), cx));
    draw(cx);
    assert!(!drawn(cx), "clé hidden relue sans effet");
}

// C80 — `front_matter = "hidden"` cache le front matter dès l'ouverture.
#[gpui::test]
fn c80_hidden_front_matter_at_opening(cx: &mut TestAppContext) {
    let mut hidden = Config::default();
    hidden.layout.front_matter = crate::config::FrontMatter::Hidden;
    let doc = maud_doc::parse("---\ntype: plan\n---\n\nTexte.");
    let (reader, cx) = cx
        .add_window_view(|window, cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), hidden, fonts(), window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        reader.read_with(cx, |r, _| r.layouts[0].is_none() && r.layouts[2].is_some()),
        "front matter dessiné malgré hidden"
    );
}

// C81 — la table des matières ne suit pas le zoom.
#[gpui::test]
fn c81_toc_ignores_the_zoom(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(5, ""));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("ctrl-t");
    draw(cx);
    let before = cx.debug_bounds("toc-0").expect("table dessinée").size;
    let body = reader.read_with(cx, |r, _| r.layouts[1].as_ref().unwrap().bounds().size.height);
    for keys in ["ctrl-= ctrl-= ctrl-=", "ctrl-0 ctrl-- ctrl-- ctrl--"] {
        cx.simulate_keystrokes(keys);
        settle(cx);
        draw(cx);
        assert_ne!(
            reader.read_with(cx, |r, _| r.layouts[1].as_ref().unwrap().bounds().size.height),
            body,
            "témoin : {keys} change le corps"
        );
        assert_eq!(cx.debug_bounds("toc-0").unwrap().size, before, "{keys} a changé la table");
    }
}

// C83 — Ctrl+B montre la barre de statut au bas de la fenêtre, à droite de
// la table ouverte ; elle suit la section, la position, le zoom et le fichier ;
// la dernière ligne n'est jamais dessous ; la configuration décide à
// l'ouverture et ne défait la bascule que si la clé change.
#[gpui::test]
fn c83_status_bar(cx: &mut TestAppContext) {
    let dir = scratch("status");
    let path = dir.join("doc.md");
    let md = format!("# Doc\n\n{}", sections(20, ""));
    std::fs::write(&path, &md).unwrap();
    let (reader, cx) = open_doc(cx, &md);
    reader.update(cx, |r, cx| {
        r.dir = dir.clone();
        r.watch_doc(path.clone(), cx);
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    let texts = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.status_texts());
    let window = cx.update(|window, _| window.viewport_size());
    draw(cx);
    assert!(!reader.read_with(cx, |r, _| r.status), "barre montrée par défaut");
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    let bar = cx.debug_bounds("status").expect("Ctrl+B n'a pas montré la barre");
    assert_eq!(
        (bar.bottom(), bar.left(), bar.right()),
        (window.height, px(0.), window.width),
        "barre hors du bas : {bar:?}"
    );
    let (left, right) = texts(cx);
    assert!(left.contains("doc.md") && left.contains("Doc") && left.ends_with("0 %"), "gauche : {left}");
    assert!(
        right.contains("UTF-8 · LF")
            && right.contains(" Ko")
            && right.contains("mots")
            && right.contains("modifié")
            && !right.contains("zoom"),
        "droite : {right}"
    );
    // La section et la position suivent la vue.
    let target = reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == "section-10").unwrap().leaf);
    reader.update(cx, |r, cx| r.go_to(target, cx));
    draw(cx);
    let (left, _) = texts(cx);
    assert!(left.contains("Section 10") && !left.ends_with(" 0 %"), "section non suivie : {left}");
    // Au bout, la dernière ligne au-dessus de la barre.
    cx.simulate_keystrokes("end");
    draw(cx);
    let last = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds());
    let bar = cx.debug_bounds("status").unwrap();
    assert!(last.bottom() <= bar.top(), "dernière ligne sous la barre : {last:?} / {bar:?}");
    assert!(texts(cx).0.ends_with("100 %"));
    // Le zoom se dit ; le texte de la barre n'en change pas.
    let line = cx.debug_bounds("status-left").unwrap().size.height;
    cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-=");
    settle(cx);
    draw(cx);
    assert!(texts(cx).1.contains("zoom 130 %"), "zoom non dit");
    assert_eq!(cx.debug_bounds("status-left").unwrap().size.height, line, "le texte de la barre suit le zoom");
    cx.simulate_keystrokes("ctrl-0");
    // Table ouverte : la barre à sa droite, la table toute la hauteur.
    cx.simulate_keystrokes("ctrl-t");
    draw(cx);
    let bar = cx.debug_bounds("status").unwrap();
    assert_eq!(bar.left(), px(super::TOC_WIDTH), "barre sous la table");
    let toc = cx.debug_bounds("toc-0").unwrap();
    assert!(toc.right() <= bar.left());
    // Le fichier réécrit : la barre le dit.
    write_atomically(&path, &format!("{md}\r\nFin.\r\n"));
    assert!(
        wait_until(cx, &reader, |r| r.status_texts().1.contains("mixte")).is_some(),
        "barre non mise à jour au rechargement"
    );
    // Montrée par Ctrl+B malgré `status_bar = false` : relue sans
    // changement, la bascule tient ; la clé changée s'applique.
    reader.update(cx, |r, cx| r.reload(Ok((Config::default(), Vec::new())), cx));
    assert!(reader.read_with(cx, |r, _| r.status), "bascule défaite par une configuration inchangée");
    cx.simulate_keystrokes("ctrl-b");
    let mut on = Config::default();
    on.layout.status_bar = true;
    reader.update(cx, |r, cx| r.reload(Ok((on, Vec::new())), cx));
    assert!(reader.read_with(cx, |r, _| r.status), "clé status_bar relue sans effet");
    std::fs::remove_dir_all(&dir).ok();
}

// C83 — `status_bar = true` montre la barre dès l'ouverture.
#[gpui::test]
fn c83_status_bar_at_opening(cx: &mut TestAppContext) {
    let mut on = Config::default();
    on.layout.status_bar = true;
    let doc = maud_doc::parse("Texte.");
    let (_, cx) =
        cx.add_window_view(|window, cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), on, fonts(), window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("status").is_some(), "barre absente malgré status_bar = true");
}

// C83 — montrée, la barre se redessine d'elle-même : « il y a N min » reste
// juste sans que rien d'autre ne bouge.
#[gpui::test]
fn c83_status_bar_refreshes_itself(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Texte.");
    cx.simulate_keystrokes("ctrl-b");
    reader.update(cx, |r, _| {
        r.file = Some(super::status::FileInfo {
            size: 6,
            modified: Some(std::time::SystemTime::now() - std::time::Duration::from_millis(59_200)),
            bom: false,
            endings: "LF",
        })
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let shown = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.status_text.1.clone());
    assert!(shown(cx).contains("à l'instant"), "témoin : {}", shown(cx));
    std::thread::sleep(std::time::Duration::from_millis(1_000));
    cx.executor().advance_clock(super::status::STATUS_TICK);
    cx.run_until_parked();
    assert!(shown(cx).contains("il y a 1 min"), "barre non rafraîchie : {}", shown(cx));
}

// C84 — la table et la barre prennent leur taille de la configuration, relue
// à chaud, et non celle du corps.
#[gpui::test]
fn c84_toc_and_status_sizes_from_config(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(3, ""));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("ctrl-t ctrl-b");
    draw(cx);
    let heights = |cx: &mut VisualTestContext| {
        (cx.debug_bounds("toc-0").unwrap().size.height, cx.debug_bounds("status-left").unwrap().size.height)
    };
    let (toc, status) = heights(cx);
    let mut c = Config::default();
    c.fonts.toc.size = 28.;
    c.fonts.status.size = 26.;
    reader.update(cx, |r, cx| r.reload(Ok((c, Vec::new())), cx));
    draw(cx);
    let (toc2, status2) = heights(cx);
    assert!(
        toc2 > toc * 1.8 && status2 > status * 1.8,
        "tailles non suivies : table {toc:?} → {toc2:?}, barre {status:?} → {status2:?}"
    );
    // Le corps agrandi ne les change pas.
    let mut c = Config::default();
    c.fonts.body.size = 32.;
    reader.update(cx, |r, cx| r.reload(Ok((c, Vec::new())), cx));
    draw(cx);
    assert_eq!(heights(cx), (toc, status), "table ou barre à la taille du corps");
    // Une grande barre : son texte y tient, la dernière ligne reste au-dessus.
    let mut c = Config::default();
    c.fonts.status.size = 40.;
    reader.update(cx, |r, cx| r.reload(Ok((c, Vec::new())), cx));
    cx.simulate_keystrokes("end");
    draw(cx);
    let (bar, text) = (cx.debug_bounds("status").unwrap(), cx.debug_bounds("status-left").unwrap());
    assert!(text.size.height <= bar.size.height, "texte plus haut que la barre : {text:?} / {bar:?}");
    let last = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds());
    assert!(last.bottom() <= bar.top(), "dernière ligne sous la grande barre : {last:?} / {bar:?}");
}

// C85 — une rafale de zoom ne s'applique qu'une fois, 150 ms après son
// dernier pas ; d'ici là, un voile et le zoom visé ; Ctrl+0 est immédiat.
#[gpui::test]
fn c85_zoom_burst_applies_once_settled(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(5, ""));
    let body = reader.read_with(cx, |r, _| r.look.body_size);
    let size = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.look.body_size);
    let pending = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.pending_zoom);
    let step = std::time::Duration::from_millis(100);
    // Cinq pas, à 100 ms d'écart : rien ne s'applique pendant la rafale.
    for _ in 0..5 {
        cx.simulate_keystrokes("ctrl-=");
        cx.executor().advance_clock(step);
        cx.run_until_parked();
        assert_eq!(size(cx), body, "taille changée pendant la rafale");
    }
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(pending(cx), Some(15), "zoom visé");
    let veil = cx.debug_bounds("zoom-veil").expect("voile absent pendant la rafale");
    let window = cx.update(|window, _| window.viewport_size());
    assert_eq!(veil.size, window, "le voile ne couvre pas la fenêtre");
    let label = cx.debug_bounds("zoom-label").expect("étiquette absente");
    assert!(
        (label.center().x - window.width / 2.).abs() <= px(1.)
            && (label.center().y - window.height / 2.).abs() <= px(1.),
        "étiquette hors du centre : {label:?}"
    );
    // 150 ms après le dernier pas : appliqué d'un coup, l'étiquette part.
    cx.executor().advance_clock(super::ZOOM_SETTLE - step);
    cx.run_until_parked();
    assert_eq!(size(cx), body * 1.5, "rafale non appliquée");
    assert_eq!(pending(cx), None, "étiquette laissée");
    // Ctrl+0 : aussitôt, et la rafale en cours tombe.
    cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-0");
    assert_eq!((size(cx), pending(cx)), (body, None), "Ctrl+0 différé");
    settle(cx);
    assert_eq!(size(cx), body, "rafale appliquée malgré Ctrl+0");
    // Table et barre ouvertes : le voile ne couvre que la page.
    cx.simulate_keystrokes("ctrl-t ctrl-b ctrl-=");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (veil, bar) = (cx.debug_bounds("zoom-veil").unwrap(), cx.debug_bounds("status").unwrap());
    assert_eq!(veil.left(), px(super::TOC_WIDTH), "voile sur la table : {veil:?}");
    assert_eq!(veil.bottom(), bar.top(), "voile sur la barre : {veil:?} / {bar:?}");
    let label = cx.debug_bounds("zoom-label").unwrap();
    assert!((label.center().x - veil.center().x).abs() <= px(1.), "étiquette hors du centre de la page");
}

// C86 — Ctrl+H montre la fiche des gestes ; Ctrl+H, Échap ou un clic la
// ferment ; Échap ne ferme pas aussi la recherche ; chaque raccourci y est.
#[gpui::test]
fn c86_help_card(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(3, ""));
    let shown = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.help);
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("ctrl-h");
    draw(cx);
    assert!(shown(cx), "Ctrl+H n'a pas montré la fiche");
    let card = cx.debug_bounds("help-card").expect("fiche non dessinée");
    let window = cx.update(|window, _| window.viewport_size());
    assert!(
        (card.center().x - window.width / 2.).abs() <= px(1.) && (card.center().y - window.height / 2.).abs() <= px(1.),
        "fiche hors du centre : {card:?}"
    );
    cx.simulate_keystrokes("ctrl-h");
    assert!(!shown(cx), "Ctrl+H n'a pas fermé la fiche");
    // Échap ferme la fiche, pas la recherche ouverte dessous.
    cx.simulate_keystrokes("ctrl-f ctrl-h escape");
    assert!(!shown(cx), "Échap n'a pas fermé la fiche");
    assert!(reader.read_with(cx, |r, _| r.search.is_some()), "Échap a fermé aussi la recherche");
    // Un clic la ferme.
    cx.simulate_keystrokes("escape ctrl-h");
    draw(cx);
    cx.simulate_click(point(px(20.), window.height / 2.), Modifiers::none());
    assert!(!shown(cx), "un clic n'a pas fermé la fiche");
    // Le zoom ne la change pas.
    cx.simulate_keystrokes("ctrl-h");
    draw(cx);
    let before = cx.debug_bounds("help-card").unwrap().size;
    cx.simulate_keystrokes("escape ctrl-= ctrl-= ctrl-h");
    settle(cx);
    draw(cx);
    assert_eq!(cx.debug_bounds("help-card").unwrap().size, before, "la fiche suit le zoom");
}

// C86 — chaque raccourci clavier lié figure dans la fiche.
#[gpui::test]
fn c86_every_binding_is_in_the_help(cx: &mut TestAppContext) {
    cx.update(bind_keys);
    let listed: Vec<&str> = super::help::HELP.iter().flat_map(|(keys, _, _)| keys.iter().copied()).collect();
    let bound: Vec<String> = cx.update(|cx| {
        cx.key_bindings()
            .borrow()
            .bindings()
            .map(|b| b.keystrokes().iter().map(|k| k.unparse()).collect::<Vec<_>>().join(" "))
            .collect()
    });
    assert!(!bound.is_empty());
    for key in &bound {
        assert!(listed.contains(&key.as_str()), "raccourci {key} absent de la fiche");
    }
}

// C87 — Ctrl+I inverse le thème affiché ; l'inversion tient au changement
// d'apparence et à la relecture ; un second Ctrl+I revient au thème retenu.
#[gpui::test]
fn c87_ctrl_i_inverts_the_theme(cx: &mut TestAppContext) {
    use crate::look::{DARK, LIGHT};
    let (reader, cx) = open_doc(cx, "Texte.");
    let shown =
        |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| (*r.look.palette == DARK, *r.base.palette == DARK));
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Light, cx));
    assert_eq!(shown(cx), (false, false), "témoin : clair");
    cx.simulate_keystrokes("ctrl-i");
    assert_eq!(shown(cx), (true, true), "Ctrl+I n'a pas assombri");
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    assert_eq!(shown(cx), (false, false), "inversion perdue au passage du système en sombre");
    let mut light = Config::default();
    light.theme.mode = crate::config::Mode::Light;
    reader.update(cx, |r, cx| r.reload(Ok((light, Vec::new())), cx));
    assert_eq!(shown(cx), (true, true), "inversion perdue à la relecture");
    cx.simulate_keystrokes("ctrl-i");
    assert_eq!(shown(cx), (false, false), "second Ctrl+I sans retour");
    assert_eq!(*reader.read_with(cx, |r, _| r.look.palette), LIGHT);
}

// C89 — le bouton d'un bloc de code copie sa source exacte, sans numéros ni
// sélection, et dit « Copié » 1,5 s ; un diagramme n'en a pas.
#[gpui::test]
fn c89_copy_button_on_code_blocks(cx: &mut TestAppContext) {
    let md = "Avant.\n\n```rust\n\tlet x = 1;\n\tif x {}\n```\n\n```mermaid\ngraph TD; A-->B\n```\n";
    cx.update(bind_keys);
    let mut config = Config::default();
    config.code.line_numbers = true;
    let doc = maud_doc::parse(md);
    let (reader, cx) = cx
        .add_window_view(|window, cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), config, fonts(), window, cx));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    draw(cx);
    let label = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.copied);
    let button = cx.debug_bounds("copy-1").expect("bouton absent du bloc de code");
    let block = reader.read_with(cx, |r, _| r.layouts[1].as_ref().unwrap().bounds());
    assert!(
        button.right() > block.left() && button.top() < block.top() + px(10.),
        "bouton hors du coin haut droit : {button:?} / {block:?}"
    );
    assert!(cx.debug_bounds("copy-2").is_none(), "bouton sur un diagramme");
    cx.simulate_keystrokes("ctrl-a");
    let selection = reader.read_with(cx, |r, _| r.selection.clone());
    cx.simulate_mouse_move(button.center(), None, Modifiers::none());
    cx.simulate_click(button.center(), Modifiers::none());
    assert_eq!(clipboard(cx).as_deref(), Some("\tlet x = 1;\n\tif x {}"), "source non copiée exactement");
    assert_eq!(reader.read_with(cx, |r, _| r.selection.clone()), selection, "le clic a touché à la sélection");
    assert_eq!(label(cx), Some(1), "« Copié » jamais dit");
    cx.executor().advance_clock(super::COPIED_FOR);
    cx.run_until_parked();
    assert_eq!(label(cx), None, "« Copié » laissé");
}

// C90 — trop large, un tableau se répartit comme dans un navigateur : il
// tient dans la colonne, chaque mot entier ; si les mots les plus longs
// dépassent déjà, il défile, chaque colonne à son mot le plus long.
#[gpui::test]
fn c90_wide_table_shares_the_column_like_a_browser(cx: &mut TestAppContext) {
    let rows = [
        "| Registration: partner API unreadable | 201 | 3001 | `SendOCPIResponse(creds)` with partner credentials attached |",
        "| Forward: target unreachable or without the module | 200 | 4003 | `SendOCPIHubError()` when the target cannot be reached at all |",
    ];
    let md = format!(
        "{}\n\n| Scenario | HTTP | OCPI | Function |\n|---|---|---|---|\n{}\n\n{}",
        "mot ".repeat(80),
        rows.join("\n"),
        "fin ".repeat(80)
    );
    let (reader, cx) = open_doc(cx, &md);
    // Une fenêtre plus étroite que la colonne de texte : la page borne.
    cx.simulate_resize(gpui::size(px(640.), px(800.)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let column = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds());
    // Feuilles : 0 le paragraphe, 1–4 l'en-tête, puis quatre cellules par ligne.
    let (first, last) = reader
        .read_with(cx, |r, _| (r.layouts[1].as_ref().unwrap().bounds(), r.layouts[12].as_ref().unwrap().bounds()));
    assert!(
        first.left() >= column.left() && last.right() <= column.right() + px(1.),
        "le tableau déborde : {first:?} … {last:?} dans {column:?}"
    );
    // Réparti, il tient au pixel : rien à défiler, aucun dégradé (C91).
    assert_eq!(reader.read_with(cx, |r, _| r.fades.clone()), [(false, false)], "le tableau réparti défile encore");
    // Le code garde chaque identifiant sur une ligne.
    let one_line = |cx: &mut VisualTestContext, leaf: usize, word: &str| {
        reader.read_with(cx, |r, _| {
            let content = &r.doc.text(leaf).content;
            let start = content.find(word).unwrap();
            let l = r.layouts[leaf].as_ref().unwrap();
            let (a, b) = (l.position_for_index(start).unwrap(), l.position_for_index(start + word.len() - 1).unwrap());
            a.y == b.y
        })
    };
    assert!(one_line(cx, 8, "SendOCPIResponse(creds)"), "identifiant coupé");
    assert!(one_line(cx, 12, "SendOCPIHubError()"), "identifiant coupé");
}

// C90 — des mots plus longs que la colonne : il défile, chaque mot entier.
#[gpui::test]
fn c90_too_long_words_scroll_each_column_at_its_minimum(cx: &mut TestAppContext) {
    let long = |i: usize| format!("`{}{i}`", "Identifiant".repeat(4));
    let md =
        format!("{}\n\n| a | b | c |\n|---|---|---|\n| {} | {} | {} |", "mot ".repeat(80), long(1), long(2), long(3));
    let (reader, cx) = open_doc(cx, &md);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let column = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds());
    let cells: Vec<_> = reader.read_with(cx, |r, _| (4..7).map(|i| r.layouts[i].as_ref().unwrap().bounds()).collect());
    let total = cells[2].right() - cells[0].left();
    assert!(total > column.size.width, "témoin : les minimums dépassent ({total:?} / {:?})", column.size.width);
    for i in 4..7 {
        let word = format!("{}{}", "Identifiant".repeat(4), i - 3);
        let leaf_ok = reader.read_with(cx, |r, _| {
            let l = r.layouts[i].as_ref().unwrap();
            l.position_for_index(0).unwrap().y == l.position_for_index(word.len() - 1).unwrap().y
        });
        assert!(leaf_ok, "cellule {i} : mot coupé");
    }
}

// C91 — un tableau qui défile montre un dégradé du côté où il reste à voir ;
// un tableau qui tient n'en montre aucun ; justes dès la première image.
#[gpui::test]
fn c91_scrolling_table_shows_fades(cx: &mut TestAppContext) {
    let long = |i: usize| format!("`{}{i}`", "Identifiant".repeat(4));
    let md = format!(
        "| x | y |\n|---|---|\n| 1 | 2 |\n\n| a | b | c |\n|---|---|---|\n| {} | {} | {} |\n\n{}",
        long(1),
        long(2),
        long(3),
        "fin ".repeat(40)
    );
    let (reader, cx) = open_doc(cx, &md);
    let fades = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.fades.clone());
    // Sans rien d'autre que l'ouverture : la première image mesurée suffit.
    assert_eq!(fades(cx), [(false, false), (false, true)], "dégradés à l'ouverture");
    // Défilé jusqu'au bout : à gauche seulement.
    let p = reader.read_with(cx, |r, _| r.layouts[7].as_ref().unwrap().bounds().center());
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(-5000.), px(0.))), Modifiers::none());
    assert_eq!(fades(cx)[1], (true, false), "dégradés au bout");
    // À mi-chemin : des deux côtés.
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(60.), px(0.))), Modifiers::none());
    assert_eq!(fades(cx)[1], (true, true), "dégradés à mi-chemin");
}

// C92 — flèches et pages : deux lignes, un écran moins une ligne ; table
// ouverte, d'un titre à l'autre ; Espace reste une lettre dans la recherche.
#[gpui::test]
fn c92_arrows_and_pages(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext| f32::from(-reader.read_with(cx, |r, _| r.scroll.offset().y));
    let (line, view) =
        reader.read_with(cx, |r, _| (r.look.body_size * r.look.line_height, f32::from(r.scroll.bounds().size.height)));
    let near = |a: f32, b: f32, what: &str| assert!((a - b).abs() <= 1., "{what} : {a}, attendu {b}");
    cx.simulate_keystrokes("down");
    near(top(cx), 2. * line, "↓");
    cx.simulate_keystrokes("up");
    near(top(cx), 0., "↑");
    cx.simulate_keystrokes("pagedown");
    near(top(cx), view - line, "Page↓");
    cx.simulate_keystrokes("space");
    near(top(cx), 2. * (view - line), "Espace");
    cx.simulate_keystrokes("shift-space");
    near(top(cx), view - line, "Maj+Espace");
    cx.simulate_keystrokes("pageup");
    near(top(cx), 0., "Page↑");
    // Dans la recherche, Espace s'écrit.
    cx.simulate_keystrokes("ctrl-f a space b");
    near(top(cx), 0., "Espace a défilé pendant la recherche");
    assert_eq!(reader.read_with(cx, |r, _| r.search.as_ref().unwrap().query.clone()), "a b");
    cx.simulate_keystrokes("escape");
    // Table ouverte : d'un titre à l'autre.
    cx.simulate_keystrokes("ctrl-t");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    assert!(heading_offset(&reader, cx, "section-0").abs() <= px(1.), "↓ : Section 0 pas en haut");
    cx.simulate_keystrokes("down down");
    assert!(heading_offset(&reader, cx, "section-2").abs() <= px(1.), "↓↓ : Section 2 pas en haut");
    cx.simulate_keystrokes("up");
    assert!(heading_offset(&reader, cx, "section-1").abs() <= px(1.), "↑ : Section 1 pas en haut");
}

// C93 — table ouverte, la section courante est marquée, suit le défilement,
// et la table défile pour la garder en vue.
#[gpui::test]
fn c93_toc_marks_the_current_section(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(80, ""));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("ctrl-t");
    draw(cx);
    let current = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.toc_current);
    assert_eq!(current(cx), Some(0), "à l'ouverture");
    let go = |cx: &mut VisualTestContext, n: usize| {
        let leaf = reader.read_with(cx, |r, _| r.doc.toc()[n].leaf);
        reader.update(cx, |r, cx| r.go_to(leaf, cx));
        draw(cx);
    };
    go(cx, 10);
    assert_eq!(current(cx), Some(10), "marque non suivie");
    // Un peu plus bas dans la section 10 : toujours elle.
    reader.update(cx, |r, cx| {
        let y = r.scroll.offset().y;
        r.scroll.set_offset(point(px(0.), y - px(40.)));
        cx.notify();
    });
    draw(cx);
    assert_eq!(current(cx), Some(10), "marque décalée dans la section");
    // Loin : la table défile pour montrer l'entrée.
    go(cx, 70);
    assert_eq!(current(cx), Some(70));
    let entry = cx.debug_bounds("toc-70").expect("entrée 70 jamais dessinée");
    let marked = cx.debug_bounds("toc-current").unwrap();
    let window = cx.update(|window, _| window.viewport_size());
    assert!(entry.top() >= px(0.) && entry.bottom() <= window.height, "entrée courante hors de vue : {entry:?}");
    assert!(
        (marked.center().y - entry.center().y).abs() < entry.size.height,
        "marque ailleurs que sur l'entrée 70 : {marked:?} / {entry:?}"
    );
}

// C94 — la page bouge : un trait de position, proportionné et placé, puis
// caché une seconde après le dernier mouvement ; rien si tout tient.
#[gpui::test]
fn c94_transient_position_bar(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    draw(cx);
    let shown = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.position);
    assert!(!shown(cx), "montré sans mouvement");
    cx.simulate_keystrokes("pagedown");
    draw(cx);
    assert!(shown(cx), "jamais montré");
    let bar = cx.debug_bounds("position-bar").expect("trait non dessiné");
    let (view, max, top) = reader.read_with(cx, |r, _| {
        (
            f32::from(r.scroll.bounds().size.height),
            f32::from(r.scroll.max_offset().height),
            f32::from(-r.scroll.offset().y),
        )
    });
    let radius = super::frame::RADIUS;
    let track = view - 2. * radius;
    let height = (track * view / (view + max)).max(24.);
    assert!((f32::from(bar.size.height) - height).abs() <= 1., "hauteur {:?}, attendu {height}", bar.size.height);
    assert!((f32::from(bar.top()) - radius - top / max * (track - height)).abs() <= 1., "position {:?}", bar.top());
    let width = cx.update(|window, _| window.viewport_size().width);
    assert!(bar.right() > width - px(10.) && bar.right() <= width, "pas sur le bord droit : {bar:?}");
    // Un second mouvement avant la seconde : le délai repart.
    cx.executor().advance_clock(std::time::Duration::from_millis(700));
    cx.simulate_keystrokes("pagedown");
    draw(cx);
    let moved = cx.debug_bounds("position-bar").unwrap();
    assert!(moved.top() > bar.top(), "position figée");
    cx.executor().advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    assert!(shown(cx), "délai non relancé par le second mouvement");
    cx.executor().advance_clock(super::nav::POSITION_FOR);
    cx.run_until_parked();
    assert!(!shown(cx), "jamais caché");
    // Aux deux bouts, il reste hors des coins arrondis.
    cx.simulate_keystrokes("home");
    draw(cx);
    let first = cx.debug_bounds("position-bar").unwrap();
    assert!((first.top() - px(radius)).abs() <= px(0.5), "en haut, sous l'arrondi : {first:?}");
    cx.simulate_keystrokes("end");
    draw(cx);
    let last = cx.debug_bounds("position-bar").unwrap();
    assert!((last.bottom() - px(view - radius)).abs() <= px(1.), "en bas, sous l'arrondi : {last:?}");
}

// C94 — un document qui tient dans la vue n'a pas de trait.
#[gpui::test]
fn c94_no_bar_when_everything_fits(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Court.");
    cx.simulate_keystrokes("pagedown down");
    reader.update(cx, |r, cx| {
        r.last_offset = Some(px(-5.));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("position-bar").is_none(), "trait sur un document qui tient");
}

// C95 — dans une cellule, une ligne ne se coupe qu'à une espace : chaque
// mot, ponctuation comprise, reste sur une ligne ; le texte est inchangé.
#[gpui::test]
fn c95_table_cells_wrap_at_spaces_only(cx: &mut TestAppContext) {
    // Des longueurs variées, pour qu'une fin de ligne tombe sur `msg)`.
    let rows: Vec<String> = (0..24)
        .map(|k| {
            format!(
                "| Cas {k} | {} | `Send{}(w, {k}, msg)` puis `Relay(a, b)` avec {} |",
                "texte ".repeat(k % 5 + 1).trim(),
                "X".repeat(k % 9),
                "mots ".repeat(k % 7 + 2).trim()
            )
        })
        .collect();
    let md = format!("| Scenario | Détail | Function |\n|---|---|---|\n{}", rows.join("\n"));
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_resize(gpui::size(px(640.), px(4000.)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (mut wrapped, mut checked) = (0, 0);
    reader.read_with(cx, |r, _| {
        for row in 0..24 {
            let leaf = 3 + row * 3 + 2;
            let content = &r.doc.text(leaf).content;
            let l = r.layouts[leaf].as_ref().unwrap();
            let y = |i: usize| l.position_for_index(i).unwrap().y;
            if y(content.len() - 1) > y(0) {
                wrapped += 1;
            }
            let x = |i: usize| l.position_for_index(i).unwrap().x;
            let mut at = 0;
            let mut previous_end: Option<usize> = None;
            for word in content.split(' ') {
                if !word.is_empty() {
                    let end = at + word.len() - 1;
                    assert_eq!(y(at), y(end), "ligne {row} : « {word} » coupé dans {content:?}");
                    // Renvoyé à la ligne : il ne tenait pas au bout de la
                    // précédente. Les positions sont des débuts de lettre :
                    // manquent la dernière du mot d'avant, l'espace et la
                    // dernière du mot.
                    if let Some(p) = previous_end.filter(|&p| y(p) < y(at)) {
                        let room = l.bounds().right() - x(p);
                        let letter = x(at + 1) - x(at);
                        assert!(
                            x(end) - x(at) + letter * 3. > room,
                            "ligne {row} : « {word} » renvoyé alors qu'il tenait"
                        );
                    }
                    previous_end = Some(end);
                    checked += 1;
                }
                at += word.len() + 1;
            }
        }
    });
    assert!(wrapped >= 12 && checked > 100, "témoin : trop peu de cellules repliées ({wrapped})");
    // Le texte du modèle n'a pas bougé : la copie rend des espaces.
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    let copied = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert!(
        copied.contains("Send(w, 0, msg) puis Relay(a, b) avec mots mots") && !copied.contains("msg)\npuis"),
        "copie altérée"
    );
}

// C96 — des images prêtes en rafale : un seul rendu, au terme du délai.
#[gpui::test]
fn c96_ready_pictures_share_one_render(cx: &mut TestAppContext) {
    use gpui::AppContext as _;
    let formulas: Vec<String> = (1..=12).map(|i| format!("$x^{{{i}}}$")).collect();
    let md = format!("Formules : {}.", formulas.join(" et "));
    cx.update(bind_keys);
    let doc = maud_doc::parse(&md);
    let window = cx.update(|cx| {
        cx.open_window(Default::default(), |window, cx| {
            cx.new(|cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), Config::default(), fonts(), window, cx))
        })
        .unwrap()
    });
    assert_eq!(super::PICTURES_SETTLE, std::time::Duration::from_millis(80), "le délai promis");
    let state = |cx: &mut TestAppContext| window.update(cx, |r, _, _| (r.renders, r.pictures.renders)).unwrap();
    // Les douze formules se font en tâche de fond, sans redessiner.
    cx.run_until_parked();
    let (before, made) = state(cx);
    assert_eq!(made, 12, "témoin : douze formules faites");
    // Avant le terme du délai : rien de plus.
    cx.executor().advance_clock(super::PICTURES_SETTLE - std::time::Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(state(cx).0, before, "redessiné avant le terme du délai");
    // À son terme : un rendu, et un seul, qui les montre.
    cx.executor().advance_clock(std::time::Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(state(cx).0, before + 1, "un rendu par image, ou aucun");
    let painted = window.update(cx, |r, _, _| r.painted.borrow().len()).unwrap();
    assert_eq!(painted, 12, "les formules ne sont pas montrées");
    // Des images prêtes en continu : le délai court depuis la première, une
    // suite ininterrompue ne retarde pas le rendu.
    let ms = std::time::Duration::from_millis;
    window.update(cx, |r, _, cx| r.show_pictures(cx)).unwrap();
    cx.executor().advance_clock(ms(50));
    cx.run_until_parked();
    window.update(cx, |r, _, cx| r.show_pictures(cx)).unwrap();
    cx.executor().advance_clock(ms(30));
    cx.run_until_parked();
    assert_eq!(state(cx).0, before + 2, "le délai repart à chaque image prête");
}

// C98 — une image faite reste au cache hors de vue : y revenir ne la refait pas.
#[gpui::test]
fn c98_pictures_stay_cached_out_of_view(cx: &mut TestAppContext) {
    let md = format!("```mermaid\n{FLOW}\n```\n\n{}", sections(40, ""));
    let (reader, cx) = open_doc(cx, &md);
    let renders = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.pictures.renders);
    assert_eq!(renders(cx), 1, "témoin : le diagramme fait");
    cx.simulate_keystrokes("end");
    show_pictures(cx);
    assert!(reader.read_with(cx, |r, _| !r.built.painted.borrow().contains(&0)), "témoin : le diagramme hors de vue");
    cx.simulate_keystrokes("home");
    show_pictures(cx);
    assert!(reader.read_with(cx, |r, _| r.built.painted.borrow().contains(&0)), "témoin : le diagramme revu");
    assert_eq!(renders(cx), 1, "le diagramme refait en revenant");
}

// C99 — seuls les blocs en vue (et la marge) sont bâtis ; loin, ni mise en
// page ni image lancée ; une mise en page gardée a ses bornes.
#[gpui::test]
fn c99_only_blocks_in_view_are_built(cx: &mut TestAppContext) {
    let md = format!("{}```mermaid\n{FLOW}\n```\n", sections(200, ""));
    let (reader, cx) = open_doc(cx, &md);
    let (blocks, built, renders) =
        reader.read_with(cx, |r, _| (r.doc.blocks.len(), r.built.last.len(), r.pictures.renders));
    assert!(blocks > 2000, "témoin : un long document ({blocks} blocs)");
    assert!(built > 0 && built < 60, "{built} blocs bâtis pour une image");
    assert_eq!(renders, 0, "le diagramme du bas lancé sans être en vue");
    let last = reader.read_with(cx, |r, _| r.doc.toc().last().unwrap().leaf);
    assert!(reader.read_with(cx, |r, _| r.layouts[last].is_none()), "le dernier titre mis en page");
    // Chaque mise en page gardée a des bornes, dans la vue ou tout près.
    let (view, tops) = reader.read_with(cx, |r, _| {
        (r.scroll.bounds(), r.layouts.iter().flatten().map(|l| l.bounds().top()).collect::<Vec<_>>())
    });
    assert!(
        !tops.is_empty() && tops.iter().all(|t| *t < view.bottom() + px(super::page::OVERDRAW)),
        "mise en page loin de la vue"
    );
    // Juste après une image qui mesure de nouveaux blocs pour la marge :
    // les leurs, jamais peints, sont tombées (leurs bornes n'existent pas).
    cx.simulate_keystrokes("pagedown");
    let measured = reader.read_with(cx, |r, _| r.built.last.iter().any(|b| !r.built.painted.borrow().contains(b)));
    assert!(measured, "témoin : des blocs mesurés pour la marge");
    let tops = reader.read_with(cx, |r, _| r.layouts.iter().flatten().map(|l| l.bounds().top()).count());
    assert!(tops > 0);
}

// C100 — les positions tiennent sur des hauteurs estimées puis mesurées :
// le milieu du document est au milieu, End atteint le bas exact.
#[gpui::test]
fn c100_positions_from_measured_and_estimated_heights(cx: &mut TestAppContext) {
    let para = "mot ".repeat(160);
    let md: String = (0..60).map(|i| format!("## Partie {i}\n\n{para}\n\n{para}\n\n")).collect();
    let (reader, cx) = open_doc(cx, &md);
    // Au milieu, par la position seule : la partie montrée est vers 30.
    reader.update(cx, |r, cx| {
        let max = r.scroll.max_offset().height;
        r.scroll.set_offset(point(px(0.), -max / 2.));
        cx.notify();
    });
    cx.run_until_parked();
    let current = reader.read_with(cx, |r, _| r.current_heading()).unwrap();
    assert!((20..=40).contains(&current), "au milieu, la partie {current}");
    // End : le bas exact, le dernier paragraphe dessiné, la position au maximum.
    cx.simulate_keystrokes("end");
    let (top, max, last) = reader.read_with(cx, |r, _| {
        (r.scroll.offset().y, r.scroll.max_offset().height, r.layouts[r.doc.leaves.len() - 1].is_some())
    });
    assert!(last, "End : le dernier paragraphe pas dessiné");
    assert!((top + max).abs() <= px(0.5), "End : la position ({top:?}) n'est pas le maximum ({max:?})");
}

// C101 — sauter vers une feuille jamais dessinée la place au pixel ; la
// section courante et le titre suivant valent hors de la zone dessinée.
#[gpui::test]
fn c101_jumps_to_never_drawn_leaves(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(120);
    let mut md: String = (0..12).map(|i| format!("## Section {i}\n\n{filler}")).collect();
    // Du texte après le bloc de code : l'occurrence peut monter au tiers.
    md.push_str(&format!(
        "> ### Cité\n>\n> Dedans.\n\n```text\n{}licorne\n```\n\n{filler}Fin.\n",
        "ligne\n".repeat(200)
    ));
    let (reader, cx) = open_doc(cx, &md);
    let leaf_of = |cx: &mut VisualTestContext, anchor: &str| {
        reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == anchor).unwrap().leaf)
    };
    let drawn = |cx: &mut VisualTestContext, leaf: usize| reader.read_with(cx, |r, _| r.layouts[leaf].is_some());
    // Un titre imbriqué, loin : le saut le place au pixel.
    let cited = leaf_of(cx, "cité");
    assert!(!drawn(cx, cited), "témoin : jamais dessiné");
    reader.update(cx, |r, cx| r.go_to(cited, cx));
    cx.run_until_parked();
    assert!(
        heading_offset(&reader, cx, "cité").abs() <= px(1.),
        "titre cité : {:?}",
        heading_offset(&reader, cx, "cité")
    );
    // Une occurrence au fond d'un long bloc de code : au tiers de la vue.
    cx.simulate_keystrokes("home ctrl-f");
    cx.simulate_input("licorne");
    let (y, view) = reader.read_with(cx, |r, _| {
        let f = &r.search.as_ref().unwrap().found[0];
        let l = r.layouts[f.leaf].as_ref().expect("occurrence dessinée");
        (l.position_for_index(f.range.start).unwrap().y, r.scroll.bounds())
    });
    assert!(
        (y - view.top() - view.size.height / 3.).abs() <= px(1.),
        "occurrence à {:?} dans {view:?}",
        y - view.top()
    );
    cx.simulate_keystrokes("escape");
    // Au milieu de la section 9 : son titre, loin au-dessus, est la section
    // courante ; ↓ va à la section 10, jamais dessinée ; ↑ revient à la 9.
    cx.simulate_keystrokes("ctrl-t");
    let s9 = leaf_of(cx, "section-9");
    reader.update(cx, |r, cx| r.go_to(s9, cx));
    cx.run_until_parked();
    reader.update(cx, |r, cx| {
        let y = r.scroll.offset().y;
        r.scroll.set_offset(point(px(0.), y - px(2000.)));
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(!drawn(cx, s9), "témoin : le titre 9 hors de la zone dessinée");
    assert_eq!(reader.read_with(cx, |r, _| r.toc_current), Some(9), "section courante");
    let s10 = leaf_of(cx, "section-10");
    assert!(!drawn(cx, s10), "témoin : le titre 10 hors de la zone dessinée");
    cx.simulate_keystrokes("down");
    assert!(
        heading_offset(&reader, cx, "section-10").abs() <= px(1.),
        "↓ : section 10 à {:?}",
        heading_offset(&reader, cx, "section-10")
    );
    cx.simulate_keystrokes("up");
    assert!(
        heading_offset(&reader, cx, "section-9").abs() <= px(1.),
        "↑ : section 9 à {:?}",
        heading_offset(&reader, cx, "section-9")
    );
}

// C102 — au-dessus de blocs mal estimés, ↑ et Page↑ déplacent le contenu de
// leur pas exact à l'écran ; une touche, la molette ou un rechargement
// abandonnent un saut en cours.
#[gpui::test]
fn c102_steps_are_exact_above_estimated_blocks(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(150);
    // Des images absentes : estimées 240 px, une ligne de texte alternatif ;
    // devant, assez de texte pour que gpui ne l'ait pas tout mesuré.
    let md = format!("{filler}{}Repère.\n\n{filler}", "![absente](absente.png)\n\n".repeat(6));
    let (reader, cx) = open_doc(cx, &md);
    let mark =
        reader.read_with(cx, |r, _| (0..r.doc.leaves.len()).find(|&l| r.doc.text(l).content == "Repère.").unwrap());
    let screen = |cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| {
            r.layouts[mark].as_ref().map(|l| l.bounds().top() - r.scroll.bounds().top()).expect("repère dessiné")
        })
    };
    let (line, view) =
        reader.read_with(cx, |r, _| (r.look.body_size * r.look.line_height, f32::from(r.scroll.bounds().size.height)));
    let jump = |cx: &mut VisualTestContext| {
        reader.update(cx, |r, cx| r.go_to(mark, cx));
        cx.run_until_parked();
        assert!(screen(cx).abs() <= px(1.), "témoin : repère en haut ({:?})", screen(cx));
    };
    jump(cx);
    cx.simulate_keystrokes("up");
    assert!((f32::from(screen(cx)) - 2. * line).abs() <= 1., "↑ : repère à {:?}, attendu {}", screen(cx), 2. * line);
    jump(cx);
    cx.simulate_keystrokes("pageup");
    assert!(
        (f32::from(screen(cx)) - (view - line)).abs() <= 1.,
        "Page↑ : repère à {:?}, attendu {}",
        screen(cx),
        view - line
    );
    // Un saut pas encore réglé, puis un défilement (ce que font Home et les
    // touches) : la vue reste où l'utilisateur l'a mise.
    reader.update(cx, |r, cx| {
        r.go_to(mark, cx);
        r.scroll_to(0.);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), px(0.), "défilement défait par le saut");
    // Un saut de recherche pas encore réglé, puis un rechargement plus court :
    // le saut tombe avec l'ancien document.
    reader.update(cx, |r, cx| {
        r.aim(mark, Some(0), 1. / 3.);
        r.reload_doc(Ok(maud_doc::parse("Court.")), cx);
    });
    cx.run_until_parked();
    assert!(reader.read_with(cx, |r, _| r.goal.is_none()), "saut gardé après le rechargement");
}

// C103 — quand la table des hauteurs repart, aucune image ne montre le haut
// du document ; la table suit la largeur de colonne et le front matter.
#[gpui::test]
fn c103_relayout_never_shows_the_top(cx: &mut TestAppContext) {
    let para = "mot ".repeat(120);
    let body: String = (0..40).map(|i| format!("## Partie {i}\n\n{para}\n\n{para}\n\n")).collect();
    let fm = "---\ntitre: x\nauteur: y\nlieu: z\n---\n\n";
    let md = format!("{fm}{body}");
    let (reader, cx) = open_doc(cx, &md);
    // Le maintien sur la section (C15), sans le suivi des modifications (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let target = reader.read_with(cx, |r, _| r.doc.toc()[20].leaf);
    reader.update(cx, |r, cx| r.go_to(target, cx));
    cx.run_until_parked();
    let never_top = |cx: &mut VisualTestContext, what: &str| {
        let tops = reader.read_with(cx, |r, _| r.tops.clone());
        assert!(
            !tops.is_empty() && tops.iter().all(|&t| t > 0),
            "{what} : une image a montré le haut du document ({tops:?})"
        );
        assert!(heading_offset(&reader, cx, "partie-20").abs() <= px(1.), "{what} : partie 20 pas en haut");
    };
    let clear = |cx: &mut VisualTestContext| reader.update(cx, |r, _| r.tops.clear());
    // Rechargement : une ligne insérée au-dessus.
    clear(cx);
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&format!("{fm}Ajout.\n\n{body}"))), cx));
    cx.run_until_parked();
    never_top(cx, "rechargement");
    // Zoom.
    clear(cx);
    cx.simulate_keystrokes("ctrl-=");
    cx.executor().advance_clock(super::ZOOM_SETTLE);
    cx.run_until_parked();
    never_top(cx, "zoom");
    // Fenêtre bien plus étroite : la colonne rétrécit, les paragraphes
    // s'allongent, la hauteur totale estimée aussi.
    let max = |cx: &mut VisualTestContext| f32::from(reader.read_with(cx, |r, _| r.scroll.max_offset().height));
    let wide = max(cx);
    clear(cx);
    cx.simulate_resize(gpui::size(px(500.), px(1080.)));
    cx.run_until_parked();
    never_top(cx, "largeur");
    assert!(max(cx) > wide * 1.3, "table non ré-estimée pour la largeur : {wide} → {}", max(cx));
    // Front matter caché : la hauteur totale perd la sienne.
    let shown = max(cx);
    clear(cx);
    cx.simulate_keystrokes("ctrl-m");
    never_top(cx, "front matter");
    assert!(max(cx) < shown - 30., "front matter caché toujours compté : {shown} → {}", max(cx));
}

// C104 — un glisser qui finit sur une image en haut d'une page défilée
// s'arrête à la feuille qui la précède, pas au début du document.
#[gpui::test]
fn c104_drag_onto_a_picture_at_the_top_stops_before_it(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(80);
    let md = format!("{filler}![absente](absente.png)\n\nDessous.\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    let below =
        reader.read_with(cx, |r, _| (0..r.doc.leaves.len()).find(|&l| r.doc.text(l).content == "Dessous.").unwrap());
    let image = reader.read_with(cx, |r, _| r.leaf_block[below] - 1);
    // L'image en haut de la vue.
    reader.update(cx, |r, cx| r.go_to(below, cx));
    cx.run_until_parked();
    reader.update(cx, |r, cx| {
        let top = r.scroll.before(image);
        r.scroll_to(top);
        cx.notify();
    });
    cx.run_until_parked();
    let first = reader.read_with(cx, |r, _| r.built.painted.borrow().iter().min().copied());
    assert_eq!(first, Some(image), "témoin : l'image est le premier bloc dessiné");
    let top = reader.read_with(cx, |r, _| r.scroll.bounds().top());
    let from = at(&reader, cx, below, 3);
    drag(cx, from, point(px(960.), top + px(4.)));
    let head = reader.read_with(cx, |r, _| r.selection.head);
    assert_eq!(
        head,
        maud_doc::selection::Pos { leaf: below - 1, offset: "Un paragraphe de texte.".len() },
        "la sélection part au début du document"
    );
}

// C105 — le cumul de la table vaut la somme directe, et le bloc d'une
// position est celui du parcours bloc à bloc, blocs vides sautés.
#[test]
fn c105_cumulative_table_matches_direct_sums() {
    let heights = vec![10., 0., 25., 5., 0., 40., 0.];
    let mut page = super::page::Page::new();
    page.list.reset(heights.len());
    page.set_heights(heights.clone());
    for ix in 0..=heights.len() + 1 {
        let direct: f32 = heights[..ix.min(heights.len())].iter().sum();
        assert_eq!(page.before(ix), direct, "haut du bloc {ix}");
    }
    for y in [0., 5., 9.9, 10., 12., 35., 39.9, 40., 79.9, 80., 200.] {
        // Le parcours d'avant : on retire les blocs entiers que `y` dépasse.
        let (mut rest, mut ix) = (y, 0);
        while ix < heights.len() && rest >= heights[ix] {
            rest -= heights[ix];
            ix += 1;
        }
        let expected = if ix == heights.len() { (ix, 0.) } else { (ix, rest) };
        page.set_offset(point(px(0.), px(-y)));
        let top = page.list.logical_scroll_top();
        assert_eq!((top.item_ix, f32::from(top.offset_in_item)), expected, "position {y}");
    }
}

// Un autre document prend la fenêtre : sa table et sa liste
// sont les siennes, sa fin s'affiche.
#[gpui::test]
fn c100_other_document_gets_its_own_table(cx: &mut TestAppContext) {
    let dir = scratch("autre-table");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("long.md");
    let long = sections(40, "");
    std::fs::write(&path, &long).unwrap();
    let (reader, cx) = open_doc(cx, &sections(2, ""));
    reader.update_in(cx, |r, window, cx| r.replace_doc(path.clone(), maud_doc::parse(&long), window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("end");
    let (items, blocks, last) = reader.read_with(cx, |r, _| {
        (r.scroll.list.item_count(), r.doc.blocks.len(), r.layouts[r.doc.leaves.len() - 1].is_some())
    });
    assert_eq!(items, blocks, "la liste garde les blocs de l'ancien document");
    assert!(last, "la fin du nouveau document ne s'affiche pas");
}

// Un front matter caché ne laisse pas de blanc en tête.
#[gpui::test]
fn c80_hidden_front_matter_leaves_no_gap(cx: &mut TestAppContext) {
    let top = |cx: &mut TestAppContext, md: &str, hide: bool| {
        let (reader, cx) = open_doc(cx, md);
        if hide {
            cx.simulate_keystrokes("ctrl-m");
        }
        let leaf = reader.read_with(cx, |r, _| r.doc.toc()[0].leaf);
        top_in_view(&reader, cx, leaf)
    };
    let plain = top(cx, "# T\n\nCorps.", false);
    let hidden = top(cx, "---\ntitre: x\n---\n\n# T\n\nCorps.", true);
    assert!((hidden - plain).abs() <= px(1.), "front matter caché : titre à {hidden:?}, {plain:?} sans");
}

// C106 — un saut vers une feuille jamais dessinée la montre à sa place dès
// la première image peinte, même mal estimée dans son bloc et au-dessus.
#[gpui::test]
fn c106_jump_lands_in_its_first_frame(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(150);
    // Juste au-dessus, des images absentes (estimées 240 px, une ligne) ;
    // la cible au fond d'un long paragraphe.
    let long = format!("{}licorne.", "mot ".repeat(3000));
    let images = "![absente](absente.png)\n\n".repeat(4);
    let md = format!("{filler}{images}{long}\n\n## But\n\n{filler}{images}Une gazelle.\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    let leaf = reader
        .read_with(cx, |r, _| (0..r.doc.leaves.len()).find(|&l| r.doc.text(l).content.ends_with("licorne.")).unwrap());
    let start = reader.read_with(cx, |r, _| r.doc.text(leaf).content.len() - "licorne.".len());
    let first_frame = |cx: &mut VisualTestContext, what: &str| {
        let trace = reader.read_with(cx, |r, _| r.jump_trace.clone());
        assert!(matches!(trace.first(), Some(Some(_))), "{what} : cible absente de la première image ({trace:?})");
        assert_eq!(trace.iter().flatten().count(), trace.len(), "{what} : une image sans la cible ({trace:?})");
        let moved = trace.windows(2).any(|w| (w[0].unwrap() - w[1].unwrap()).abs() > 0.5);
        assert!(!moved, "{what} : la vue a bougé après la première image ({trace:?})");
    };
    // Une occurrence, au tiers de la vue.
    reader.update(cx, |r, cx| {
        r.jump_trace.clear();
        r.aim(leaf, Some(start), 1. / 3.);
        cx.notify();
    });
    cx.run_until_parked();
    first_frame(cx, "occurrence");
    let (y, view) = reader.read_with(cx, |r, _| {
        let l = r.layouts[leaf].as_ref().expect("dessinée");
        (l.position_for_index(start).unwrap().y, r.scroll.bounds())
    });
    assert!((y - view.top() - view.size.height / 3.).abs() <= px(1.), "occurrence à {:?}", y - view.top());
    // Une occurrence en tête d'un court paragraphe, sous des images
    // surestimées : l'ancrage doit la laisser sous sa place.
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    let short = reader
        .read_with(cx, |r, _| (0..r.doc.leaves.len()).find(|&l| r.doc.text(l).content == "Une gazelle.").unwrap());
    reader.update(cx, |r, cx| {
        r.jump_trace.clear();
        r.aim(short, Some(4), 1. / 3.);
        cx.notify();
    });
    cx.run_until_parked();
    first_frame(cx, "occurrence sous des images");
    // Un titre, en haut de la vue, depuis le début du document.
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    let heading = reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == "but").unwrap().leaf);
    reader.update(cx, |r, cx| {
        r.jump_trace.clear();
        r.go_to(heading, cx);
    });
    cx.run_until_parked();
    first_frame(cx, "titre");
    assert!(heading_offset(&reader, cx, "but").abs() <= px(1.), "titre à {:?}", heading_offset(&reader, cx, "but"));
}

// C107 — Maj+→, Maj+← font défiler le tableau large sous le pointeur, sinon
// le premier en vue, d'un tiers de sa largeur, bornés ; hors de la vue, rien.
#[gpui::test]
fn c107_shift_arrows_scroll_a_wide_table(cx: &mut TestAppContext) {
    let long = |i: usize| format!("`{}{i}`", "Identifiant".repeat(6));
    let wide =
        |n: usize| format!("| a | b | c |\n|---|---|---|\n| {} | {} | {} |\n\n", long(n), long(n + 1), long(n + 2));
    let para = "Un paragraphe de texte.\n\n";
    let md = format!("{}{}{}{}", wide(1), para.repeat(6), wide(4), para.repeat(200));
    let (reader, cx) = open_doc(cx, &md);
    let tables = reader.read_with(cx, |r, _| {
        let mut t: Vec<(usize, usize)> =
            r.ids.iter().filter(|((k, _), _)| *k == "table").map(|((_, leaf), id)| (*leaf, *id)).collect();
        t.sort();
        t.into_iter().map(|(_, id)| r.table_scrolls.borrow().get(&id).cloned().expect("défilement")).collect::<Vec<_>>()
    });
    let x = |i: usize| -f32::from(tables[i].offset().x);
    let (step, max) = (f32::from(tables[1].bounds().size.width) / 3., f32::from(tables[1].max_offset().width));
    assert!(max > step, "témoin : le tableau dépasse de plus d'un pas ({max} pour {step})");
    let page = reader.read_with(cx, |r, _| r.scroll.offset().y);
    // Le pointeur sur le second : lui seul bouge, d'un tiers.
    cx.simulate_mouse_move(tables[1].bounds().center(), None, Modifiers::none());
    cx.simulate_keystrokes("shift-right");
    assert!((x(1) - step).abs() <= 0.5 && x(0) == 0., "sous le pointeur : {} et {}, attendu {step}", x(0), x(1));
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), page, "la page a bougé");
    // Borné aux bouts.
    cx.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right shift-right");
    assert!((x(1) - max).abs() <= 0.5, "au bout : {}, attendu {max}", x(1));
    cx.simulate_keystrokes("shift-left shift-left shift-left shift-left shift-left shift-left shift-left");
    assert_eq!(x(1), 0., "au début");
    // Le pointeur sur du texte : le premier tableau en vue.
    let text = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds().center());
    cx.simulate_mouse_move(text, None, Modifiers::none());
    cx.simulate_keystrokes("shift-right");
    assert!((x(0) - step).abs() <= 0.5 && x(1) == 0., "premier en vue : {} et {}", x(0), x(1));
    // Le premier sorti par le haut : le second devient le premier en vue.
    let below = reader.read_with(cx, |r, _| f32::from(tables[0].bounds().bottom() - r.scroll.bounds().top()) + 40.);
    reader.update(cx, |r, cx| {
        r.scroll_to(below);
        cx.notify();
    });
    cx.run_until_parked();
    let text = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds().center());
    cx.simulate_mouse_move(text, None, Modifiers::none());
    cx.simulate_keystrokes("shift-right");
    assert!((x(0) - step).abs() <= 0.5 && (x(1) - step).abs() <= 0.5, "hors de la vue : {} et {}", x(0), x(1));
}

// C108 — sans fichier, l'accueil et son logo ; Ctrl+O demande un fichier ;
// le choix s'ouvre comme un dépôt, l'annulation ne change rien, une erreur
// se dit.
#[gpui::test]
fn c108_welcome_and_open_file(cx: &mut TestAppContext) {
    let dir = scratch("accueil");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("choisi.md"), "# Choisi\n\nTexte.").unwrap();
    std::fs::write(dir.join("notes.txt"), "# Texte\n").unwrap();
    let (reader, cx) = open_doc(cx, "");
    reader.update(cx, |r, cx| {
        r.welcome = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("welcome-logo").is_some(), "accueil sans logo");
    cx.simulate_keystrokes("ctrl-o");
    assert_eq!(reader.read_with(cx, |r, _| r.prompted), 1, "Ctrl+O n'a rien demandé");
    let state = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| (r.welcome, r.said.len()));
    let answer = |cx: &mut VisualTestContext, a: Result<Option<Vec<std::path::PathBuf>>, String>| {
        reader.update_in(cx, |r, window, cx| r.chosen(a, window, cx));
        cx.run_until_parked();
    };
    // Annulé : rien ne change, rien ne se dit.
    answer(cx, Ok(None));
    assert_eq!(state(cx), (true, 0), "annulation");
    // Le sélecteur en erreur : l'accueil reste, l'erreur se dit.
    answer(cx, Err("portail absent".into()));
    assert_eq!(state(cx), (true, 1), "erreur du sélecteur");
    // Un fichier qui n'est pas du Markdown : refusé, et dit.
    answer(cx, Ok(Some(vec![dir.join("notes.txt")])));
    assert_eq!(state(cx), (true, 2), "fichier refusé");
    // Un Markdown : il remplace l'accueil, sans retour vers lui.
    answer(cx, Ok(Some(vec![dir.join("choisi.md")])));
    assert!(!reader.read_with(cx, |r, _| r.welcome), "accueil resté");
    assert_eq!(first_leaf(&reader, cx), "Choisi");
    assert!(reader.read_with(cx, |r, _| r.back.is_empty()), "l'accueil est dans l'historique");
}

// C109 — un message s'affiche en bandeau, 4 s après le dernier ; un
// nouveau le remplace et relance le délai.
#[gpui::test]
fn c109_messages_show_in_a_banner(cx: &mut TestAppContext) {
    let dir = scratch("bandeau");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "texte").unwrap();
    let (reader, cx) = open_doc(cx, "# Titre");
    let notice = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.notice.clone());
    let drop = |cx: &mut VisualTestContext, path: std::path::PathBuf| {
        reader.update_in(cx, |r, window, cx| r.drop_files(vec![path], window, cx));
        cx.run_until_parked();
    };
    assert_eq!(notice(cx), None, "témoin : rien à dire à l'ouverture");
    drop(cx, dir.join("notes.txt"));
    assert!(notice(cx).is_some_and(|m| m.contains("aucun fichier Markdown")), "refus non affiché : {:?}", notice(cx));
    assert!(cx.debug_bounds("notice").is_some(), "bandeau non dessiné");
    // 3 s plus tard, un autre message : il remplace le premier et relance
    // le délai.
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    drop(cx, dir.join("absent.md"));
    assert!(notice(cx).is_some_and(|m| m.contains("absent.md")), "second message : {:?}", notice(cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    assert!(notice(cx).is_some(), "le premier délai a effacé le second message");
    cx.executor().advance_clock(std::time::Duration::from_millis(1100));
    cx.run_until_parked();
    assert_eq!(notice(cx), None, "bandeau resté après 4 s");
}

// C110 — au rechargement, la vue va à la modification hors de vue, au
// tiers, d'un saut ; elle reste pour une modification en vue, dispersée,
// dans un front matter caché, ou suivi coupé.
#[gpui::test]
fn c110_reload_follows_the_edit(cx: &mut TestAppContext) {
    let fm = "---\ntitre: x\n---\n\n";
    let body = |changed: &[usize], tag: &str| -> String {
        (0..80)
            .map(|i| {
                if changed.contains(&i) {
                    format!("Paragraphe {i} {tag}.\n\n")
                } else {
                    format!("Paragraphe {i}, un texte assez long pour tenir une ligne entière.\n\n")
                }
            })
            .collect()
    };
    let (reader, cx) = open_doc(cx, &format!("{fm}{}", body(&[], "")));
    cx.simulate_keystrokes("ctrl-m");
    let reload = |cx: &mut VisualTestContext, md: String| {
        reader.update(cx, |r, cx| {
            r.jump_trace.clear();
            r.reload_doc(Ok(maud_doc::parse(&md)), cx);
        });
        cx.run_until_parked();
    };
    let leaf_of = |cx: &mut VisualTestContext, start: &str| {
        reader
            .read_with(cx, |r, _| (0..r.doc.leaves.len()).find(|&l| r.doc.text(l).content.starts_with(start)).unwrap())
    };
    let offset = |cx: &mut VisualTestContext| f32::from(reader.read_with(cx, |r, _| r.scroll.offset().y));
    let view = reader.read_with(cx, |r, _| f32::from(r.scroll.bounds().size.height));
    // Hors de vue : la vue y va, au tiers, dès la première image.
    reload(cx, format!("{fm}{}", body(&[60], "modifié")));
    let edited = leaf_of(cx, "Paragraphe 60 modifié");
    assert!(reader.read_with(cx, |r, _| r.layouts[edited].is_some()), "modification hors de la vue");
    assert!(
        (f32::from(top_in_view(&reader, cx, edited)) - view / 3.).abs() <= 1.,
        "pas au tiers : {:?}",
        top_in_view(&reader, cx, edited)
    );
    assert!(
        matches!(reader.read_with(cx, |r, _| r.jump_trace.first().copied()), Some(Some(_))),
        "première image sans la modification"
    );
    // En vue : rien ne bouge.
    let here = offset(cx);
    reload(cx, format!("{fm}{}", body(&[60, 61], "modifié")));
    assert!((offset(cx) - here).abs() <= 1., "modification en vue : la vue a bougé");
    // Dispersées : rien ne bouge.
    reload(cx, format!("{fm}{}", body(&[5, 20], "loin")));
    assert!((offset(cx) - here).abs() <= 1., "modifications dispersées : la vue a bougé");
    // Front matter caché modifié : rien ne bouge.
    reload(cx, format!("---\ntitre: y\n---\n\n{}", body(&[5, 20], "loin")));
    assert!((offset(cx) - here).abs() <= 1., "front matter caché : la vue a bougé");
    // Suivi coupé : rien ne bouge.
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    reload(
        cx,
        format!("---\ntitre: y\n---\n\n{}", body(&[5, 20], "loin").replace("Paragraphe 5 loin", "Paragraphe 5 coupé")),
    );
    assert!((offset(cx) - here).abs() <= 1., "suivi coupé : la vue a bougé");
}

// C111 — joué, un scénario passe par les raccourcis du clavier, et
// `remplace` écrit le fichier ouvert, qui se recharge.
#[gpui::test]
fn c111_demo_plays_keys_and_edits(cx: &mut TestAppContext) {
    let dir = scratch("demo");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.md");
    std::fs::write(&path, "# Titre\n\nAvant.").unwrap();
    let (reader, cx) = open_doc(cx, "# Titre\n\nAvant.");
    reader.update(cx, |r, cx| r.watch_doc(path.clone(), cx));
    let steps = crate::demo::parse("touches ctrl-t\npause 100\ntouches ctrl-b\nremplace Avant. => Après.").unwrap();
    reader.update_in(cx, |r, window, cx| r.play(steps, window, cx));
    cx.run_until_parked();
    assert!(reader.read_with(cx, |r, _| r.toc), "Ctrl+T non joué");
    assert!(!reader.read_with(cx, |r, _| r.status), "témoin : la pause n'est pas écoulée");
    cx.executor().advance_clock(std::time::Duration::from_millis(100));
    cx.run_until_parked();
    assert!(reader.read_with(cx, |r, _| r.status), "Ctrl+B non joué après la pause");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Titre\n\nAprès.", "remplacement non écrit");
    assert!(
        wait_until(cx, &reader, |r| r.doc.leaves.iter().any(|l| l.text.content == "Après.")).is_some(),
        "fichier non rechargé"
    );
}

// C112 — un document installé remplace d'un coup l'état qui dépend de lui :
// juste après un rechargement plus long, avant toute image, Entrée dans la
// recherche va à l'occurrence ; « Copié » tombe.
#[gpui::test]
fn c112_install_replaces_everything_at_once(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Un mot.\n\n```\ncode\n```");
    reader.update(cx, |r, cx| r.copy_code(1, cx));
    assert!(reader.read_with(cx, |r, _| r.copied.is_some()), "témoin : Copié");
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("mot");
    let longer: String = (0..200).map(|i| format!("Paragraphe {i}.\n\n")).collect::<String>() + "Le dernier mot.";
    // Rechargement et saut dans le même tour, sans image entre les deux.
    reader.update(cx, |r, cx| {
        r.reload_doc(Ok(maud_doc::parse(&longer)), cx);
        assert!(r.copied.is_none(), "« Copié » gardé au rechargement");
        let found = r.search.as_ref().map(|s| s.found.len());
        assert_eq!(found, Some(1), "témoin : une occurrence, à la fin du nouveau document");
        r.search.as_mut().unwrap().current = 0;
        r.reveal();
    });
    cx.run_until_parked();
    let last = reader.read_with(cx, |r, _| r.doc.leaves.len() - 1);
    assert!(
        reader.read_with(cx, |r, _| r.layouts[last].is_some()),
        "l'occurrence du nouveau document n'est pas montrée"
    );
}

// C113 — la vue se tient par le bloc en haut d'elle : le titre qui le
// précède est loin au-dessus, les blocs entre eux sont mesurés (lignes
// forcées, que l'estimation sous-compte) ; une sauvegarde ailleurs le garde
// en haut au pixel près, un pas de zoom à la même part de sa hauteur.
#[gpui::test]
fn c113_view_holds_by_its_top_block(cx: &mut TestAppContext) {
    let para: String = (0..8).map(|i| format!("ligne {i}\\\n")).collect::<String>() + "fin.";
    let body: String = (0..60).map(|i| format!("Paragraphe {i}.\\\n{para}\n\n")).collect();
    let md = format!("# Seul titre\n\n{body}Dernier.");
    let (reader, cx) = open_doc(cx, &md);
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    for _ in 0..12 {
        cx.simulate_keystrokes("pagedown");
        cx.run_until_parked();
    }
    // À mi-bloc, pas à un bord : le décalage dans le bloc compte.
    reader.update(cx, |r, cx| r.scroll_by(37., cx));
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| {
            let t = r.scroll.list.logical_scroll_top();
            (t.item_ix, f32::from(t.offset_in_item))
        })
    };
    let (ix, off) = top(cx);
    assert!(ix > 20 && off > 1., "témoin : vue loin dans le document, à mi-bloc ({ix}, {off})");
    // Sauvegarde : un mot changé à la fin.
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&md.replace("Dernier.", "Dernier mot."))), cx));
    cx.run_until_parked();
    let (ix2, off2) = top(cx);
    assert!(ix2 == ix && (off2 - off).abs() <= 1., "rechargement : ({ix}, {off}) devenu ({ix2}, {off2})");
    // Zoom : même bloc, même part de sa hauteur.
    let part = reader.read_with(cx, |r, _| off / r.scroll.block_height(ix));
    cx.simulate_keystrokes("ctrl-=");
    cx.executor().advance_clock(super::ZOOM_SETTLE);
    cx.run_until_parked();
    let (ix3, off3) = top(cx);
    let want = reader.read_with(cx, |r, _| part * r.scroll.block_height(ix));
    assert!(ix3 == ix && (off3 - want).abs() <= 1., "zoom : ({ix}, part {part}) devenu ({ix3}, {off3}), voulu {want}");
}

// C114 — seul le dernier chargement demandé s'applique : deux Alt+← avant
// tout retour reculent d'un document, et le précédent reste derrière. Une
// relecture d'un fichier quitté ne change rien.
#[gpui::test]
fn c114_loads_apply_only_to_their_request(cx: &mut TestAppContext) {
    let dir = scratch("c114");
    let file = |name: &str| {
        let p = dir.join(name);
        std::fs::write(&p, format!("{name} ici.")).unwrap();
        p
    };
    let (a, b, c) = (file("a.md"), file("b.md"), file("c.md"));
    let (reader, cx) = open_doc(cx, "c.md ici.");
    reader.update(cx, |r, cx| {
        r.watch_doc(c.clone(), cx);
        let mark = r.mark();
        r.back = vec![Place { path: a.clone(), mark: mark.clone() }, Place { path: b.clone(), mark }];
    });
    reader.update_in(cx, |r, window, cx| {
        r.step(Step::Back, window, cx);
        r.step(Step::Back, window, cx);
    });
    cx.run_until_parked();
    let paths = |list: &Vec<Place>| list.iter().map(|p| p.path.clone()).collect::<Vec<_>>();
    let (shown, back, forward) = reader.read_with(cx, |r, _| (r.path.clone(), paths(&r.back), paths(&r.forward)));
    assert_eq!(shown, Some(b.clone()), "témoin : b.md affiché");
    assert_eq!((back, forward), (vec![a.clone()], vec![c.clone()]), "historique corrompu par deux pas en vol");
    // Une relecture de c.md, quitté, arrive en retard.
    reader.update(cx, |r, cx| r.reload_at((c.clone(), Ok(maud_doc::parse("Ancien contenu."))), cx));
    assert!(first_leaf(&reader, cx).starts_with("b.md"), "la relecture d'un fichier quitté a remplacé l'affiché");
    // Témoin : celle de b.md s'applique.
    reader.update(cx, |r, cx| r.reload_at((b.clone(), Ok(maud_doc::parse("Nouveau b."))), cx));
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Nouveau b"), "témoin : la relecture du fichier affiché s'applique");
}

// C12 — une configuration relue à chaud dit ses clés inconnues.
#[gpui::test]
fn c12_hot_reload_says_unknown_keys(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Texte.");
    reader.update(cx, |r, cx| r.reload(parse_config("[code]\nline_numbrs = true\n"), cx));
    let said = reader.read_with(cx, |r, _| r.said.clone());
    assert!(said.iter().any(|m| m.contains("code.line_numbrs")), "clé inconnue tue : {said:?}");
}

// C47 — sans dossier de configuration, rien à suivre et rien à dire ;
// témoin : un échec dans un dossier qui existe se dit.
#[gpui::test]
fn c47_absent_config_dir_is_silent(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Texte.");
    let dir = scratch("c47-absent");
    let absent = dir.join("absent/maud/config.toml");
    reader.update(cx, |r, cx| r.watch_config(absent.clone(), cx));
    assert_eq!(reader.read_with(cx, |r, _| r.said.clone()), Vec::<String>::new(), "dossier absent signalé");
    assert_eq!(super::config_watch_failure(&absent, &"x"), None, "dossier absent signalé");
    let said = super::config_watch_failure(&dir.join("config.toml"), &"trop de surveillances");
    assert!(
        said.is_some_and(|m| m.contains("impossible : trop de surveillances")),
        "témoin : échec dans un dossier existant tu"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// C83 — un document qui tient dans la fenêtre est lu en entier : 100 %.
#[gpui::test]
fn c83_short_document_reads_100(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "# Court\n\nUne ligne.");
    cx.simulate_keystrokes("ctrl-b");
    cx.run_until_parked();
    let left = reader.read_with(cx, |r, _| r.status_texts().0);
    assert!(left.ends_with("100 %"), "document court : {left}");
}

// C116, C117 — une configuration relue qui demande l'anglais : la barre de
// statut et les messages parlent anglais, sans redémarrer ; revenue au
// français, tout revient.
#[gpui::test]
fn c116_c117_english_on_reload(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "# Titre\n\nTrois mots ici.");
    cx.simulate_keystrokes("ctrl-b");
    cx.run_until_parked();
    let texts = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.status_texts());
    let (left, right) = texts(cx);
    assert!(left.ends_with("100 %") && right.contains("mots"), "témoin : barre en français ({left} | {right})");
    let dropped = |cx: &mut VisualTestContext| {
        reader.update_in(cx, |r, window, cx| r.drop_files(vec!["/nulle/part.txt".into()], window, cx));
        cx.run_until_parked();
        reader.read_with(cx, |r, _| r.said.last().cloned().unwrap_or_default())
    };
    reader.update(cx, |r, cx| r.reload(parse_config("language = \"en\"\n"), cx));
    cx.run_until_parked();
    let (left, right) = texts(cx);
    assert!(left.ends_with("100%") && right.contains("words"), "barre restée en français : {left} | {right}");
    let said = dropped(cx);
    assert!(said.starts_with("none of the 1 dropped files"), "message resté en français : {said}");
    reader.update(cx, |r, cx| r.reload(parse_config("language = \"fr\"\n"), cx));
    cx.run_until_parked();
    let (left, right) = texts(cx);
    maud_doc::lang::set_local(None);
    assert!(left.ends_with("100 %") && right.contains("mots"), "retour au français manqué : {left} | {right}");
    assert!(dropped(cx).starts_with("aucun fichier Markdown"), "message de retour au français");
}
