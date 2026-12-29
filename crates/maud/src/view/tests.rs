//! C28, C31 — selection in a real GPUI window, without a screen.
//!
//! Mouse points are computed on the text as actually laid out
//! (`position_for_index`), never in hard-coded pixels.

use gpui::{
    Bounds, ClipboardItem, Entity, FontWeight, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, VisualTestContext, point, px, rgb,
};
use maud_doc::Style;

use super::laid::Kind;
use super::{Place, Reader, Step, alert_label, alt_label, bind_keys, is_external, line_numbers, marker, run, runs};
use crate::config::{self, Config};
use crate::look::{DARK, FontPicker, LIGHT, Look, READING_DARK, READING_LIGHT};
use maud_doc::AlertKind;
use maud_doc::syntax::Token;

/// All requested fonts exist: the look keeps the configuration's families.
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

/// Lets tasks finish, then the delay that shows the ready images
/// (C96).
fn show_pictures(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(super::PICTURES_SETTLE);
    cx.run_until_parked();
}

/// A multiple click (double, triple) at point `p`, optionally followed by a
/// movement with the button held before release.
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

/// The right edge of the block's last line, and the bottom of the block.
fn block_end(reader: &Entity<Reader>, cx: &mut VisualTestContext, block: usize) -> (Pixels, Pixels) {
    reader.read_with(cx, |r, _| {
        let l = r.layouts[block].as_ref().expect("feuille dessinée");
        let end = l.position_for_index(l.len()).expect("fin du bloc");
        (end.x, l.bounds().bottom())
    })
}

/// The vertical middle of byte `offset` of block `block`, one pixel to the right
/// of its left edge: over that character.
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

// C31 — drag from one block to another, then Ctrl+C.
#[gpui::test]
fn c31_drag_across_blocks_then_copy(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    // From the "t" of "Titre" (byte 2) up to before "ici" (block 2, byte 4).
    let from = at(&reader, cx, 0, 2);
    let to = at(&reader, cx, 2, 4);
    drag(cx, from, to);
    let expected = "tre\n\nUn deux trois.\n\nFin ";
    assert_eq!(primary(cx).as_deref(), Some(expected));
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some(expected));
}

// C31 — Ctrl+A then Ctrl+C copies the whole document.
#[gpui::test]
fn c31_select_all_then_copy(cx: &mut TestAppContext) {
    let (_reader, cx) = open(cx);
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("Titre\n\nUn deux trois.\n\nFin ici."));
}

// C28 — with no selection, Ctrl+C writes nothing; control: a double-clicked word is copied.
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

// C31 — Ctrl+A fills the primary selection; a single click leaves it untouched.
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

// C29 — triple click: the block.
#[gpui::test]
fn c29_triple_click_selects_the_block(cx: &mut TestAppContext) {
    let (reader, cx) = open(cx);
    let p = at(&reader, cx, 1, 4);
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("Un deux trois."));
}

// C32 — drag released right of a line, below the last block, in a gap.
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

// C33 — a drag that leaves the window continues, and ends outside.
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

// C34 — after a double click, a jitter keeps the word; without a button, nothing.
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

// C34 — each guard alone: release lost then hover without a button;
// release received then movement still reported as "left button".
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

// Empty document: no gesture crashes, nothing is copied.
#[gpui::test]
fn empty_document_survives_every_gesture(cx: &mut TestAppContext) {
    let (_reader, cx) = open_doc(cx, "");
    multi_click(cx, point(px(100.), px(100.)), 2, None);
    multi_click(cx, point(px(100.), px(100.)), 3, None);
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(clipboard(cx), None);
}

// C30 — a marked byte is painted in the selection color.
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

// C37 — a triple click in the 2nd cell selects that cell.
#[gpui::test]
fn c37_click_in_second_cell_lands_in_it(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "| un | deux |\n|---|---|\n| trois | quatre |");
    // Leaves: un, deux, trois, quatre.
    let p = at(&reader, cx, 3, 1);
    multi_click(cx, p, 3, None);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("quatre"));
}

// All blocks are drawn in a real window, and Ctrl+A copies everything.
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

/// The middle of the first character of link `label` in leaf `leaf`.
fn on_text(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize, label: &str) -> Point<Pixels> {
    let offset = reader.read_with(cx, |r, _| r.doc.text(leaf).content.find(label).expect("texte présent"));
    at(reader, cx, leaf, offset + 1)
}

const LINKS: &str = "Voir [le site](https://x.org), [écrire](mailto:a@b.c) ou [plus bas](#suite).";

// C38 — a single click opens an external link.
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

// C38 — the press alone opens nothing; a drag started on a link selects;
// an internal link does not go out.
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

// C41 — every leaf of every block type is drawn and clickable.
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

// C37 — below the text of a short cell, the short cell.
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

// C38 — a click next to a link's text opens nothing.
#[gpui::test]
fn c38_click_beside_a_link_opens_nothing(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "[site](https://x.org) fin");
    let p = at(&reader, cx, 0, 0);
    cx.simulate_click(point(p.x - px(30.), p.y), Modifiers::none());
    assert_eq!(cx.opened_url(), None);
}

// C38 refusal — only http(s) and mailto go out; control: https.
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
    // C120 — callout titles follow the language.
    let labels = || {
        [AlertKind::Note, AlertKind::Tip, AlertKind::Important, AlertKind::Warning, AlertKind::Caution].map(alert_label)
    };
    assert_eq!(labels(), ["Remarque", "Astuce", "Important", "Attention", "Prudence"]);
    maud_doc::lang::set_local(Some(maud_doc::lang::Lang::En));
    let english = labels();
    maud_doc::lang::set_local(None);
    assert_eq!(english, ["Note", "Tip", "Important", "Warning", "Caution"]);
}

/// C10 — the drawn text of each leaf is the model's, byte for byte.
fn assert_drawn_is_model(reader: &Entity<Reader>, cx: &mut VisualTestContext) {
    reader.read_with(cx, |r, _| {
        for (i, l) in r.layouts.iter().enumerate() {
            let drawn = l.as_ref().expect("feuille dessinée").text();
            assert!(drawn == r.doc.text(i).content, "feuille {i} : le texte dessiné diffère du modèle");
        }
    });
}

const TABS: &str = "```rust\n\tlet x = 1;\n\tif x {}\n```\n\nfin";

// C10 — tabs: drawn as they are, a selection after a
// tab copies exactly its bytes.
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

// C42 — a line that is too long does not wrap.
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

// C43 — line numbers: outside the text, outside the copy, the code shifted.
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

// C8 — the view gives the token its color, taken from the palette; a link keeps its own.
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

// C8 — each category has its color; an addition and a removal are told apart.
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

// C42 — a horizontal wheel over a block that overflows scrolls it.
#[gpui::test]
fn c42_overflowing_block_scrolls(cx: &mut TestAppContext) {
    let long = "mot_".repeat(120);
    let (reader, cx) = open_doc(cx, &format!("```\n{long}\n```"));
    let left = |reader: &Entity<Reader>, cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds().left())
    };
    let before = left(&reader, cx);
    let p = at(&reader, cx, 0, 0);
    // The wheel goes to the hovered element: the mouse must be over the block.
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

// C46 — the projection covers the text, code font on code, block font
// elsewhere, selection split at the right place.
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

// C46 — `ligatures = false` turns off ligatures in code, and only in code.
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

// C45 — an appearance change redraws in `auto`, not in a forced mode.
// (gpui's test context does not simulate the system event: we
// call what the observer calls; its wiring is checked on the host.)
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

/// The height of a line and the drawn width of paragraph `leaf`.
fn line_and_width(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> (Pixels, Pixels) {
    reader.read_with(cx, |r, _| {
        let l = r.layouts[leaf].as_ref().expect("feuille dessinée");
        (l.line_height(), l.bounds().size.width)
    })
}

// C47 — applied to the open window, a configuration changes its rendering;
// invalid, it leaves the current look.
#[gpui::test]
fn c47_reload_applies_to_the_open_window(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Un paragraphe.\n\n```\nx\n```");
    let (line_before, _) = line_and_width(&reader, cx, 0);
    // The code indent relative to the paragraph: the column, for its part, moves
    // with the body size.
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

// C48 — the column width is counted in characters; the line spacing is adjustable.
#[gpui::test]
fn c48_max_width_counts_characters_and_line_height_applies(cx: &mut TestAppContext) {
    let long = "mot ".repeat(200);
    let (reader, cx) = open_doc(cx, &long);
    reader.update(cx, |r, cx| r.reload(parse_config("[layout]\nmax_width = 40\nline_height = 1.8"), cx));
    cx.run_until_parked();
    let (line, narrow) = line_and_width(&reader, cx, 0);
    assert_eq!(line, px(16. * 1.8));
    // The value itself: 40 characters of the body font, not 40 of just anything.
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

/// The painted ranges of leaf `leaf` in the last frame.
fn drawn(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> Vec<gpui::TextRun> {
    reader.read_with(cx, |r, _| r.drawn[leaf].clone().expect("feuille peinte"))
}

// C45 — an appearance change redraws: the painted ranges take the dark ink.
#[gpui::test]
fn c45_appearance_change_redraws(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    assert_eq!(drawn(&reader, cx, 1)[0].color, rgb(LIGHT.ink).into());
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    assert_eq!(drawn(&reader, cx, 1)[0].color, rgb(DARK.ink).into(), "la fenêtre n'a pas été redessinée");
}

// C45 — appearance and configuration survive each other.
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

// C46 — in the window: heading in the headings' family and weight, paragraph in
// the body family, ink from the palette.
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

// C12 refusal E — `nan` live: the window holds, the size reverts to its default,
// the rest applies.
#[gpui::test]
fn c12_non_finite_size_on_reload_does_not_crash(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = nan\n[code]\nline_numbers = true"), cx));
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| (r.look.body_size, r.look.line_numbers)), (16., true));
    assert_eq!(line_and_width(&reader, cx, 1).0, px(16. * 1.6));
}

// C48 — at a size other than 16, the column follows the body character width;
// `code.size` sets the code line height.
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

// C47 E — end to end: writing the file changes the window, twice.
#[gpui::test]
fn c47_writing_the_file_changes_the_open_window(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("maud-follow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    let (reader, cx) = open_doc(cx, DOC);
    reader.update(cx, |r, cx| r.watch_config(path.clone(), cx));
    // The signal comes from a real notify thread; the 50 ms wait, from the simulated clock.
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

/// A fresh directory for a test on the real file system.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("maud-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes `text` to `path` like vim does: a sibling file renamed over it.
fn write_atomically(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("swp");
    std::fs::write(&tmp, text).unwrap();
    std::fs::rename(&tmp, path).unwrap();
}

/// The text of leaf 0: a heading, in these tests.
fn first_leaf(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> String {
    reader.read_with(cx, |r, _| r.doc.leaves.first().map(|l| l.text.content.clone()).unwrap_or_default())
}

/// Waits, in real time, until `ok` holds; returns the elapsed time. The signal
/// comes from a real notify thread, the 50 ms wait from the simulated clock.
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

// C14 E — a write by rename, through a symlink, changes the window in
// under 300 ms; a second one too; the painted text is the new one.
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
    // The debounce wait runs on the simulated clock: it is counted separately.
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

// C14 — an unreadable document keeps the displayed content; recreated, it comes back.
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

/// A long document: `n` sections, each a heading and ten paragraphs.
fn sections(n: usize, prefix: &str) -> String {
    (0..n)
        .map(|i| format!("## Section {i}\n\n{}", "Un paragraphe de texte.\n\n".repeat(10)))
        .fold(prefix.to_owned(), |a, s| a + &s)
}

/// The distance from the top of the view to heading `anchor`.
fn heading_offset(reader: &Entity<Reader>, cx: &mut VisualTestContext, anchor: &str) -> Pixels {
    let leaf = reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == anchor).expect("titre").leaf);
    top_in_view(reader, cx, leaf)
}

// C15 E — a paragraph inserted above: the heading at the top of the view keeps its offset.
#[gpui::test]
fn c15_reload_keeps_the_heading_at_the_top(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    // Holding on the section (C15), without change tracking (C110).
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

// C49 — after reload: empty selection, drag forgotten, a click before
// the next frame on a leaf that is gone does not crash.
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

// C50 — a scrolled code block keeps its scrolling when a paragraph
// is inserted above (its leaf number changes).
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

// C50 — likewise for a table that is too wide.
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

/// Scrolls the view so that heading `anchor` is 40 px above its top.
fn scroll_above(reader: &Entity<Reader>, cx: &mut VisualTestContext, anchor: &str) -> Pixels {
    // Twice: never drawn, the heading at first has only an estimated
    // position, exact once drawn.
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

// C15 E — an edit below the view's heading does not move it.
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

// C15 E — an empty intermediate state, then the full document: the view holds.
#[gpui::test]
fn c15_empty_intermediate_state_keeps_the_mark(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Holding on the section (C15), without change tracking (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let before = scroll_above(&reader, cx, "section-5");
    reload(&reader, cx, "");
    reload(&reader, cx, &md);
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "position perdue : {before:?} → {after:?}");
}

// C15 E — two reloads before a frame: the earlier mark applies.
#[gpui::test]
fn c15_two_reloads_before_a_frame_keep_the_mark(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Holding on the section (C15), without change tracking (C110).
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

// C15 E — content that changes size after the reload (here, the font
// reread): the view stays at the heading.
#[gpui::test]
fn c15_later_resize_keeps_the_heading(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Holding on the section (C15), without change tracking (C110).
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    let before = scroll_above(&reader, cx, "section-5");
    reload(&reader, cx, &format!("Avant.\n\n{md}"));
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = 24"), cx));
    cx.run_until_parked();
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "titre déplacé : {before:?} → {after:?}");
}

// C15 E — the user scrolls: the view is theirs, the mark does not bring it back.
#[gpui::test]
fn c15_user_scroll_drops_the_mark(cx: &mut TestAppContext) {
    let md = sections(20, "");
    let (reader, cx) = open_doc(cx, &md);
    // Holding on the section (C15), without change tracking (C110).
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
    // The layout then changes: a leftover mark would bring the view back to the heading.
    reader.update(cx, |r, cx| r.reload(parse_config("[fonts.body]\nsize = 24"), cx));
    cx.run_until_parked();
    let resized = heading_offset(&reader, cx, "section-5");
    assert!((resized - before).abs() > px(50.), "la marque a repris la vue après le défilement : {resized:?}");
}

// C49 — a drag resumed after the reload selects nothing.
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

// C49 — a link pressed before the reload does not open on release.
#[gpui::test]
fn c49_link_pressed_before_a_reload_does_not_open(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, LINKS);
    let p = at(&reader, cx, 0, 6);
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
    reload(&reader, cx, "Plus de lien ici, rien que du texte.");
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
    assert_eq!(cx.opened_url(), None);
}

// C49 — an identical document changes nothing: the selection stays.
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

/// Scrolls leaf `leaf` 200 px to the right, mouse over it.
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

// C50 — a code block inserted above does not take another one's scrolling.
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

// C50 — two identical blocks each scroll on their own.
#[gpui::test]
fn c50_identical_blocks_scroll_apart(cx: &mut TestAppContext) {
    let block = format!("```\n{}\n```\n\n", "x_".repeat(120));
    let (reader, cx) = open_doc(cx, &format!("{block}{block}"));
    let start = left_of(&reader, cx, 1);
    scroll_right(&reader, cx, 0);
    assert!(left_of(&reader, cx, 0) < start - px(100.), "défilement préparatoire raté");
    assert!((left_of(&reader, cx, 1) - start).abs() < px(1.), "le jumeau a défilé aussi");
}

// C50 — a narrow table keeps the column width.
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

/// The leaf of the first diagram.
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

// C51 — the first frame shows the source; the diagram replaces it once ready.
#[gpui::test]
fn c51_source_first_then_the_diagram(cx: &mut TestAppContext) {
    use gpui::AppContext as _;
    cx.update(bind_keys);
    let doc = maud_doc::parse(&format!("Avant.\n\n```mermaid\n{FLOW}\n```\n\nAprès."));
    let leaf = 1;
    // Opened without waiting for tasks: the first frame, as is.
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

// C51 — a reload that keeps the diagram does not redo it; modified, it
// is redone; removed, it leaves the cache.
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

// C17 E — an invalid diagram: its source drawn, the engine's error, the
// rest of the document intact.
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

// C18 E — an appearance change renders the diagram again in the other palette.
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

/// A plain PNG image of `w` × `h` pixels.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// The image size gpui keeps for `path`, once loaded.
fn cached_size(cx: &mut VisualTestContext, path: &std::path::Path) -> Option<(i32, i32)> {
    let resource = gpui::Resource::Path(path.into());
    cx.update(|window, cx| {
        let image = window.get_asset::<gpui::ImgResourceLoader>(&resource, cx)?.ok()?;
        let size = image.size(0);
        Some((size.width.0, size.height.0))
    })
}

// C53 — on reload, an image modified on disk is reread, even when the
// document is the same.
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

/// The displayed size of the ready diagram (logical width, height).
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

// C52 E — a diagram wider than the column keeps its size and scrolls;
// a narrow diagram, at its size too, without empty bands.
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
    // The logical width does not depend on the test window's scale of 2.
    let svg_width = {
        let look = reader.read_with(cx, |r, _| crate::pictures::look(&r.look));
        maud_doc::diagram::rasterize(&maud_doc::diagram::svg(FLOW, &look).unwrap(), 1.).unwrap().width
    };
    assert!((f32::from(width) - svg_width as f32).abs() <= 1., "largeur {width:?} pour un SVG de {svg_width} px");
}

// C53 — an image in a blockquote, rewritten with an old date, is reread.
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

// C54 — each column takes the width of its longest cell, capped;
// aligned from one row to the next; a cell that is too long wraps and grows
// its row, without overlapping the next one.
#[gpui::test]
fn c54_columns_fit_their_content(cx: &mut TestAppContext) {
    // Some headers longer than their neighbours, as with a real font.
    let head: Vec<String> =
        (1..=8).map(|i| if i % 3 == 0 { format!("Colonne {i}{i}") } else { format!("Colonne {i}") }).collect();
    let long = "mot ".repeat(30);
    let mut body = vec!["valeur".to_string(); 8];
    body[1] = long.trim().to_string();
    // Longer than its header, under the cap: it widens its column.
    body[0] = "valeur bien plus longue".to_string();
    let md = format!(
        "| {} |\n|{}\n| {} |\n| {} |",
        head.join(" | "),
        "---|".repeat(8),
        body.join(" | "),
        ["fin"; 8].join(" | ")
    );
    // A column wide enough for the table at its ideal widths: too
    // narrow, it distributes itself (C90, amended on 2026-12-09).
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
        // Stretched to the column, the table exceeds the base 360 px; without the
        // cap, its thirty words would still fit on one line.
        assert!(end(9) > cell.top() + at(9).line_height() * 2., "cellule longue non bornée : {cell:?}");
    });
}

// C54 — a wide table does not push the column: the surrounding text wraps
// within the window.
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

// C55 — a word longer than the column, in a list or a footnote, widens
// neither its block nor the document.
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

// C54 — a long cell in a narrow table: capped, it wraps, and
// the table fits in the column.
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

/// The key of formula `tex`, in ink `ink` (the body's without `ink`) and at
/// size `size` (the body's without `size`).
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

/// The ready image of the body's inline formula `tex`, and what it measures.
fn inline_ready(reader: &Entity<Reader>, cx: &mut VisualTestContext, tex: &str) -> (f32, f32, f32) {
    let key = math_key(reader, cx, tex, false, None, None);
    reader.read_with(cx, |r, _| match r.pictures.get(key) {
        Some(crate::pictures::Entry::Ready { width, height, baseline, .. }) => (*width, *height, *baseline),
        other => {
            panic!("formule {tex} pas prête : {}", if other.is_some() { "en attente ou en échec" } else { "absente" })
        }
    })
}

// C57 — a ready inline formula sits in the line, at its width, on the text
// baseline; the text that follows is shifted by as much.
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
    // At its width, and the text that follows shifted by as much.
    assert!((f32::from(bounds.size.width) - width).abs() < 0.5);
    // The space covers the image without clipping it, to within one character.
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
    // Its baseline on the text's, taken from the font metrics.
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

// C57 — a formula never breaks across two lines, whatever its
// place in the line; control: at one of them, it moves to the next.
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
            // The second character: at the first, gpui returns the end of the previous line.
            let (first, a, b) = (
                l.position_for_index(0).unwrap(),
                l.position_for_index(s.display.start + 1).unwrap(),
                l.position_for_index(s.display.end - 1).unwrap(),
            );
            assert_eq!(a.y, b.y, "formule coupée entre deux lignes après {k} mots");
            wrapped |= k > 0 && a.y > first.y;
            // Painted on its line, not at the end of the previous one: its baseline lands there.
            let base = r.painted.borrow()[0].1.top() + px(baseline);
            assert!(base > a.y && base < a.y + l.line_height(), "formule peinte hors de sa ligne après {k} mots");
        });
    }
    assert!(wrapped, "témoin : la formule n'est jamais passée à la ligne suivante");
}

// C57 — a selection that crosses the formula copies its source.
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

// C20 — an invalid formula shows its source, in monospace, inline in the paragraph.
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

// C58 — a light/dark switch redoes formulas in the palette's ink;
// the key distinguishes inline and block, and a block is typeset in display.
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

// C58 — a math block wider than the column keeps its size and scrolls.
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

// C57 — a formula's size and ink are those of its block: the reserved
// space stays at the image's width in a heading or a footnote.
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

// C57 — a formula taller than the line grows the line spacing: it does not
// overflow onto neighbouring lines.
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

// C57 — several formulas in one leaf: the copy returns the exact source.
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

// C57 — `to_model` accumulates the offsets, and brings a reserved space back to its edges.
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

// C57 — a link after a ready formula opens on click.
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

// C57 — a selection that cuts the source of a failed formula does not duplicate it.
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

/// The top of leaf `leaf` relative to the top of the view.
/// Drawn, its on-screen bounds, independent of the code that handles
/// jumps; outside the drawn area, its estimated position.
fn top_in_view(reader: &Entity<Reader>, cx: &mut VisualTestContext, leaf: usize) -> Pixels {
    reader.read_with(cx, |r, _| match &r.layouts[leaf] {
        Some(layout) => layout.bounds().top() - r.scroll.bounds().top(),
        None => px(r.leaf_y(leaf, None) + f32::from(r.scroll.offset().y)),
    })
}

// C60 — the table of contents: hidden on opening, Ctrl+T shows and
// hides it, headings indented by level, a click brings the heading to the top.
#[gpui::test]
fn c60_toc_toggles_indents_and_jumps(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let md = format!("# Un\n\n{filler}\n\n## Deux\n\n{filler}\n\n### Trois\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    assert!(cx.debug_bounds("toc-0").is_none(), "table visible à l'ouverture");
    // At the window's opening width, the column almost touches the edge.
    cx.simulate_resize(gpui::size(px(900.), px(700.)));
    cx.simulate_keystrokes("ctrl-t");
    let entries: Vec<_> =
        ["toc-0", "toc-1", "toc-2"].into_iter().map(|id| cx.debug_bounds(id).expect("entrée affichée")).collect();
    assert!(
        entries[0].left() < entries[1].left() && entries[1].left() < entries[2].left(),
        "indentation : {entries:?}"
    );
    // Beside the page: the text starts after the panel.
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
    // Hidden, the table no longer takes clicks (gpui never clears its
    // `debug_bounds`: a click where the first entry was proves it).
    // Hiding gives its room back to the column, which is laid out again: we compare the
    // position before and after the click.
    cx.simulate_keystrokes("ctrl-t");
    let hidden = top_in_view(&reader, cx, leaf);
    cx.simulate_click(entries[0].center(), Modifiers::none());
    assert!(
        (top_in_view(&reader, cx, leaf) - hidden).abs() <= px(1.),
        "table toujours affichée : le clic a ramené au premier titre"
    );
}

/// The pieces of leaf `leaf` highlighted by search: (text, current).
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

/// The current match is in the view.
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

// C61 — search: typing, highlighting, current match, wrap-around, scrolling into view,
// count, Backspace, Escape; closed, keys type nothing.
#[gpui::test]
fn c61_search_highlights_cycles_and_closes(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    // The 3rd just below the 2nd: drawn together.
    let md = format!("Un chat.\n\n{filler}\n\nDeux CHATS.\n\nTrois chât.\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_input("chat");
    assert_eq!(search_label(&reader, cx), None, "saisie acceptée recherche fermée");
    cx.simulate_keystrokes("ctrl-f");
    assert_eq!(search_label(&reader, cx).as_deref(), Some(""));
    assert!(cx.debug_bounds("search-count").is_some(), "barre absente");
    cx.simulate_input("chax");
    assert_eq!(search_label(&reader, cx).as_deref(), Some("0/0"));
    // With no match, Enter does nothing; Ctrl, Alt and Tab type nothing.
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
    // Each match is seen once drawn: only leaves in
    // view have a layout.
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
    // The others, drawn at the same time as a current one: not current.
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

// C61 — a current match already visible does not scroll; a selected
// match takes the selection color.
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

// C61 — a reload recomputes the matches, the current one clamped.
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

// C61 — after a ready inline formula, the current match is brought into view.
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

// C61 — `to_display`, inverse of `to_model`: a byte of a formula lands at the
// start of its reserved space.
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

// C62 — Ctrl+Q and Ctrl+W close the window.
#[gpui::test]
fn c62_ctrl_q_and_ctrl_w_close_the_window(cx: &mut TestAppContext) {
    for keys in ["ctrl-q", "ctrl-w"] {
        let (_reader, vcx) = open_doc(cx, "Texte.");
        assert_eq!(vcx.windows().len(), 1, "témoin : une fenêtre ouverte");
        vcx.simulate_keystrokes(keys);
        assert!(vcx.windows().is_empty(), "{keys} : fenêtre toujours ouverte");
    }
}

/// A document in a window that draws its decorations, tiled against the screen
/// on the sides of `tiling`.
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

// C63 — top bar, double click, edges and corners; elsewhere, the press
// selects as before.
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
        // Each handle is on its edge.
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
    // Elsewhere, the press selects.
    let p = at(&reader, cx, 0, 5);
    multi_click(cx, p, 2, None);
    assert!(frames(&reader, cx).is_empty(), "le texte a déplacé la fenêtre");
    assert!(!reader.read_with(cx, |r, _| r.selection.is_empty()), "double-clic sur le texte sans sélection");
}

// C63 — a side tiled against the screen does not resize; tiled at the top, the
// bar goes up to the edge.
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

// C63 — server decorations: neither bar nor edges.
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

// C64 — 900 px wide at most, 90 % of the screen height; the screen is
// the primary one, otherwise the smallest.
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

// C65 — local PNG, JPEG and SVG: at their size, scaled down to the column if
// wider, aspect ratio kept.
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

// C66 — an internal link brings its heading to the top; an unknown anchor does nothing.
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

// C67 — a hand when hovering a link, the arrow elsewhere; during a drag, nothing changes.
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

// C63 — GNOME: the window draws its decorations; elsewhere, the server.
#[test]
fn c63_decorations_requested_per_desktop() {
    use super::window_decorations;
    use gpui::WindowDecorations::{Client, Server};
    assert_eq!(window_decorations(Some("GNOME")), Client);
    assert_eq!(window_decorations(Some("ubuntu:GNOME")), Client);
    assert_eq!(window_decorations(Some("KDE")), Server);
    assert_eq!(window_decorations(None), Server);
}

// C132 — under Flatpak, the window takes the Flatpak's id; otherwise `maud`.
#[test]
fn c132_app_id_follows_flatpak() {
    use super::app_id;
    assert_eq!(app_id(Some("dev.ikarius.Maud")), "dev.ikarius.Maud");
    assert_eq!(app_id(None), "maud");
    assert_eq!(app_id(Some("")), "maud", "empty FLATPAK_ID taken as is");
}

// C65 — an unreadable or remote image shows its alt text.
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

// C67 — after a jump without mouse movement, the cursor follows what is
// under it; an unknown anchor does not give the hand.
#[gpui::test]
fn c67_cursor_follows_a_jump_and_ignores_dead_links(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let md = format!("Voir [la suite](#la-suite) ou [rien](#absent).\n\n{filler}\n\n## La suite\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    let cursor = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.cursor.get());
    let dead = on_text(&reader, cx, 0, "rien");
    cx.simulate_mouse_move(dead, None, Modifiers::none());
    // An image redrawn under the still mouse decides the cursor.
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

// C68 — Home: the top of the document; End: the bottom.
#[gpui::test]
fn c68_home_and_end_reach_the_ends(cx: &mut TestAppContext) {
    let filler = "mot ".repeat(1500);
    let (reader, cx) = open_doc(cx, &format!("# Début\n\n{filler}\n\n{filler}\n\nFin."));
    let state =
        |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| (r.scroll.offset().y, r.scroll.max_offset().height));
    let (_, max) = state(cx);
    assert!(max > px(500.), "témoin : document plus long que la vue");
    cx.simulate_keystrokes("end");
    // The bottom measured once reached: the earlier estimate may have changed (C100).
    let (top, max) = state(cx);
    assert_eq!(top, -max, "End n'amène pas le bas");
    cx.simulate_keystrokes("home");
    assert_eq!(state(cx).0, px(0.), "Home n'amène pas le haut");
}

// C70 — rounded corners on a floating window, square where it is tiled
// or under server decorations.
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

// C88 — a border on the free sides of a floating window, none otherwise.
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

/// Lets the delay of a zoom burst pass (C85).
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(super::ZOOM_SETTLE);
    cx.run_until_parked();
}

fn wheel(cx: &mut VisualTestContext, p: Point<Pixels>, delta: gpui::ScrollDelta, modifiers: Modifiers) {
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent { position: p, delta, modifiers, touch_phase: gpui::TouchPhase::Moved });
    cx.run_until_parked();
}

// C71 — Ctrl+= / Ctrl+- / Ctrl+0 and Ctrl+wheel: 10 % steps, bounds of
// 50 % to 300 %, body and code together, top heading held, without scrolling.
#[gpui::test]
fn c71_zoom_by_keys_and_wheel(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    // The zoom of a burst applies after its delay (C85).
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
    // The heading at the top of the view stays there.
    let s5 = heading_offset(&reader, cx, "section-5");
    reader.update(cx, |r, cx| {
        r.scroll.set_offset(point(px(0.), -(s5 + px(40.))));
        cx.notify();
    });
    cx.run_until_parked();
    let before = heading_offset(&reader, cx, "section-5");
    // Ctrl+wheel up: larger, without scrolling.
    let p = reader.read_with(cx, |r, _| r.scroll.bounds().center());
    wheel(cx, p, gpui::ScrollDelta::Lines(point(0., 1.)), Modifiers::control());
    assert_eq!(sizes(cx).0, body * 1.1, "Ctrl+molette : un pas");
    let after = heading_offset(&reader, cx, "section-5");
    assert!((after - before).abs() < px(1.), "titre déplacé par le zoom : {before:?} → {after:?}");
    // Touchpad: one step every 40 px; downward, smaller.
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(0.), px(-30.))), Modifiers::control());
    assert_eq!(sizes(cx).0, body * 1.1, "un pas avant 40 px");
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(0.), px(-30.))), Modifiers::control());
    assert_eq!(sizes(cx).0, body, "un pas à 40 px");
    // Without Ctrl, the wheel scrolls and does not zoom.
    let offset = reader.read_with(cx, |r, _| r.scroll.offset().y);
    wheel(cx, p, gpui::ScrollDelta::Lines(point(0., -3.)), Modifiers::none());
    assert_eq!(sizes(cx).0, body, "molette sans Ctrl qui zoome");
    let now = reader.read_with(cx, |r, _| r.scroll.offset().y);
    assert!((now - offset).abs() > px(10.), "témoin : la molette défile ({offset:?} → {now:?})");
}

// C71 — a reread configuration keeps the current zoom.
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

// C72 — a vertical wheel over a horizontally scrolling block
// scrolls the page, not the block; a horizontal gesture scrolls the block.
#[gpui::test]
fn c72_vertical_wheel_over_wide_blocks_scrolls_the_page(cx: &mut TestAppContext) {
    let long = "mot_".repeat(120);
    let filler = "mot ".repeat(1500);
    let cells = "| une cellule assez longue ".repeat(10) + "|";
    let md = format!("```\n{long}\n```\n\n{}|\n{}|\n{cells}\n\n{filler}", "| a ".repeat(10), "|---".repeat(10));
    let (reader, cx) = open_doc(cx, &md);
    // Leaves: 0 the code, 1–10 the header, 11 the first cell.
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
        // A small notch: the block stays in view, hence drawn.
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

// C73 — a README's <picture> header: the light image, at the requested
// height, then the dark one on switching to the dark theme; centered if requested.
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

// C73 — the dark image is watched like the light one: reread on reload.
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

// C74 — images follow the zoom: original or requested size, capped at
// the column; a replaced image is measured again.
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
    // After the zoom: the column, counted in characters, widens too.
    let column = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds().size.width);
    close(bounds(cx, "image:a.png").size.width, 200., "a.png au zoom 200 %");
    close(bounds(cx, "image:logo.svg").size.height, 128., "logo au zoom 200 %");
    let big = bounds(cx, "image:big.png").size.width;
    assert!(big <= column + px(1.), "big.png déborde de la colonne : {big:?} > {column:?}");
    // Replaced by an image twice as wide: measured again.
    std::fs::write(dir.join("a.png"), png(200, 50)).unwrap();
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(md)), cx));
    draw(cx);
    let a = bounds(cx, "image:a.png").size.width;
    assert!(a > px(300.), "a.png remplacée non remesurée : {a:?}");
    std::fs::remove_dir_all(&dir).ok();
}

// C75 — a dropped Markdown file replaces the document: shown at the top, images from
// its directory, window named after it, and the only one watched; an invalid drop
// changes nothing and says so.
#[gpui::test]
fn c75_dropped_markdown_replaces_the_document(cx: &mut TestAppContext) {
    let dir = scratch("drop");
    std::fs::create_dir_all(dir.join("autre")).unwrap();
    let old = dir.join("ancien.md");
    std::fs::write(&old, sections(30, "Ancien")).unwrap();
    let new = dir.join("autre").join("Nouveau.MD");
    std::fs::write(dir.join("autre").join("i.png"), png(4, 3)).unwrap();
    // Long enough to scroll: the view must be brought back to the top.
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
    // Invalid: other extension, not UTF-8, missing. Nothing changes, and it says so.
    for paths in [vec![dir.join("notes.txt")], vec![dir.join("binaire.md")], vec![dir.join("absent.md")]] {
        let said = reader.read_with(cx, |r, _| r.said.len());
        drop(cx, paths.clone());
        assert!(first_leaf(&reader, cx).starts_with("Ancien"), "{paths:?} a remplacé le document");
        assert!(reader.read_with(cx, |r, _| r.said.len()) > said, "{paths:?} refusé sans le dire");
    }
    // The first Markdown file among several, extension in capitals.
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
    // The old one no longer reloads anything; the new one does.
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

// C76 — a link to another Markdown file opens it, on its anchor if it has one,
// otherwise at the top; a link to a missing .md or another file does nothing.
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
    // The back link just below Section 12, visible once the anchor is reached.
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
    // Without an anchor, at the top; `..` resolves from the new document's directory.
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

// C77 — Alt+←/Alt+→ and the mouse buttons walk the history, at
// the place where we were reading; a new document clears the forward entries; an
// unreadable previous one does not open and the history stays.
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
    // The mouse "back" button.
    let center = reader.read_with(cx, |r, _| r.scroll.bounds().center());
    cx.simulate_mouse_down(center, MouseButton::Navigate(gpui::NavigationDirection::Back), Modifiers::none());
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Début"), "le bouton précédent de la souris est ignoré");
    // Ctrl+← and Ctrl+→ like Alt (added on 2026-12-09).
    cx.simulate_keystrokes("ctrl-right");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Autre"), "Ctrl+→ n'a pas rouvert le suivant");
    cx.simulate_keystrokes("ctrl-left");
    draw(cx);
    assert!(first_leaf(&reader, cx).starts_with("Début"), "Ctrl+← n'a pas rouvert le précédent");
    // A new document clears the forward entries.
    click_link(cx);
    assert!(reader.read_with(cx, |r, _| r.forward.is_empty()), "suivants gardés après un nouveau document");
    // A previous one that became unreadable does not open; the history stays.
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

// C80 — the front matter is shown at the top; Ctrl+M hides it: neither drawn, nor
// searched, nor taken by Ctrl+A; the configuration decides at opening, and a
// reread undoes the toggle only if the key changes.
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
    // Reread without change: the toggle holds.
    reader.update(cx, |r, cx| r.reload(Ok((Config::default(), Vec::new())), cx));
    draw(cx);
    assert!(!drawn(cx), "bascule défaite par une configuration inchangée");
    // The changed key applies.
    cx.simulate_keystrokes("ctrl-m");
    draw(cx);
    assert!(drawn(cx), "Ctrl+M n'a pas remontré le front matter");
    let mut hidden = Config::default();
    hidden.layout.front_matter = crate::config::FrontMatter::Hidden;
    reader.update(cx, |r, cx| r.reload(Ok((hidden.clone(), Vec::new())), cx));
    draw(cx);
    assert!(!drawn(cx), "clé hidden relue sans effet");
}

// C80 — `front_matter = "hidden"` hides the front matter from opening.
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

// C81 — the table of contents does not follow the zoom.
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

// C83 — Ctrl+B shows the status bar at the bottom of the window, right of
// the open table; it follows the section, the position, the zoom and the file;
// the last line is never beneath it; the configuration decides at
// opening and undoes the toggle only if the key changes.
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
    // The section and the position follow the view.
    let target = reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == "section-10").unwrap().leaf);
    reader.update(cx, |r, cx| r.go_to(target, cx));
    draw(cx);
    let (left, _) = texts(cx);
    assert!(left.contains("Section 10") && !left.ends_with(" 0 %"), "section non suivie : {left}");
    // At the end, the last line above the bar.
    cx.simulate_keystrokes("end");
    draw(cx);
    let last = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds());
    let bar = cx.debug_bounds("status").unwrap();
    assert!(last.bottom() <= bar.top(), "dernière ligne sous la barre : {last:?} / {bar:?}");
    assert!(texts(cx).0.ends_with("100 %"));
    // The zoom is shown; the bar's text does not change with it.
    let line = cx.debug_bounds("status-left").unwrap().size.height;
    cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-=");
    settle(cx);
    draw(cx);
    assert!(texts(cx).1.contains("zoom 130 %"), "zoom non dit");
    assert_eq!(cx.debug_bounds("status-left").unwrap().size.height, line, "le texte de la barre suit le zoom");
    cx.simulate_keystrokes("ctrl-0");
    // Table open: the bar to its right, the table full height.
    cx.simulate_keystrokes("ctrl-t");
    draw(cx);
    let bar = cx.debug_bounds("status").unwrap();
    assert_eq!(bar.left(), px(super::TOC_WIDTH), "barre sous la table");
    let toc = cx.debug_bounds("toc-0").unwrap();
    assert!(toc.right() <= bar.left());
    // The file rewritten: the bar says so.
    write_atomically(&path, &format!("{md}\r\nFin.\r\n"));
    assert!(
        wait_until(cx, &reader, |r| r.status_texts().1.contains("mixte")).is_some(),
        "barre non mise à jour au rechargement"
    );
    // Shown by Ctrl+B despite `status_bar = false`: reread without
    // change, the toggle holds; the changed key applies.
    reader.update(cx, |r, cx| r.reload(Ok((Config::default(), Vec::new())), cx));
    assert!(reader.read_with(cx, |r, _| r.status), "bascule défaite par une configuration inchangée");
    cx.simulate_keystrokes("ctrl-b");
    let mut on = Config::default();
    on.layout.status_bar = true;
    reader.update(cx, |r, cx| r.reload(Ok((on, Vec::new())), cx));
    assert!(reader.read_with(cx, |r, _| r.status), "clé status_bar relue sans effet");
    std::fs::remove_dir_all(&dir).ok();
}

// C83 — `status_bar = true` shows the bar from opening.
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

// C83 — when shown, the bar redraws itself: "il y a N min" stays
// accurate without anything else moving.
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

// C84 — the table and the bar take their size from the configuration, reread
// live, and not from the body's.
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
    // The enlarged body does not change them.
    let mut c = Config::default();
    c.fonts.body.size = 32.;
    reader.update(cx, |r, cx| r.reload(Ok((c, Vec::new())), cx));
    draw(cx);
    assert_eq!(heights(cx), (toc, status), "table ou barre à la taille du corps");
    // A large bar: its text fits, the last line stays above it.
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

// C85 — a zoom burst applies only once, 150 ms after its
// last step; until then, a veil and the target zoom; Ctrl+0 is immediate.
#[gpui::test]
fn c85_zoom_burst_applies_once_settled(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(5, ""));
    let body = reader.read_with(cx, |r, _| r.look.body_size);
    let size = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.look.body_size);
    let pending = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.pending_zoom);
    let step = std::time::Duration::from_millis(100);
    // Five steps, 100 ms apart: nothing applies during the burst.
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
    // 150 ms after the last step: applied at once, the label goes away.
    cx.executor().advance_clock(super::ZOOM_SETTLE - step);
    cx.run_until_parked();
    assert_eq!(size(cx), body * 1.5, "rafale non appliquée");
    assert_eq!(pending(cx), None, "étiquette laissée");
    // Ctrl+0: immediately, and the ongoing burst is dropped.
    cx.simulate_keystrokes("ctrl-= ctrl-= ctrl-0");
    assert_eq!((size(cx), pending(cx)), (body, None), "Ctrl+0 différé");
    settle(cx);
    assert_eq!(size(cx), body, "rafale appliquée malgré Ctrl+0");
    // Table and bar open: the veil covers only the page.
    cx.simulate_keystrokes("ctrl-t ctrl-b ctrl-=");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (veil, bar) = (cx.debug_bounds("zoom-veil").unwrap(), cx.debug_bounds("status").unwrap());
    assert_eq!(veil.left(), px(super::TOC_WIDTH), "voile sur la table : {veil:?}");
    assert_eq!(veil.bottom(), bar.top(), "voile sur la barre : {veil:?} / {bar:?}");
    let label = cx.debug_bounds("zoom-label").unwrap();
    assert!((label.center().x - veil.center().x).abs() <= px(1.), "étiquette hors du centre de la page");
}

// C86 — Ctrl+H shows the gesture sheet; Ctrl+H, Escape or a click
// close it; Escape does not also close the search; every shortcut is in it.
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
    // Escape closes the sheet, not the search open beneath it.
    cx.simulate_keystrokes("ctrl-f ctrl-h escape");
    assert!(!shown(cx), "Échap n'a pas fermé la fiche");
    assert!(reader.read_with(cx, |r, _| r.search.is_some()), "Échap a fermé aussi la recherche");
    // A click closes it.
    cx.simulate_keystrokes("escape ctrl-h");
    draw(cx);
    cx.simulate_click(point(px(20.), window.height / 2.), Modifiers::none());
    assert!(!shown(cx), "un clic n'a pas fermé la fiche");
    // The zoom does not change it.
    cx.simulate_keystrokes("ctrl-h");
    draw(cx);
    let before = cx.debug_bounds("help-card").unwrap().size;
    cx.simulate_keystrokes("escape ctrl-= ctrl-= ctrl-h");
    settle(cx);
    draw(cx);
    assert_eq!(cx.debug_bounds("help-card").unwrap().size, before, "la fiche suit le zoom");
}

/// The version written in the workspace's Cargo.toml, read as text: an
/// observation independent of the `CARGO_PKG_VERSION` the code uses.
fn cargo_toml_version() -> String {
    let manifest = include_str!("../../../../Cargo.toml");
    let package = &manifest[manifest.find("[workspace.package]").expect("[workspace.package]")..];
    let line = package.lines().find(|l| l.starts_with("version = ")).expect("version");
    line.trim_start_matches("version = ").trim_matches('"').to_string()
}

// C128 — the sheet's label is "Maud" and the version of Cargo.toml.
#[test]
fn c128_version_label_names_the_cargo_version() {
    assert_eq!(super::help::version_label(), format!("Maud {}", cargo_toml_version()));
}

// C128 — the label is drawn in the sheet, in its bottom right corner.
#[gpui::test]
fn c128_version_in_the_bottom_right_of_the_help(cx: &mut TestAppContext) {
    let (_reader, cx) = open_doc(cx, &sections(3, ""));
    cx.simulate_keystrokes("ctrl-h");
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let card = cx.debug_bounds("help-card").expect("sheet not drawn");
    let label = cx.debug_bounds("help-version").expect("version not drawn in the sheet");
    assert!(label.size.width > px(10.) && label.size.height > px(5.), "version label empty: {label:?}");
    let padding = px(20.);
    assert!((label.right() - (card.right() - padding)).abs() <= px(1.), "not on the right: {label:?} in {card:?}");
    assert!((label.bottom() - (card.bottom() - padding)).abs() <= px(1.), "not at the bottom: {label:?} in {card:?}");
}

// C86 — every bound keyboard shortcut appears in the sheet.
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

// C87 — Ctrl+I inverts the displayed theme; the inversion survives an appearance
// change and a reread; a second Ctrl+I returns to the chosen theme.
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

// C89 — a code block's button copies its exact source, without numbers or
// selection, and says "Copié" for 1.5 s; a diagram has none.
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

// C90 — too wide, a table distributes itself as in a browser: it
// fits in the column, each word whole; if the longest words
// already overflow, it scrolls, each column at its longest word.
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
    // A window narrower than the text column: the page caps it.
    cx.simulate_resize(gpui::size(px(640.), px(800.)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let column = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds());
    // Leaves: 0 the paragraph, 1–4 the header, then four cells per row.
    let (first, last) = reader
        .read_with(cx, |r, _| (r.layouts[1].as_ref().unwrap().bounds(), r.layouts[12].as_ref().unwrap().bounds()));
    assert!(
        first.left() >= column.left() && last.right() <= column.right() + px(1.),
        "le tableau déborde : {first:?} … {last:?} dans {column:?}"
    );
    // Distributed, it fits to the pixel: nothing to scroll, no fade (C91).
    assert_eq!(reader.read_with(cx, |r, _| r.fades.clone()), [(false, false)], "le tableau réparti défile encore");
    // The code keeps each identifier on one line.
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

// C90 — words longer than the column: it scrolls, each word whole.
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

// C91 — a scrolling table shows a fade on the side where there is more to see;
// a table that fits shows none; correct from the first frame.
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
    // With nothing but the opening: the first measured frame is enough.
    assert_eq!(fades(cx), [(false, false), (false, true)], "dégradés à l'ouverture");
    // Scrolled to the end: on the left only.
    let p = reader.read_with(cx, |r, _| r.layouts[7].as_ref().unwrap().bounds().center());
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(-5000.), px(0.))), Modifiers::none());
    assert_eq!(fades(cx)[1], (true, false), "dégradés au bout");
    // Halfway: on both sides.
    wheel(cx, p, gpui::ScrollDelta::Pixels(point(px(60.), px(0.))), Modifiers::none());
    assert_eq!(fades(cx)[1], (true, true), "dégradés à mi-chemin");
}

// C92 — arrows and pages: two lines, a screen minus one line; table
// open, from one heading to the next; Space stays a letter in the search.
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
    // In the search, Space is typed.
    cx.simulate_keystrokes("ctrl-f a space b");
    near(top(cx), 0., "Espace a défilé pendant la recherche");
    assert_eq!(reader.read_with(cx, |r, _| r.search.as_ref().unwrap().query.clone()), "a b");
    cx.simulate_keystrokes("escape");
    // Table open: from one heading to the next.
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

// C93 — table open, the current section is marked, follows the scrolling,
// and the table scrolls to keep it in view.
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
    // A bit further down in section 10: still that one.
    reader.update(cx, |r, cx| {
        let y = r.scroll.offset().y;
        r.scroll.set_offset(point(px(0.), y - px(40.)));
        cx.notify();
    });
    draw(cx);
    assert_eq!(current(cx), Some(10), "marque décalée dans la section");
    // Far away: the table scrolls to show the entry.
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

// C94 — the page moves: a position indicator, proportioned and placed, then
// hidden one second after the last movement; nothing if everything fits.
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
    // A second movement before the second is up: the delay restarts.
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
    // At both ends, it stays clear of the rounded corners.
    cx.simulate_keystrokes("home");
    draw(cx);
    let first = cx.debug_bounds("position-bar").unwrap();
    assert!((first.top() - px(radius)).abs() <= px(0.5), "en haut, sous l'arrondi : {first:?}");
    cx.simulate_keystrokes("end");
    draw(cx);
    let last = cx.debug_bounds("position-bar").unwrap();
    assert!((last.bottom() - px(view - radius)).abs() <= px(1.), "en bas, sous l'arrondi : {last:?}");
}

// C94 — a document that fits in the view has no indicator.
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

// C95 — in a cell, a line breaks only at a space: each
// word, punctuation included, stays on one line; the text is unchanged.
#[gpui::test]
fn c95_table_cells_wrap_at_spaces_only(cx: &mut TestAppContext) {
    // Varied lengths, so that a line end falls on `msg)`.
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
                    // Wrapped: it did not fit at the end of the
                    // previous line. The positions are letter starts:
                    // missing are the last one of the previous word, the space and the
                    // last one of the word.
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
    // The model's text has not moved: the copy returns spaces.
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    let copied = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert!(
        copied.contains("Send(w, 0, msg) puis Relay(a, b) avec mots mots") && !copied.contains("msg)\npuis"),
        "copie altérée"
    );
}

// C96 — images ready in a burst: a single render, when the delay is up.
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
    // The twelve formulas are made in the background, without redrawing.
    cx.run_until_parked();
    let (before, made) = state(cx);
    assert_eq!(made, 12, "témoin : douze formules faites");
    // Before the delay is up: nothing more.
    cx.executor().advance_clock(super::PICTURES_SETTLE - std::time::Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(state(cx).0, before, "redessiné avant le terme du délai");
    // When it is up: one render, and only one, that shows them.
    cx.executor().advance_clock(std::time::Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(state(cx).0, before + 1, "un rendu par image, ou aucun");
    let painted = window.update(cx, |r, _, _| r.painted.borrow().len()).unwrap();
    assert_eq!(painted, 12, "les formules ne sont pas montrées");
    // Images ready continuously: the delay runs from the first, an
    // uninterrupted series does not hold back the render.
    let ms = std::time::Duration::from_millis;
    window.update(cx, |r, _, cx| r.show_pictures(cx)).unwrap();
    cx.executor().advance_clock(ms(50));
    cx.run_until_parked();
    window.update(cx, |r, _, cx| r.show_pictures(cx)).unwrap();
    cx.executor().advance_clock(ms(30));
    cx.run_until_parked();
    assert_eq!(state(cx).0, before + 2, "le délai repart à chaque image prête");
}

// C98 — a finished image stays in the cache out of view: coming back to it does not redo it.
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

// C99 — only blocks in view (and the margin) are built; far away, neither
// layout nor image started; a kept layout has its bounds.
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
    // Each kept layout has bounds, in the view or very close.
    let (view, tops) = reader.read_with(cx, |r, _| {
        (r.scroll.bounds(), r.layouts.iter().flatten().map(|l| l.bounds().top()).collect::<Vec<_>>())
    });
    assert!(
        !tops.is_empty() && tops.iter().all(|t| *t < view.bottom() + px(super::page::OVERDRAW)),
        "mise en page loin de la vue"
    );
    // Right after a frame that measures new blocks for the margin:
    // theirs, never painted, are dropped (their bounds do not exist).
    cx.simulate_keystrokes("pagedown");
    let measured = reader.read_with(cx, |r, _| r.built.last.iter().any(|b| !r.built.painted.borrow().contains(b)));
    assert!(measured, "témoin : des blocs mesurés pour la marge");
    let tops = reader.read_with(cx, |r, _| r.layouts.iter().flatten().map(|l| l.bounds().top()).count());
    assert!(tops > 0);
}

// C100 — positions hold on estimated then measured heights:
// the middle of the document is in the middle, End reaches the exact bottom.
#[gpui::test]
fn c100_positions_from_measured_and_estimated_heights(cx: &mut TestAppContext) {
    let para = "mot ".repeat(160);
    let md: String = (0..60).map(|i| format!("## Partie {i}\n\n{para}\n\n{para}\n\n")).collect();
    let (reader, cx) = open_doc(cx, &md);
    // In the middle, by position alone: the part shown is around 30.
    reader.update(cx, |r, cx| {
        let max = r.scroll.max_offset().height;
        r.scroll.set_offset(point(px(0.), -max / 2.));
        cx.notify();
    });
    cx.run_until_parked();
    let current = reader.read_with(cx, |r, _| r.current_heading()).unwrap();
    assert!((20..=40).contains(&current), "au milieu, la partie {current}");
    // End: the exact bottom, the last paragraph drawn, the position at its maximum.
    cx.simulate_keystrokes("end");
    let (top, max, last) = reader.read_with(cx, |r, _| {
        (r.scroll.offset().y, r.scroll.max_offset().height, r.layouts[r.doc.leaves.len() - 1].is_some())
    });
    assert!(last, "End : le dernier paragraphe pas dessiné");
    assert!((top + max).abs() <= px(0.5), "End : la position ({top:?}) n'est pas le maximum ({max:?})");
}

// C101 — jumping to a never-drawn leaf places it to the pixel; the
// current section and the next heading are valid outside the drawn area.
#[gpui::test]
fn c101_jumps_to_never_drawn_leaves(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(120);
    let mut md: String = (0..12).map(|i| format!("## Section {i}\n\n{filler}")).collect();
    // Text after the code block: the match can rise to a third.
    md.push_str(&format!(
        "> ### Cité\n>\n> Dedans.\n\n```text\n{}licorne\n```\n\n{filler}Fin.\n",
        "ligne\n".repeat(200)
    ));
    let (reader, cx) = open_doc(cx, &md);
    let leaf_of = |cx: &mut VisualTestContext, anchor: &str| {
        reader.read_with(cx, |r, _| r.doc.toc().into_iter().find(|e| e.anchor == anchor).unwrap().leaf)
    };
    let drawn = |cx: &mut VisualTestContext, leaf: usize| reader.read_with(cx, |r, _| r.layouts[leaf].is_some());
    // A nested heading, far away: the jump places it to the pixel.
    let cited = leaf_of(cx, "cité");
    assert!(!drawn(cx, cited), "témoin : jamais dessiné");
    reader.update(cx, |r, cx| r.go_to(cited, cx));
    cx.run_until_parked();
    assert!(
        heading_offset(&reader, cx, "cité").abs() <= px(1.),
        "titre cité : {:?}",
        heading_offset(&reader, cx, "cité")
    );
    // A match deep in a long code block: at a third of the view.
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
    // In the middle of section 9: its heading, far above, is the current
    // section; ↓ goes to section 10, never drawn; ↑ comes back to 9.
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

// C102 — above badly estimated blocks, ↑ and Page↑ move the content by
// their exact on-screen step; a key, the wheel or a reload
// abandon a jump in progress.
#[gpui::test]
fn c102_steps_are_exact_above_estimated_blocks(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(150);
    // Missing images: estimated at 240 px, one line of alt text;
    // before them, enough text that gpui has not measured it all.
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
    // A jump not yet settled, then a scroll (what Home and the
    // keys do): the view stays where the user put it.
    reader.update(cx, |r, cx| {
        r.go_to(mark, cx);
        r.scroll_to(0.);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), px(0.), "défilement défait par le saut");
    // A search jump not yet settled, then a shorter reload:
    // the jump is dropped with the old document.
    reader.update(cx, |r, cx| {
        r.aim(mark, Some(0), 1. / 3.);
        r.reload_doc(Ok(maud_doc::parse("Court.")), cx);
    });
    cx.run_until_parked();
    assert!(reader.read_with(cx, |r, _| r.goal.is_none()), "saut gardé après le rechargement");
}

// C103 — when the height table restarts, no frame shows the top
// of the document; the table follows the column width and the front matter.
#[gpui::test]
fn c103_relayout_never_shows_the_top(cx: &mut TestAppContext) {
    let para = "mot ".repeat(120);
    let body: String = (0..40).map(|i| format!("## Partie {i}\n\n{para}\n\n{para}\n\n")).collect();
    let fm = "---\ntitre: x\nauteur: y\nlieu: z\n---\n\n";
    let md = format!("{fm}{body}");
    let (reader, cx) = open_doc(cx, &md);
    // Holding on the section (C15), without change tracking (C110).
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
    // Reload: a line inserted above.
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
    // A much narrower window: the column shrinks, the paragraphs
    // grow longer, the estimated total height too.
    let max = |cx: &mut VisualTestContext| f32::from(reader.read_with(cx, |r, _| r.scroll.max_offset().height));
    let wide = max(cx);
    clear(cx);
    cx.simulate_resize(gpui::size(px(500.), px(1080.)));
    cx.run_until_parked();
    never_top(cx, "largeur");
    assert!(max(cx) > wide * 1.3, "table non ré-estimée pour la largeur : {wide} → {}", max(cx));
    // Front matter hidden: the total height loses its own.
    let shown = max(cx);
    clear(cx);
    cx.simulate_keystrokes("ctrl-m");
    never_top(cx, "front matter");
    assert!(max(cx) < shown - 30., "front matter caché toujours compté : {shown} → {}", max(cx));
}

// C104 — a drag that ends on an image at the top of a scrolled page
// stops at the leaf before it, not at the start of the document.
#[gpui::test]
fn c104_drag_onto_a_picture_at_the_top_stops_before_it(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(80);
    let md = format!("{filler}![absente](absente.png)\n\nDessous.\n\n{filler}");
    let (reader, cx) = open_doc(cx, &md);
    let below =
        reader.read_with(cx, |r, _| (0..r.doc.leaves.len()).find(|&l| r.doc.text(l).content == "Dessous.").unwrap());
    let image = reader.read_with(cx, |r, _| r.leaf_block[below] - 1);
    // The image at the top of the view.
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

// C105 — the table's running sum equals the direct sum, and the block of a
// position is the one from the block-by-block walk, empty blocks skipped.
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
        // The former walk: we remove the whole blocks that `y` goes past.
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

// Another document takes the window: its table and its list
// are its own, its end is displayed.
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

// A hidden front matter leaves no blank space at the top.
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

// C106 — a jump to a never-drawn leaf shows it in its place from
// the first painted frame, even when badly estimated in its block and above.
#[gpui::test]
fn c106_jump_lands_in_its_first_frame(cx: &mut TestAppContext) {
    let filler = "Un paragraphe de texte.\n\n".repeat(150);
    // Just above, missing images (estimated at 240 px, one line);
    // the target deep in a long paragraph.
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
    // A match, at a third of the view.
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
    // A match at the head of a short paragraph, below overestimated
    // images: the anchoring must leave it below its place.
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
    // A heading, at the top of the view, from the start of the document.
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

// C107 — Shift+→, Shift+← scroll the wide table under the pointer, otherwise
// the first in view, by a third of its width, clamped; out of view, nothing.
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
    // The pointer on the second: only it moves, by a third.
    cx.simulate_mouse_move(tables[1].bounds().center(), None, Modifiers::none());
    cx.simulate_keystrokes("shift-right");
    assert!((x(1) - step).abs() <= 0.5 && x(0) == 0., "sous le pointeur : {} et {}, attendu {step}", x(0), x(1));
    assert_eq!(reader.read_with(cx, |r, _| r.scroll.offset().y), page, "la page a bougé");
    // Clamped at the ends.
    cx.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right shift-right");
    assert!((x(1) - max).abs() <= 0.5, "au bout : {}, attendu {max}", x(1));
    cx.simulate_keystrokes("shift-left shift-left shift-left shift-left shift-left shift-left shift-left");
    assert_eq!(x(1), 0., "au début");
    // The pointer on text: the first table in view.
    let text = reader.read_with(cx, |r, _| r.layouts.iter().flatten().last().unwrap().bounds().center());
    cx.simulate_mouse_move(text, None, Modifiers::none());
    cx.simulate_keystrokes("shift-right");
    assert!((x(0) - step).abs() <= 0.5 && x(1) == 0., "premier en vue : {} et {}", x(0), x(1));
    // The first gone out the top: the second becomes the first in view.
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

// C108 — without a file, the welcome screen and its logo; Ctrl+O asks for a file;
// the choice opens like a drop, cancelling changes nothing, an error
// is reported.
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
    // Cancelled: nothing changes, nothing is reported.
    answer(cx, Ok(None));
    assert_eq!(state(cx), (true, 0), "annulation");
    // The picker failing: the welcome screen stays, the error is reported.
    answer(cx, Err("portail absent".into()));
    assert_eq!(state(cx), (true, 1), "erreur du sélecteur");
    // A file that is not Markdown: refused, and reported.
    answer(cx, Ok(Some(vec![dir.join("notes.txt")])));
    assert_eq!(state(cx), (true, 2), "fichier refusé");
    // A Markdown file: it replaces the welcome screen, with no way back to it.
    answer(cx, Ok(Some(vec![dir.join("choisi.md")])));
    assert!(!reader.read_with(cx, |r, _| r.welcome), "accueil resté");
    assert_eq!(first_leaf(&reader, cx), "Choisi");
    assert!(reader.read_with(cx, |r, _| r.back.is_empty()), "l'accueil est dans l'historique");
}

// C109 — a message is shown in a banner, 4 s after the last one; a
// new one replaces it and restarts the delay.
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
    // 3 s later, another message: it replaces the first one and restarts
    // the delay.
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

// C129 — on reload, each changed block drawn is highlighted for 0.8 s: in view,
// scattered, after the jump of C110; not an intact block, not an identical
// document, not with `flash_edits = false`.
#[gpui::test]
fn c129_reload_flashes_the_changed_blocks(cx: &mut TestAppContext) {
    let body = |changed: &[usize]| -> String {
        (0..80)
            .map(|i| {
                if changed.contains(&i) {
                    format!("Paragraphe {i} modifié.\n\n")
                } else {
                    format!("Paragraphe {i}, un texte assez long pour tenir une ligne entière.\n\n")
                }
            })
            .collect()
    };
    let (reader, cx) = open_doc(cx, &body(&[]));
    let reload = |cx: &mut VisualTestContext, md: String| {
        reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&md)), cx));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    let flash = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.flash.clone());
    let wait = |cx: &mut VisualTestContext, ms: u64| {
        cx.executor().advance_clock(std::time::Duration::from_millis(ms));
        cx.run_until_parked();
    };
    // In view: the changed block alone, drawn with its highlight; its
    // neighbours, intact, have none (never drawn before: their absence counts).
    reload(cx, body(&[2]));
    assert_eq!(flash(cx), [2], "bloc en vue");
    assert!(cx.debug_bounds("flash-2").is_some(), "surlignement non dessiné");
    assert!(cx.debug_bounds("flash-1").is_none() && cx.debug_bounds("flash-3").is_none(), "bloc intact surligné");
    // 0.8 s: still there at 0.75, gone at 0.85.
    wait(cx, 750);
    assert_eq!(flash(cx), [2], "surlignement parti avant 0,8 s");
    wait(cx, 100);
    assert_eq!(flash(cx), Vec::<usize>::new(), "surlignement resté après 0,8 s");
    // Scattered: each one.
    reload(cx, body(&[1, 2, 3]));
    assert_eq!(flash(cx), [1, 3], "dispersées");
    assert!(cx.debug_bounds("flash-1").is_some() && cx.debug_bounds("flash-3").is_some(), "dispersées non dessinées");
    wait(cx, 850);
    // Out of view: after the jump of C110.
    reload(cx, body(&[1, 2, 3, 60]));
    assert_eq!(flash(cx), [60], "après le saut");
    assert!(cx.debug_bounds("flash-60").is_some(), "après le saut, non dessiné");
    wait(cx, 850);
    // A second save during the fading: 0.8 s again from it.
    reload(cx, body(&[1, 2, 3, 60, 61]));
    wait(cx, 500);
    reload(cx, body(&[1, 2, 3, 60, 61, 62]));
    assert_eq!(flash(cx), [62], "second enregistrement");
    wait(cx, 500);
    assert_eq!(flash(cx), [62], "effacé par la minuterie du premier enregistrement");
    wait(cx, 400);
    assert_eq!(flash(cx), Vec::<usize>::new(), "second surlignement resté");
    // An identical document (`:w`): nothing.
    reload(cx, body(&[1, 2, 3, 60, 61, 62]));
    assert_eq!(flash(cx), Vec::<usize>::new(), "document identique surligné");
    // Another document opened during the highlight: it does not carry over.
    reload(cx, body(&[1, 2, 3, 60, 61, 62, 63]));
    assert_eq!(flash(cx), [63], "témoin : surligné avant l'autre document");
    let other = scratch("c129-autre").join("autre.md");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, body(&[])).unwrap();
    reader.update_in(cx, |r, window, cx| r.replace_doc(other.clone(), maud_doc::parse(&body(&[])), window, cx));
    cx.run_until_parked();
    assert_eq!(flash(cx), Vec::<usize>::new(), "surlignement passé à l'autre document");
    // Turned off: nothing.
    reader.update(cx, |r, _| r.config.layout.flash_edits = false);
    reload(cx, body(&[5]));
    assert_eq!(flash(cx), Vec::<usize>::new(), "flash_edits = false ignoré");
}

// C129 — a hidden front matter is not highlighted; control: the paragraph
// changed with it is.
#[gpui::test]
fn c129_hidden_front_matter_is_not_highlighted(cx: &mut TestAppContext) {
    let doc = |title: &str, para: &str| format!("---\ntitre: {title}\n---\n\n{para}\n\nDeux.\n");
    let (reader, cx) = open_doc(cx, &doc("x", "Un."));
    cx.simulate_keystrokes("ctrl-m");
    assert!(!reader.read_with(cx, |r, _| r.front_matter), "front matter visible");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&doc("y", "Un !"))), cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("flash-1").is_some(), "témoin : paragraphe non surligné");
    assert!(cx.debug_bounds("flash-0").is_none(), "front matter caché surligné");
}

// C129 — the tint: the search colour at 0.45, more than half of it halfway.
#[test]
fn c129_flash_tint() {
    let p = &crate::look::LIGHT;
    let found = gpui::rgb(p.found);
    assert_eq!(super::page::flash_tint(p, 0.), gpui::Rgba { a: 0.45, ..found });
    assert!(super::page::flash_tint(p, 0.5).a > 0.45 / 2., "effacé dès mi-course");
    assert_eq!(super::page::flash_tint(p, 1.).a, 0.);
}

// C110 — on reload, the view goes to the change out of view, at
// a third, in one jump; it stays for a change in view, scattered,
// in a hidden front matter, or with tracking off.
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
    // Out of view: the view goes there, at a third, from the first frame.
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
    // In view: nothing moves.
    let here = offset(cx);
    reload(cx, format!("{fm}{}", body(&[60, 61], "modifié")));
    assert!((offset(cx) - here).abs() <= 1., "modification en vue : la vue a bougé");
    // Scattered: nothing moves.
    reload(cx, format!("{fm}{}", body(&[5, 20], "loin")));
    assert!((offset(cx) - here).abs() <= 1., "modifications dispersées : la vue a bougé");
    // Hidden front matter modified: nothing moves.
    reload(cx, format!("---\ntitre: y\n---\n\n{}", body(&[5, 20], "loin")));
    assert!((offset(cx) - here).abs() <= 1., "front matter caché : la vue a bougé");
    // Tracking off: nothing moves.
    reader.update(cx, |r, _| r.config.layout.follow_edits = false);
    reload(
        cx,
        format!("---\ntitre: y\n---\n\n{}", body(&[5, 20], "loin").replace("Paragraphe 5 loin", "Paragraphe 5 coupé")),
    );
    assert!((offset(cx) - here).abs() <= 1., "suivi coupé : la vue a bougé");
}

// C111 — when played, a scenario goes through the keyboard shortcuts, and
// `replace` writes the open file, which reloads.
#[gpui::test]
fn c111_demo_plays_keys_and_edits(cx: &mut TestAppContext) {
    let dir = scratch("demo");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.md");
    std::fs::write(&path, "# Titre\n\nAvant.").unwrap();
    let (reader, cx) = open_doc(cx, "# Titre\n\nAvant.");
    reader.update(cx, |r, cx| r.watch_doc(path.clone(), cx));
    let steps = crate::demo::parse("keys ctrl-t\npause 100\nkeys ctrl-b\nreplace Avant. => Après.").unwrap();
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

// C112 — an installed document replaces in one go the state that depends on it:
// right after a longer reload, before any frame, Enter in the
// search goes to the match; "Copié" is dropped.
#[gpui::test]
fn c112_install_replaces_everything_at_once(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Un mot.\n\n```\ncode\n```");
    reader.update(cx, |r, cx| r.copy_code(1, cx));
    assert!(reader.read_with(cx, |r, _| r.copied.is_some()), "témoin : Copié");
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("mot");
    let longer: String = (0..200).map(|i| format!("Paragraphe {i}.\n\n")).collect::<String>() + "Le dernier mot.";
    // Reload and jump in the same turn, with no frame in between.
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

// C113 — the view holds by the block at its top: the heading that
// precedes it is far above, the blocks between them are measured (forced
// line breaks, which the estimate undercounts); a save elsewhere keeps it
// at the top to the pixel, a zoom step at the same fraction of its height.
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
    // Mid-block, not at an edge: the offset within the block counts.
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
    // Save: one word changed at the end.
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&md.replace("Dernier.", "Dernier mot."))), cx));
    cx.run_until_parked();
    let (ix2, off2) = top(cx);
    assert!(ix2 == ix && (off2 - off).abs() <= 1., "rechargement : ({ix}, {off}) devenu ({ix2}, {off2})");
    // Zoom: same block, same fraction of its height.
    let part = reader.read_with(cx, |r, _| off / r.scroll.block_height(ix));
    cx.simulate_keystrokes("ctrl-=");
    cx.executor().advance_clock(super::ZOOM_SETTLE);
    cx.run_until_parked();
    let (ix3, off3) = top(cx);
    let want = reader.read_with(cx, |r, _| part * r.scroll.block_height(ix));
    assert!(ix3 == ix && (off3 - want).abs() <= 1., "zoom : ({ix}, part {part}) devenu ({ix3}, {off3}), voulu {want}");
}

// C114 — only the last requested load applies: two Alt+← before
// any return go back one document, and the previous one stays behind. A
// reread of a file that was left changes nothing.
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
    // A reread of c.md, already left, arrives late.
    reader.update(cx, |r, cx| r.reload_at((c.clone(), Ok(maud_doc::parse("Ancien contenu."))), cx));
    assert!(first_leaf(&reader, cx).starts_with("b.md"), "la relecture d'un fichier quitté a remplacé l'affiché");
    // Control: the one for b.md applies.
    reader.update(cx, |r, cx| r.reload_at((b.clone(), Ok(maud_doc::parse("Nouveau b."))), cx));
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Nouveau b"), "témoin : la relecture du fichier affiché s'applique");
}

// C12 — a configuration reread live reports its unknown keys.
#[gpui::test]
fn c12_hot_reload_says_unknown_keys(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Texte.");
    reader.update(cx, |r, cx| r.reload(parse_config("[code]\nline_numbrs = true\n"), cx));
    let said = reader.read_with(cx, |r, _| r.said.clone());
    assert!(said.iter().any(|m| m.contains("code.line_numbrs")), "clé inconnue tue : {said:?}");
}

// C47 — without a configuration directory, nothing to watch and nothing to report;
// control: a failure in a directory that exists is reported.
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

// C83 — a document that fits in the window is read in full: 100 %.
#[gpui::test]
fn c83_short_document_reads_100(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "# Court\n\nUne ligne.");
    cx.simulate_keystrokes("ctrl-b");
    cx.run_until_parked();
    let left = reader.read_with(cx, |r, _| r.status_texts().0);
    assert!(left.ends_with("100 %"), "document court : {left}");
}

// C116, C117 — a reread configuration that asks for English: the status
// bar and the messages speak English, without restarting; switched back to
// French, everything comes back.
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

/// What the image clipboard received, in order (C137): its type and bytes.
type Received = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;

/// A document of `dir` whose image clipboard records, or refuses with `fails`.
fn open_images<'a>(
    cx: &'a mut TestAppContext,
    dir: &std::path::Path,
    md: &str,
    fails: Option<&'static str>,
) -> (Entity<Reader>, &'a mut VisualTestContext, Received) {
    cx.update(bind_keys);
    let doc = maud_doc::parse(md);
    let d = dir.to_path_buf();
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    let received = Received::default();
    let r = received.clone();
    reader.update(cx, |reader, _| {
        reader.image_clipboard = std::sync::Arc::new(move |mime: &str, bytes: &[u8]| match fails {
            Some(e) => Err(e.to_string()),
            None => {
                r.lock().unwrap().push((mime.to_string(), bytes.to_vec()));
                Ok(())
            }
        })
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (reader, cx, received)
}

/// Hovers the copy button of the image `key` (top-level block, rank in it),
/// then clicks it.
fn click_copy_image(cx: &mut VisualTestContext, key: &str) {
    let button = copy_button(cx, key).unwrap_or_else(|| panic!("pas de bouton sur l'image {key}"));
    cx.simulate_mouse_move(button.center(), None, Modifiers::none());
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
}

fn copy_button(cx: &mut VisualTestContext, key: &str) -> Option<Bounds<Pixels>> {
    // gpui wants a selector that lives as long as the test.
    let selector: &'static str = Box::leak(format!("copy-image:{key}").into_boxed_str());
    cx.debug_bounds(selector)
}

fn copied_image(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> Option<(usize, usize)> {
    reader.read_with(cx, |r, _| r.copied_image)
}

/// The button is in the image's top right corner, not the column's.
fn in_corner(button: Bounds<Pixels>, image: Bounds<Pixels>, what: &str) {
    assert!(
        button.right() <= image.right() + px(1.)
            && button.right() > image.right() - px(20.)
            && button.top() < image.top() + px(10.),
        "bouton hors du coin haut droit de l'image {what} : {button:?} / {image:?}"
    );
}

// C137 — a displayed local image has a "Copier" button in its corner, centred
// image included; the click hands the file's bytes, as they are, to the
// clipboard with their type, and the button says "Copié" for 1.5 s. Each
// occurrence has its own button, same source twice included. An image C39
// refuses has none. C141 — the click leaves the selection as it was.
#[gpui::test]
fn c137_copy_button_on_images(cx: &mut TestAppContext) {
    let dir = scratch("copy-images");
    let red = png(40, 20);
    std::fs::write(dir.join("a.png"), &red).unwrap();
    std::fs::write(dir.join("c.png"), png(40, 20)).unwrap();
    let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0pas vraiment".to_vec();
    std::fs::write(dir.join("photo.png"), &jpeg).unwrap();
    std::fs::create_dir(dir.join("dossier")).unwrap();
    // Blocks: 0 text, 1 a.png, 2 photo, 3 refused, 4 centred, 5 a.png again.
    let md = "Avant.\n\n![a](a.png)\n\n![photo](photo.png)\n\n![dossier](dossier)\n\n<p align=\"center\"><img src=\"c.png\"></p>\n\n![a](a.png)\n\nFin.";
    let (reader, cx, received) = open_images(cx, &dir, md, None);
    let image = cx.debug_bounds("image:a.png").expect("image dessinée");
    in_corner(copy_button(cx, "1.0").expect("pas de bouton sur l'image"), image, "a.png");
    let centred = cx.debug_bounds("image:c.png").expect("image centrée dessinée");
    in_corner(copy_button(cx, "4.0").expect("pas de bouton sur l'image centrée"), centred, "centrée");
    assert!(copy_button(cx, "3.0").is_none(), "bouton sur une image refusée (C39)");
    cx.simulate_keystrokes("ctrl-a");
    let selection = reader.read_with(cx, |r, _| r.selection.clone());
    click_copy_image(cx, "1.0");
    {
        let got = received.lock().unwrap();
        let sizes: Vec<_> = got.iter().map(|(m, b)| (m.clone(), b.len())).collect();
        assert!(
            got.len() == 1 && got[0].0 == "image/png" && got[0].1 == red,
            "type ou octets de l'image PNG : {sizes:?}, attendu {}",
            red.len()
        );
    }
    assert_eq!(reader.read_with(cx, |r, _| r.selection.clone()), selection, "le clic a touché à la sélection (C141)");
    assert_eq!(copied_image(&reader, cx), Some((1, 0)), "« Copié » jamais dit");
    cx.executor().advance_clock(super::COPIED_FOR);
    cx.run_until_parked();
    assert_eq!(copied_image(&reader, cx), None, "« Copié » laissé");
    click_copy_image(cx, "2.0");
    let last = received.lock().unwrap().last().map(|(m, b)| (m.clone(), *b == jpeg));
    assert_eq!(last, Some(("image/jpeg".to_string(), true)), "type pris de l'extension, ou octets changés");
    click_copy_image(cx, "5.0");
    assert_eq!(received.lock().unwrap().len(), 3, "le bouton de la seconde a.png n'a rien copié");
    assert_eq!(copied_image(&reader, cx), Some((5, 0)), "« Copié » pas sur la seconde a.png seule");
    assert!(reader.read_with(cx, |r, _| r.said.is_empty()), "message alors que la copie a réussi");
    std::fs::remove_dir_all(&dir).ok();
}

// C137 — the labels of an image's button.
#[test]
fn c137_copy_labels() {
    assert_eq!(super::copy_label(false, false), "Copier");
    assert_eq!(super::copy_label(false, true), "Copier");
    assert_eq!(super::copy_label(true, false), "Copié");
    assert_eq!(super::copy_label(true, true), "Adresse copiée");
}

// C137 — one button at a time says "Copié": a code block's, or an image's.
#[gpui::test]
fn c137_one_copied_at_a_time(cx: &mut TestAppContext) {
    let dir = scratch("copy-one");
    std::fs::write(dir.join("a.png"), png(4, 3)).unwrap();
    let (reader, cx, _) = open_images(cx, &dir, "```\ncode\n```\n\n![a](a.png)\n\nFin.", None);
    let code = cx.debug_bounds("copy-0").expect("bouton du bloc de code");
    cx.simulate_mouse_move(code.center(), None, Modifiers::none());
    cx.simulate_click(code.center(), Modifiers::none());
    cx.run_until_parked();
    click_copy_image(cx, "1.0");
    assert_eq!(reader.read_with(cx, |r, _| r.copied), None, "le bloc de code dit encore « Copié »");
    cx.simulate_mouse_move(code.center(), None, Modifiers::none());
    cx.simulate_click(code.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(copied_image(&reader, cx), None, "l'image dit encore « Copié »");
    std::fs::remove_dir_all(&dir).ok();
}

// C138 — in the dark theme, the copied image is the one shown: the dark
// source of the HTML.
#[gpui::test]
fn c138_copy_follows_the_theme(cx: &mut TestAppContext) {
    let dir = scratch("copy-dark");
    std::fs::write(dir.join("a.png"), png(4, 3)).unwrap();
    let dark = png(6, 5);
    std::fs::write(dir.join("a-dark.png"), &dark).unwrap();
    let md = "<picture>\n<source media=\"(prefers-color-scheme: dark)\" srcset=\"a-dark.png\">\n<img src=\"a.png\">\n</picture>\n\nFin.";
    let (reader, cx, received) = open_images(cx, &dir, md, None);
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    click_copy_image(cx, "0.0");
    let dark_sent = received.lock().unwrap().first().map(|(_, b)| *b == dark);
    assert_eq!(dark_sent, Some(true), "image claire copiée en thème sombre");
    std::fs::remove_dir_all(&dir).ok();
}

// C139 — a remote image's button copies its address as text, and says
// "Adresse copiée"; a local image of the same document copies its bytes.
#[gpui::test]
fn c139_remote_image_copies_its_address(cx: &mut TestAppContext) {
    let dir = scratch("copy-remote");
    std::fs::write(dir.join("a.png"), png(4, 3)).unwrap();
    let url = "https://example.org/logo.png";
    let md = format!("![logo]({url})\n\n![a](a.png)\n\nFin.");
    let (reader, cx, received) = open_images(cx, &dir, &md, None);
    click_copy_image(cx, "0.0");
    assert_eq!(clipboard(cx).as_deref(), Some(url), "adresse non copiée");
    assert_eq!(copied_image(&reader, cx), Some((0, 0)), "« Adresse copiée » jamais dit");
    assert!(received.lock().unwrap().is_empty(), "une image distante est partie en octets");
    click_copy_image(cx, "1.0");
    assert_eq!(received.lock().unwrap().len(), 1, "témoin : l'image locale n'est pas partie");
    std::fs::remove_dir_all(&dir).ok();
}

// C140 — when the image cannot go (wl-copy in error, file gone since it was
// shown), the click copies the file's path as text, and a message says so.
#[gpui::test]
fn c140_image_that_cannot_go_copies_its_path(cx: &mut TestAppContext) {
    let dir = scratch("copy-fails");
    std::fs::write(dir.join("a.png"), png(4, 3)).unwrap();
    let (reader, cx, _) = open_images(cx, &dir, "![a](a.png)\n\nFin.", Some("wl-copy: introuvable"));
    click_copy_image(cx, "0.0");
    let path = dir.join("a.png").display().to_string();
    assert_eq!(clipboard(cx), Some(path.clone()), "chemin non copié");
    let said = reader.read_with(cx, |r, _| r.said.clone());
    assert!(
        said.iter().any(|m| m.contains("wl-copy: introuvable") && m.contains(&path)),
        "aucun message qui dise la cause et le chemin : {said:?}"
    );
    assert_eq!(copied_image(&reader, cx), None, "« Copié » dit alors que l'image n'est pas partie");
    std::fs::remove_dir_all(&dir).ok();
}

// C140 — an image whose file is gone since it was shown does not go either.
#[gpui::test]
fn c140_vanished_image_says_so(cx: &mut TestAppContext) {
    let dir = scratch("copy-vanished");
    std::fs::write(dir.join("a.png"), png(4, 3)).unwrap();
    let (reader, cx, received) = open_images(cx, &dir, "![a](a.png)\n\nFin.", None);
    assert!(copy_button(cx, "0.0").is_some(), "pas de bouton sur l'image");
    // Gone between the frame and the click: the click handler, called directly.
    std::fs::remove_file(dir.join("a.png")).unwrap();
    reader.update(cx, |r, cx| r.copy_image((0, 0), "a.png".into(), cx));
    cx.run_until_parked();
    let said = reader.read_with(cx, |r, _| r.said.clone());
    assert!(received.lock().unwrap().is_empty(), "un fichier disparu est parti");
    assert!(said.iter().any(|m| m.contains("fichier illisible")), "fichier disparu sans message : {said:?}");
    assert_eq!(clipboard(cx), Some(dir.join("a.png").display().to_string()), "chemin non copié");
    std::fs::remove_dir_all(&dir).ok();
}

/// A reader on `a.md` of `dir`, the files `ahead` waiting in its history as
/// on the command line (C146).
fn open_files<'a>(
    cx: &'a mut TestAppContext,
    dir: &std::path::Path,
    ahead: &[&str],
) -> (Entity<Reader>, &'a mut VisualTestContext) {
    let first = dir.join("a.md");
    let (reader, cx) = open_doc(cx, &std::fs::read_to_string(&first).unwrap());
    let ahead: Vec<_> = ahead.iter().map(|n| dir.join(n)).collect();
    reader.update(cx, |r, cx| {
        r.dir = dir.to_path_buf();
        r.watch_doc(first.clone(), cx);
        r.queue_ahead(ahead, cx);
    });
    cx.run_until_parked();
    (reader, cx)
}

fn position(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> Option<(usize, usize)> {
    reader.read_with(cx, |r, _| r.place_shown)
}

/// Three documents, each starting with its name.
fn three_files(name: &str) -> std::path::PathBuf {
    let dir = scratch(name);
    for (file, text) in [("a.md", "Doc A, vers [le suivant](b.md)."), ("b.md", "Doc B."), ("c.md", "Doc C.")] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    dir
}

// C146 — the other files of the command line wait ahead in the history:
// Alt+→ opens them in order, Alt+← comes back. C147 — each change of
// document shows "k/n" in the centre for 1.2 s, k from the oldest.
#[gpui::test]
fn c146_command_line_files_fill_the_history(cx: &mut TestAppContext) {
    let dir = three_files("c146");
    let (reader, cx) = open_files(cx, &dir, &["b.md", "c.md"]);
    assert_eq!(super::POSITION_FOR, std::time::Duration::from_millis(1200), "durée de l'indicateur");
    assert_eq!(position(&reader, cx), Some((1, 3)), "« 1/3 » absent au lancement");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (veil, label) = (cx.debug_bounds("position-veil").unwrap(), cx.debug_bounds("position-label").unwrap());
    let window = cx.update(|window, _| window.viewport_size());
    assert_eq!(veil.size, window, "l'indicateur ne se centre pas sur la page");
    assert!(
        (label.center().x - veil.center().x).abs() <= px(1.) && (label.center().y - veil.center().y).abs() <= px(1.),
        "indicateur hors du centre : {label:?} / {veil:?}"
    );
    assert!(label.size.height < px(100.), "indicateur étiré sur la page, pas une étiquette : {label:?}");
    assert_eq!(super::place_text(1, 3), "1/3", "texte de l'indicateur");
    cx.executor().advance_clock(super::POSITION_FOR - std::time::Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(position(&reader, cx), Some((1, 3)), "indicateur effacé avant 1,2 s");
    cx.executor().advance_clock(std::time::Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(position(&reader, cx), None, "indicateur jamais effacé");
    cx.simulate_keystrokes("alt-right");
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc B"), "Alt+→ n'a pas ouvert le deuxième fichier");
    assert_eq!(position(&reader, cx), Some((2, 3)));
    cx.simulate_keystrokes("alt-right");
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc C"), "Alt+→ n'a pas ouvert le troisième fichier");
    assert_eq!(position(&reader, cx), Some((3, 3)));
    cx.simulate_keystrokes("alt-left");
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc B"), "Alt+← n'est pas revenu au deuxième");
    assert_eq!(position(&reader, cx), Some((2, 3)));
    // Table and bar open: centred on the page only.
    cx.simulate_keystrokes("ctrl-t ctrl-b alt-right");
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (veil, bar) = (cx.debug_bounds("position-veil").unwrap(), cx.debug_bounds("status").unwrap());
    assert_eq!(veil.left(), px(super::TOC_WIDTH), "indicateur centré sur la table : {veil:?}");
    assert_eq!(veil.bottom(), bar.top(), "indicateur centré sur la barre : {veil:?} / {bar:?}");
    let label = cx.debug_bounds("position-label").unwrap();
    assert!((label.center().x - veil.center().x).abs() <= px(1.), "indicateur hors du centre de la page");
    std::fs::remove_dir_all(&dir).ok();
}

// C148 — a single document: no indicator, neither at launch nor on reload.
#[gpui::test]
fn c148_single_document_shows_nothing(cx: &mut TestAppContext) {
    let dir = three_files("c148");
    let (reader, cx) = open_files(cx, &dir, &[]);
    assert_eq!(position(&reader, cx), None, "indicateur pour un seul document");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse("Doc A modifié.")), cx));
    cx.run_until_parked();
    assert_eq!(position(&reader, cx), None, "indicateur après un rechargement");
    std::fs::remove_dir_all(&dir).ok();
}

// C148 — a reload never shows the indicator, two documents in memory
// included.
#[gpui::test]
fn c148_reload_shows_nothing(cx: &mut TestAppContext) {
    let dir = three_files("c148-reload");
    let (reader, cx) = open_files(cx, &dir, &["b.md"]);
    cx.executor().advance_clock(super::POSITION_FOR);
    cx.run_until_parked();
    assert_eq!(position(&reader, cx), None, "témoin : indicateur effacé");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse("Doc A modifié.")), cx));
    cx.run_until_parked();
    assert_eq!(position(&reader, cx), None, "indicateur après un rechargement");
    std::fs::remove_dir_all(&dir).ok();
}

// C149 — following a link with files waiting ahead forgets them, as a
// browser does: "2/2".
#[gpui::test]
fn c149_link_forgets_the_files_ahead(cx: &mut TestAppContext) {
    let dir = three_files("c149");
    let (reader, cx) = open_files(cx, &dir, &["b.md", "c.md"]);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let p = on_text(&reader, cx, 0, "suivant");
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc B"), "témoin : lien suivi");
    assert_eq!(position(&reader, cx), Some((2, 2)), "l'avant n'a pas été oublié");
    std::fs::remove_dir_all(&dir).ok();
}

// C151 — close changes start the delay again: the last "k/n" stays its whole
// duration.
#[gpui::test]
fn c151_close_changes_restart_the_delay(cx: &mut TestAppContext) {
    let dir = three_files("c151");
    let (reader, cx) = open_files(cx, &dir, &["b.md", "c.md"]);
    let part = std::time::Duration::from_millis(800);
    cx.executor().advance_clock(part);
    cx.simulate_keystrokes("alt-right");
    cx.run_until_parked();
    cx.executor().advance_clock(part);
    cx.run_until_parked();
    assert_eq!(position(&reader, cx), Some((2, 3)), "indicateur effacé par le délai du précédent");
    std::fs::remove_dir_all(&dir).ok();
}

// C152 — a document of the history that no longer reads when reached is
// named and leaves the history: the next one stays within reach.
#[gpui::test]
fn c152_unreadable_document_leaves_the_history(cx: &mut TestAppContext) {
    let dir = three_files("c152");
    std::fs::write(dir.join("image.md"), b"\x89PNG\r\n\x1a\n\xff\xfe").unwrap();
    let (reader, cx) = open_files(cx, &dir, &["image.md", "c.md"]);
    assert_eq!(position(&reader, cx), Some((1, 3)), "témoin : trois documents");
    cx.simulate_keystrokes("alt-right");
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc A"), "le document affiché a changé");
    let said = reader.read_with(cx, |r, _| r.said.clone());
    assert!(said.iter().any(|m| m.contains("image.md")), "document illisible non nommé : {said:?}");
    assert_eq!(position(&reader, cx), Some((1, 2)), "« k/n » non recompté");
    cx.simulate_keystrokes("alt-right");
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc C"), "le document suivant n'est plus accessible");
    std::fs::remove_dir_all(&dir).ok();
}

fn designated(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> Option<(usize, usize)> {
    reader.read_with(cx, |r, _| r.designated.as_ref().map(|(key, _)| *key))
}

/// Clicks the middle of the image `src`, away from its copy button.
fn click_image(cx: &mut VisualTestContext, src: &str) {
    let selector: &'static str = Box::leak(format!("image:{src}").into_boxed_str());
    let image = cx.debug_bounds(selector).unwrap_or_else(|| panic!("image {src} non dessinée"));
    cx.simulate_click(image.center(), Modifiers::none());
    cx.run_until_parked();
}

// C142 — a click designates an image, with an outline over it; Ctrl+C then
// copies the image as the button does, not the text selection.
#[gpui::test]
fn c142_click_designates_an_image_for_ctrl_c(cx: &mut TestAppContext) {
    let dir = scratch("designate");
    let red = png(200, 100);
    std::fs::write(dir.join("a.png"), &red).unwrap();
    let (reader, cx, received) = open_images(cx, &dir, "Avant.\n\n![a](a.png)\n\nFin.", None);
    cx.simulate_keystrokes("ctrl-a");
    click_image(cx, "a.png");
    assert_eq!(designated(&reader, cx), Some((1, 0)), "le clic n'a pas désigné l'image");
    assert!(reader.read_with(cx, |r, _| r.selection.is_empty()), "le clic sur l'image a laissé une sélection");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (outline, image) =
        (cx.debug_bounds("designated:1.0").expect("contour absent"), cx.debug_bounds("image:a.png").unwrap());
    assert_eq!(outline, image, "le contour n'entoure pas l'image");
    cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
    cx.simulate_keystrokes("ctrl-c");
    cx.run_until_parked();
    let sent = received.lock().unwrap().first().map(|(m, b)| (m.clone(), *b == red));
    assert_eq!(sent, Some(("image/png".to_string(), true)), "Ctrl+C n'a pas copié l'image");
    assert_eq!(clipboard(cx).as_deref(), Some("avant"), "Ctrl+C a copié du texte");
    std::fs::remove_dir_all(&dir).ok();
}

// C142 — the same fallback as the button: an image that cannot go copies its
// path, with a message.
#[gpui::test]
fn c142_designated_image_has_the_buttons_fallback(cx: &mut TestAppContext) {
    let dir = scratch("designate-fails");
    std::fs::write(dir.join("a.png"), png(200, 100)).unwrap();
    let (reader, cx, _) = open_images(cx, &dir, "![a](a.png)\n\nFin.", Some("wl-copy: introuvable"));
    click_image(cx, "a.png");
    cx.simulate_keystrokes("ctrl-c");
    cx.run_until_parked();
    assert_eq!(clipboard(cx), Some(dir.join("a.png").display().to_string()), "repli du bouton absent");
    assert!(reader.read_with(cx, |r, _| !r.said.is_empty()), "repli sans message");
    std::fs::remove_dir_all(&dir).ok();
}

// C143 — a click elsewhere, Escape, or a reload that changes the document
// release the image; Ctrl+C copies the text again. Escape first closes the
// sheet and the search. Scrolling keeps it; an identical reload too.
#[gpui::test]
fn c143_releasing_the_designated_image(cx: &mut TestAppContext) {
    let dir = scratch("release");
    std::fs::write(dir.join("a.png"), png(200, 100)).unwrap();
    let md = "Avant le texte.\n\n![a](a.png)\n\nFin.";
    let (reader, cx, received) = open_images(cx, &dir, md, None);
    // Scrolling keeps it.
    click_image(cx, "a.png");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(designated(&reader, cx), Some((1, 0)), "témoin : le défilement l'a relâchée");
    // A click elsewhere releases it; Ctrl+C copies the text again.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let p = on_text(&reader, cx, 0, "texte");
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(designated(&reader, cx), None, "le clic ailleurs ne l'a pas relâchée");
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    cx.run_until_parked();
    assert!(clipboard(cx).is_some_and(|t| t.contains("Avant le texte")), "Ctrl+C ne copie plus le texte");
    assert!(received.lock().unwrap().is_empty(), "l'image relâchée est partie");
    // Escape: the search first, then the image.
    click_image(cx, "a.png");
    cx.simulate_keystrokes("ctrl-f escape");
    assert!(reader.read_with(cx, |r, _| r.search.is_none()), "Échap n'a pas fermé la recherche");
    assert_eq!(designated(&reader, cx), Some((1, 0)), "Échap a relâché l'image en fermant la recherche");
    cx.simulate_keystrokes("ctrl-h escape");
    assert_eq!(designated(&reader, cx), Some((1, 0)), "Échap a relâché l'image en fermant la fiche");
    cx.simulate_keystrokes("escape");
    assert_eq!(designated(&reader, cx), None, "Échap ne l'a pas relâchée");
    // An identical reload keeps it; a changed one releases it.
    click_image(cx, "a.png");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(md)), cx));
    cx.run_until_parked();
    assert_eq!(designated(&reader, cx), Some((1, 0)), "un rechargement identique l'a relâchée");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse("Autre chose.\n\nFin.")), cx));
    cx.run_until_parked();
    assert_eq!(designated(&reader, cx), None, "le rechargement a gardé une image disparue");
    std::fs::remove_dir_all(&dir).ok();
}

// C143 — Ctrl+A and a change of theme release the designated image: Ctrl+C
// copies the text chosen after, never a source shown before the theme.
#[gpui::test]
fn c143_select_all_and_theme_release(cx: &mut TestAppContext) {
    let dir = scratch("release-more");
    std::fs::write(dir.join("a.png"), png(200, 100)).unwrap();
    let (reader, cx, received) = open_images(cx, &dir, "Avant le texte.\n\n![a](a.png)\n\nFin.", None);
    click_image(cx, "a.png");
    assert_eq!(designated(&reader, cx), Some((1, 0)), "témoin : image désignée");
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    cx.run_until_parked();
    assert_eq!(designated(&reader, cx), None, "Ctrl+A ne l'a pas relâchée");
    assert!(clipboard(cx).is_some_and(|t| t.contains("Avant le texte")), "Ctrl+C n'a pas copié le texte choisi");
    assert!(received.lock().unwrap().is_empty(), "l'image est partie après Ctrl+A");
    click_image(cx, "a.png");
    cx.simulate_keystrokes("ctrl-i");
    assert_eq!(designated(&reader, cx), None, "Ctrl+I ne l'a pas relâchée");
    std::fs::remove_dir_all(&dir).ok();
}

// C143 — another document releases the designated image; C142 — of two
// images, only the designated one has the outline and goes.
#[gpui::test]
fn c143_another_document_and_the_right_image(cx: &mut TestAppContext) {
    let dir = scratch("release-doc");
    let (small, big) = (png(4, 3), png(200, 100));
    std::fs::write(dir.join("a.png"), &small).unwrap();
    std::fs::write(dir.join("b.png"), &big).unwrap();
    std::fs::write(dir.join("a.md"), "![a](a.png)\n\n![b](b.png)\n\nFin.").unwrap();
    std::fs::write(dir.join("b.md"), "![a](a.png)\n\n![b](b.png)\n\nDoc B.").unwrap();
    let (reader, cx) = open_files(cx, &dir, &["b.md"]);
    let received = Received::default();
    let r = received.clone();
    reader.update(cx, |reader, _| {
        reader.image_clipboard = std::sync::Arc::new(move |mime: &str, bytes: &[u8]| {
            r.lock().unwrap().push((mime.to_string(), bytes.to_vec()));
            Ok(())
        })
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    click_image(cx, "b.png");
    assert_eq!(designated(&reader, cx), Some((1, 0)), "la seconde image n'est pas désignée");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("designated:1.0"), cx.debug_bounds("image:b.png"), "contour hors de l'image désignée");
    assert!(cx.debug_bounds("designated:0.0").is_none(), "contour sur une image non désignée");
    cx.simulate_keystrokes("ctrl-c");
    cx.run_until_parked();
    assert!(received.lock().unwrap().first().is_some_and(|(_, b)| *b == big), "pas les octets de l'image désignée");
    // Alt+→: another document, the same keys; released.
    cx.simulate_keystrokes("alt-right");
    cx.run_until_parked();
    assert!(
        reader.read_with(cx, |r, _| r.doc.text(r.doc.leaves.len() - 1).content.starts_with("Doc B")),
        "témoin : Doc B"
    );
    assert_eq!(designated(&reader, cx), None, "un autre document l'a gardée");
    std::fs::remove_dir_all(&dir).ok();
}

// C142 — a remote image is designated too; Ctrl+C copies its address, as its
// button does.
#[gpui::test]
fn c142_remote_image_designated_copies_its_address(cx: &mut TestAppContext) {
    let dir = scratch("designate-remote");
    let url = "https://example.org/logo.png";
    let (reader, cx, received) =
        open_images(cx, &dir, &format!("![le logo du projet, servi de loin]({url})\n\nFin."), None);
    // Shown by its alternative text, away from its button.
    let frame = cx.debug_bounds("image-frame:0.0").expect("image distante non dessinée");
    cx.simulate_click(gpui::point(frame.left() + px(2.), frame.bottom() - px(2.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(designated(&reader, cx), Some((0, 0)), "l'image distante n'est pas désignée");
    cx.simulate_keystrokes("ctrl-c");
    cx.run_until_parked();
    assert_eq!(clipboard(cx).as_deref(), Some(url), "adresse non copiée");
    assert!(received.lock().unwrap().is_empty(), "une image distante est partie en octets");
    std::fs::remove_dir_all(&dir).ok();
}

/// A vault in a scratch folder: `.obsidian/` and the files `(path, content)`.
fn vault(name: &str, files: &[(&str, &[u8])]) -> std::path::PathBuf {
    let root = scratch(name);
    std::fs::create_dir_all(root.join(".obsidian")).unwrap();
    for (rel, content) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    root
}

/// The document `rel` of a vault, opened as Maud opens a file.
fn open_in_vault<'a>(
    cx: &'a mut TestAppContext,
    root: &std::path::Path,
    rel: &str,
) -> (Entity<Reader>, &'a mut VisualTestContext) {
    cx.update(bind_keys);
    let path = root.join(rel);
    let doc = crate::vault::parse_at(&path, &std::fs::read_to_string(&path).unwrap());
    let dir = path.parent().unwrap().to_path_buf();
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, dir, Config::default(), fonts(), window, cx));
    reader.update(cx, |r, cx| r.watch_doc(path, cx));
    show_pictures(cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (reader, cx)
}

// C155, C158, C161 — a click on `[[name]]` opens the note of that name,
// wherever it is in the vault, read in Obsidian's flavor too, and Alt+← comes
// back; a hand shows over it; a note that is not there opens nothing and a
// message names it; another file is not read, and a message says so.
#[gpui::test]
fn c155_wikilink_opens_the_note_of_the_vault(cx: &mut TestAppContext) {
    let root = vault(
        "wikilink",
        &[
            ("index.md", b"Voir [[Cible]], [[Absente]] ou [[rapport.pdf]].\n\nFin."),
            ("sous/dossier/cible.md", b"Doc cible, vers [[index]]."),
            ("rapport.pdf", b"%PDF-1.4"),
        ],
    );
    let (reader, cx) = open_in_vault(cx, &root, "index.md");
    let said = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| r.said.clone());
    let p = on_text(&reader, cx, 0, "Absente");
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Voir"), "une note absente a ouvert un document");
    assert!(said(cx).iter().any(|m| m.contains("Absente")), "note absente non nommée : {:?}", said(cx));
    let p = on_text(&reader, cx, 0, "rapport");
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Voir"), "le PDF a été lu comme une note");
    assert!(said(cx).iter().any(|m| m.contains("rapport.pdf") && m.contains("notes")), "clic muet : {:?}", said(cx));
    let p = on_text(&reader, cx, 0, "Cible");
    cx.simulate_mouse_move(p, None, Modifiers::none());
    assert_eq!(reader.read_with(cx, |r, _| r.cursor.get()), gpui::CursorStyle::PointingHand, "pas de main");
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Doc cible"), "[[Cible]] n'a pas ouvert la note");
    let link = reader.read_with(cx, |r, _| r.doc.text(0).spans.iter().find_map(|s| s.style.link.clone()));
    assert_eq!(link.as_deref(), Some("wiki:index"), "la note ouverte a perdu la saveur Obsidian");
    cx.simulate_keystrokes("alt-left");
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Voir"), "Alt+← n'est pas revenu");
    std::fs::remove_dir_all(&root).ok();
}

// C157 — `[[note#A heading]]` opens the note at that heading.
#[gpui::test]
fn c157_wikilink_opens_at_its_heading(cx: &mut TestAppContext) {
    let long = format!("Ici.\n\n{}## Plus bas\n\nLà.\n\n{}", sections(12, ""), sections(10, "Fin.\n\n"));
    let root =
        vault("wiki-anchor", &[("index.md", b"Vers [[longue#Plus bas]].\n\nFin."), ("longue.md", long.as_bytes())]);
    let (reader, cx) = open_in_vault(cx, &root, "index.md");
    let p = on_text(&reader, cx, 0, "longue");
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(first_leaf(&reader, cx).starts_with("Ici"), "la note n'est pas ouverte");
    let at = heading_offset(&reader, cx, "plus-bas");
    assert!(at.abs() <= px(1.), "ancre : « Plus bas » à {at:?} du haut");
    std::fs::remove_dir_all(&root).ok();
}

// C154 — a reloaded configuration that changes the flavor reads the displayed
// document again.
#[gpui::test]
fn c154_reloaded_flavor_reads_the_document_again(cx: &mut TestAppContext) {
    let dir = scratch("reflavor");
    std::fs::write(dir.join("doc.md"), "Voir [[x]].").unwrap();
    let (reader, cx) = open_in_vault(cx, &dir, "doc.md");
    let link = |cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| r.doc.text(0).spans.iter().find_map(|s| s.style.link.clone()))
    };
    assert_eq!(link(cx), None, "témoin : hors coffre, du texte");
    let mut config = Config::default();
    config.obsidian.flavor = crate::config::FlavorChoice::Obsidian;
    reader.update(cx, |r, cx| r.reload(Ok((config, Vec::new())), cx));
    cx.run_until_parked();
    assert_eq!(link(cx).as_deref(), Some("wiki:x"), "document non relu dans la nouvelle saveur");
    std::fs::remove_dir_all(&dir).ok();
}

// C159 — `![[photo.png|120]]` shows the image found in the vault, 120 px wide.
#[gpui::test]
fn c159_embedded_image_of_the_vault(cx: &mut TestAppContext) {
    let photo = png(400, 200);
    let root = vault("embed", &[("notes/index.md", b"![[photo.png|120]]\n\nFin."), ("pieces/photo.png", &photo)]);
    let (reader, cx) = open_in_vault(cx, &root, "notes/index.md");
    let src = reader.read_with(cx, |r, _| match &r.doc.blocks[0] {
        maud_doc::Block::Image { src, .. } => src.clone(),
        other => panic!("une image attendue : {other:?}"),
    });
    assert_eq!(src, root.join("pieces/photo.png").display().to_string(), "image non trouvée dans le coffre");
    let selector: &'static str = Box::leak(format!("image:{src}").into_boxed_str());
    let image = cx.debug_bounds(selector).expect("image non dessinée");
    assert_eq!(image.size.width, px(120.), "largeur |120 ignorée");
    assert_eq!(image.size.height, px(60.), "ratio non gardé");
    std::fs::remove_dir_all(&root).ok();
}

// C164 — highlighted text is painted on the highlight colour, softer than a
// search match; selected, the selection's.
#[test]
fn c164_highlight_has_its_colour() {
    let marked = Style { highlight: true, ..Style::default() };
    let l = look(&Config::default());
    let bg = |s: &Style, on| run(3, s, FontWeight::NORMAL, on, LIGHT.ink, &"Inter".into(), &l).background_color;
    assert_eq!(bg(&marked, false), Some(rgb(LIGHT.mark).into()), "surlignage sans couleur");
    assert_ne!(LIGHT.mark, LIGHT.found, "surlignage confondu avec une recherche");
    assert_ne!(crate::look::DARK.mark, crate::look::DARK.found, "surlignage confondu avec une recherche, en sombre");
    let both = Style { highlight: true, code: true, ..Style::default() };
    assert_eq!(bg(&both, false), Some(rgb(LIGHT.code_background).into()), "surlignage avant le code");
    assert_eq!(bg(&marked, true), Some(rgb(LIGHT.selection).into()), "sélection masquée par le surlignage");
}

// C166 — Ctrl+L enters the reading mode and leaves it: same document, not read
// again, same section at the top; the look comes back exactly, that of the
// configuration and at the current zoom.
#[gpui::test]
fn c166_ctrl_l_toggles_the_reading_mode(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &sections(20, ""));
    let config = "[fonts.body]\nfamily = \"Noto Serif\"\nsize = 15\n[layout]\nline_height = 1.4\n";
    reader.update(cx, |r, cx| r.reload(parse_config(config), cx));
    cx.simulate_keystrokes("ctrl-=");
    settle(cx);
    let s5 = heading_offset(&reader, cx, "section-5");
    reader.update(cx, |r, cx| {
        r.scroll.set_offset(point(px(0.), -(s5 + px(40.))));
        cx.notify();
    });
    cx.run_until_parked();
    let at_top = heading_offset(&reader, cx, "section-5");
    let state = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| (r.look.clone(), r.base.clone(), r.doc_gen));
    let (look, base, doc) = state(cx);
    assert_eq!((look.body.as_ref(), look.body_size), ("Noto Serif", 16.5), "témoin : configuration et zoom");

    cx.simulate_keystrokes("ctrl-l");
    settle(cx);
    let (reading, _, doc_reading) = state(cx);
    assert_eq!((reading.body.as_ref(), reading.body_size), ("Atkinson Hyperlegible Next", 22.));
    assert_eq!(doc_reading, doc, "document relu");
    let moved = heading_offset(&reader, cx, "section-5") - at_top;
    assert!(moved.abs() < px(1.), "section déplacée à l'entrée : {moved:?}");

    cx.simulate_keystrokes("ctrl-l");
    settle(cx);
    assert_eq!(state(cx), (look, base, doc), "l'aspect d'avant n'est pas rendu");
    let moved = heading_offset(&reader, cx, "section-5") - at_top;
    assert!(moved.abs() < px(1.), "section déplacée à la sortie : {moved:?}");
}

// C166, C167 — what the window paints: heading, body and code in the embedded
// families, in the ink of the reading palette.
#[gpui::test]
fn c167_window_paints_the_embedded_families(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "# Titre\n\nTexte.\n\n```\ncode\n```");
    cx.simulate_keystrokes("ctrl-l");
    cx.run_until_parked();
    let families = [0, 1, 2].map(|leaf| drawn(&reader, cx, leaf)[0].font.family.to_string());
    assert_eq!(families, ["Atkinson Hyperlegible Next", "Atkinson Hyperlegible Next", "Atkinson Hyperlegible Mono"]);
    assert_eq!(drawn(&reader, cx, 1)[0].color, rgb(READING_LIGHT.ink).into());
}

// C168 — the zoom applies in the reading mode, and on what is drawn.
#[gpui::test]
fn c168_zoom_applies_in_the_reading_mode(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    cx.simulate_keystrokes("ctrl-l");
    cx.run_until_parked();
    assert_eq!(line_and_width(&reader, cx, 1).0, px(20. * 1.8));
    cx.simulate_keystrokes("ctrl-=");
    settle(cx);
    assert_eq!(reader.read_with(cx, |r, _| (r.look.body_size, r.look.code_size)), (22., 19.25));
    assert_eq!(line_and_width(&reader, cx, 1).0, px(22. * 1.8));
}

// C169 — in the reading mode, emphasis is upright and bold, and an image's
// alternative text upright; control: both in italics otherwise.
#[gpui::test]
fn c169_no_italics_in_the_reading_mode(cx: &mut TestAppContext) {
    use gpui::{FontStyle, Styled};
    let (reader, cx) = open_doc(cx, "Un *mot* ici.");
    let face = |cx: &mut VisualTestContext| {
        let f = drawn(&reader, cx, 0)[1].font.clone();
        (f.style, f.weight)
    };
    let alt = |cx: &mut VisualTestContext| {
        let italics = reader.read_with(cx, |r, _| !r.look.reading);
        super::alt_text("x", 0, italics).text_style().as_ref().and_then(|s| s.font_style)
    };
    assert_eq!(face(cx), (FontStyle::Italic, FontWeight::NORMAL), "témoin : italique");
    assert_eq!(alt(cx), Some(FontStyle::Italic), "témoin : alternative en italique");
    cx.simulate_keystrokes("ctrl-l");
    cx.run_until_parked();
    let (style, weight) = face(cx);
    assert_eq!(style, FontStyle::Normal, "emphase en italique");
    assert_eq!(weight, FontWeight::BOLD, "emphase sans gras");
    assert_eq!(drawn(&reader, cx, 0)[0].font.weight, FontWeight::NORMAL, "témoin : texte courant");
    assert_eq!(alt(cx), None, "alternative en italique");
}

// C170 — the reading mode wears its palettes: with the system appearance, and
// inverted by Ctrl+I.
#[gpui::test]
fn c170_reading_palette_follows_the_theme(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, DOC);
    let shown = |cx: &mut VisualTestContext| reader.read_with(cx, |r, _| (r.look.palette, r.base.palette));
    cx.simulate_keystrokes("ctrl-l");
    assert_eq!(shown(cx), (&READING_LIGHT, &READING_LIGHT));
    cx.simulate_keystrokes("ctrl-i");
    assert_eq!(shown(cx), (&READING_DARK, &READING_DARK), "Ctrl+I");
    cx.simulate_keystrokes("ctrl-l");
    assert_eq!(shown(cx), (&DARK, &DARK), "inversion perdue à la sortie");
    cx.simulate_keystrokes("ctrl-l ctrl-i");
    reader.update(cx, |r, cx| r.appearance_changed(gpui::WindowAppearance::Dark, cx));
    assert_eq!(shown(cx), (&READING_DARK, &READING_DARK), "apparence du système");
}

// C73, C170 — in the dark palette of the reading mode, a <picture> shows its
// dark source.
#[gpui::test]
fn c170_dark_picture_in_the_reading_mode(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("maud-c170-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["c.png", "d.png"] {
        std::fs::write(dir.join(name), png(40, 20)).unwrap();
    }
    let md = "<picture>\n  <source media=\"(prefers-color-scheme: dark)\" srcset=\"d.png\">\n  <img src=\"c.png\" alt=\"i\">\n</picture>\n\nFin.";
    cx.update(bind_keys);
    let (doc, d) = (maud_doc::parse(md), dir.clone());
    let (_reader, cx) = cx.add_window_view(|window, cx| Reader::new(doc, d, Config::default(), fonts(), window, cx));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("ctrl-l");
    draw(cx);
    assert!(cx.debug_bounds("image:d.png").is_none(), "témoin : image sombre sur la palette claire");
    cx.simulate_keystrokes("ctrl-i");
    draw(cx);
    assert!(cx.debug_bounds("image:d.png").is_some(), "image sombre absente de la palette de lecture sombre");
    std::fs::remove_dir_all(&dir).ok();
}

// C171 — `enabled = true` opens in the reading mode; reread, a changed key
// applies, an unchanged one leaves the toggle.
#[gpui::test]
fn c171_reading_enabled_on_opening_and_on_reload(cx: &mut TestAppContext) {
    cx.update(bind_keys);
    let (config, _) = parse_config("[reading]\nenabled = true").unwrap();
    let doc = maud_doc::parse(DOC);
    let (reader, cx) = cx
        .add_window_view(|window, cx| Reader::new(doc, std::path::PathBuf::from("/tmp"), config, fonts(), window, cx));
    cx.run_until_parked();
    let body = |cx: &mut VisualTestContext| {
        reader.read_with(cx, |r, _| (r.look.body.to_string(), r.look.body_size, r.look.palette))
    };
    let (next, inter) = ("Atkinson Hyperlegible Next".to_string(), "Inter".to_string());
    assert_eq!(body(cx), (next.clone(), 20., &READING_LIGHT), "`enabled` ignoré à l'ouverture");
    reader.update(cx, |r, cx| r.reload(parse_config("[reading]\nenabled = true\nbody_size = 30"), cx));
    assert_eq!(body(cx), (next.clone(), 30., &READING_LIGHT), "réglage relu non appliqué");
    cx.simulate_keystrokes("ctrl-l");
    reader.update(cx, |r, cx| r.reload(parse_config("[reading]\nenabled = true"), cx));
    assert_eq!(body(cx), (inter.clone(), 16., &LIGHT), "clé inchangée : la bascule doit tenir");
    reader.update(cx, |r, cx| r.reload(parse_config(""), cx));
    cx.simulate_keystrokes("ctrl-l");
    reader.update(cx, |r, cx| r.reload(parse_config("[reading]\nenabled = false"), cx));
    assert_eq!(body(cx).0, next, "clé inchangée : la bascule doit tenir");
    reader.update(cx, |r, cx| r.reload(parse_config("[reading]\nenabled = true"), cx));
    reader.update(cx, |r, cx| r.reload(parse_config("[reading]\nenabled = false"), cx));
    assert_eq!(body(cx).0, inter, "clé changée non appliquée");
}

// C174 — when one setting alone changes, the heights of the page are made
// again, the total follows; a theme change keeps them.
#[gpui::test]
fn c174_a_single_setting_remakes_the_heights(cx: &mut TestAppContext) {
    let code = "```\nun\ndeux\ntrois\nquatre\n```\n\n".repeat(60);
    let (reader, cx) = open_doc(cx, &format!("{}{code}", sections(40, "")));
    let total = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        reader.read_with(cx, |r, _| f32::from(r.scroll.max_offset().height))
    };
    let before = total(cx);
    for config in ["[layout]\nline_height = 3", "[fonts.code]\nsize = 40"] {
        reader.update(cx, |r, cx| r.reload(parse_config(config), cx));
        let after = total(cx);
        assert!(after > before * 1.2, "{config} : hauteurs périmées, {before} → {after}");
        reader.update(cx, |r, cx| r.reload(parse_config(""), cx));
        assert!((total(cx) - before).abs() < 1., "{config} : retour aux défauts");
    }
    let made = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        reader.read_with(cx, |r, _| r.scroll.made_for.clone())
    };
    let kept = made(cx);
    cx.simulate_keystrokes("ctrl-i");
    assert_eq!(made(cx), kept, "un changement de thème refait la page");
}

// C170 — in the reading mode, a link selected, found or in `==highlight==` is
// in ink, still underlined; control: in its colour elsewhere, and in the
// ordinary mode.
#[gpui::test]
fn c170_highlighted_text_is_in_ink(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "Un [lien](https://x.org) ici.");
    let link = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let run = drawn(&reader, cx, 0)[1].clone();
        assert!(run.underline.is_some(), "lien non souligné");
        run.color
    };
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(link(cx), rgb(LIGHT.link).into(), "témoin : mode ordinaire");
    cx.simulate_keystrokes("ctrl-l");
    assert_eq!(link(cx), rgb(READING_LIGHT.ink).into(), "lien sélectionné");
    reader.update(cx, |r, cx| {
        r.selection = Default::default();
        cx.notify();
    });
    assert_eq!(link(cx), rgb(READING_LIGHT.link).into(), "témoin : lien ordinaire");
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("lien");
    assert_eq!(link(cx), rgb(READING_LIGHT.ink).into(), "lien trouvé");
    let l = reader.read_with(cx, |r, _| r.look.clone());
    let marked = Style { highlight: true, ..Style::default() };
    let muted = run(1, &marked, FontWeight::NORMAL, false, READING_LIGHT.muted, &"x".into(), &l);
    assert_eq!(muted.color, rgb(READING_LIGHT.ink).into(), "surligné dans une citation");
}

/// The label of the hovered link, as (lead, rest).
fn label(reader: &Entity<Reader>, cx: &mut VisualTestContext) -> Option<(String, String)> {
    cx.run_until_parked();
    reader.read_with(cx, |r, _| {
        r.hover.as_ref().and_then(|h| h.label.as_ref()).map(|l| (format!("{}{}", l.scheme, l.lead), l.rest.clone()))
    })
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.run_until_parked();
    cx.executor().advance_clock(std::time::Duration::from_millis(ms));
    cx.run_until_parked();
}

/// Rests the mouse on the link `text` of leaf 0.
fn rest_on(reader: &Entity<Reader>, cx: &mut VisualTestContext, text: &str) -> Option<(String, String)> {
    let p = on_text(reader, cx, 0, text);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    wait(cx, 300);
    label(reader, cx)
}

fn says(lead: &str, rest: &str) -> Option<(String, String)> {
    Some((lead.to_owned(), rest.to_owned()))
}

// C176 — the label shows once the mouse has rested 300 ms on a link, and goes
// as soon as it leaves; another link starts the delay again.
#[gpui::test]
fn c176_label_after_a_rest(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, LINKS);
    let [site, mail, plain] = ["le site", "écrire", "Voir"].map(|t| on_text(&reader, cx, 0, t));
    let to = |cx: &mut VisualTestContext, p| cx.simulate_mouse_move(p, None, Modifiers::none());
    to(cx, site);
    wait(cx, 299);
    assert_eq!(label(&reader, cx), None, "montrée trop tôt");
    wait(cx, 1);
    assert_eq!(label(&reader, cx), says("x.org", ""), "jamais montrée");
    to(cx, site + point(px(2.), px(0.)));
    assert_eq!(label(&reader, cx), says("x.org", ""), "retirée sur le même lien");
    to(cx, plain);
    assert_eq!(label(&reader, cx), None, "restée hors du lien");
    // From one link to the other, in passing: the delay counts from the last.
    to(cx, site);
    wait(cx, 200);
    to(cx, mail);
    wait(cx, 200);
    assert_eq!(label(&reader, cx), None, "délai non relancé");
    wait(cx, 100);
    assert_eq!(label(&reader, cx), says("a@b.c", ""));
}

// C178, C179 — each kind of link says where it leads, or why it leads nowhere.
#[gpui::test]
fn c178_c179_what_the_label_says(cx: &mut TestAppContext) {
    let dir = scratch("destination");
    std::fs::create_dir_all(dir.join("sous dossier")).unwrap();
    std::fs::write(dir.join("sous dossier/autre.md"), "# A").unwrap();
    std::fs::write(dir.join("script.txt"), "x").unwrap();
    std::fs::create_dir_all(dir.join("dossier.md")).unwrap();
    std::fs::write(dir.join("Note: plan.md"), "# B").unwrap();
    let md = "[titre](#la-suite) [fichier](sous%20dossier/autre.md) [ancre](sous%20dossier/autre.md#a%20b) \
              [courriel](MAILTO:a@b.c?subject=x&cc=d@e.f) [schéma](Note:%20plan.md) [web](https://x.org/a) [perdu](#absent) [parti](abs%20ent.md) \
              [texte](script.txt) [dossier](sous%20dossier) [piège](dossier.md) [ftp](ftp://x.org/a) [vide]() note[^n]\n\n\
              ## La *suite*\n\nFin.\n\n[^n]: Le texte\n    de la note.";
    let (reader, cx) = open_doc(cx, md);
    reader.update(cx, |r, _| r.dir = dir.clone());
    let cases = [
        ("titre", "§", " La suite"),
        ("fichier", "sous dossier/autre.md", ""),
        ("ancre", "sous dossier/autre.md", " § a b"),
        ("courriel", "a@b.c", ", d@e.f"),
        ("schéma", "Note: plan.md", ""),
        ("web", "x.org", "/a"),
        ("perdu", "#absent", " : introuvable"),
        ("parti", "abs ent.md", " : introuvable"),
        ("texte", "script.txt", " : Maud n'ouvre que le Markdown"),
        ("dossier", "sous dossier", " : Maud n'ouvre que le Markdown"),
        ("piège", "dossier.md", " : Maud n'ouvre que le Markdown"),
        ("ftp", "ftp://x.org/a", " : lien non suivi"),
        ("vide", "lien vide", ""),
    ];
    for (text, lead, rest) in cases {
        assert_eq!(rest_on(&reader, cx, text), says(lead, rest), "lien {text}");
    }
    let note = reader.read_with(cx, |r, _| {
        let spans = &r.doc.text(0).spans;
        spans.iter().find(|s| s.style.link.as_deref() == Some("#fn-n")).expect("appel de note").range.start + 1
    });
    let p = at(&reader, cx, 0, note);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    wait(cx, 300);
    let (lead, rest) = label(&reader, cx).expect("étiquette de la note");
    assert!(lead == "note" && rest.starts_with(" Le texte"), "note : {lead:?} {rest:?}");
    std::fs::remove_dir_all(&dir).ok();
}

// C178 — a [[link]]: the name a click looks for, as written, and its heading,
// without looking for it.
#[gpui::test]
fn c178_wikilink_label(cx: &mut TestAppContext) {
    let root = vault("wiki-label", &[("index.md", b"Voir [[Absente%20x#Un titre|ici]].")]);
    let (reader, cx) = open_in_vault(cx, &root, "index.md");
    assert_eq!(rest_on(&reader, cx, "ici"), says("Absente%20x", " § un-titre"));
    std::fs::remove_dir_all(&root).ok();
}

// C180 — no label during a drag, under a panel, once the mouse has left the
// window, or once the page has moved or changed under it.
#[gpui::test]
fn c180_no_label_when_the_link_is_not_pointed_at(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &format!("{LINKS}\n\n{}", sections(20, "")));
    let site = on_text(&reader, cx, 0, "le site");
    let shown = says("x.org", "");
    let plain = on_text(&reader, cx, 0, "Voir");
    // Drag.
    cx.simulate_mouse_down(plain, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(site, Some(MouseButton::Left), Modifiers::none());
    wait(cx, 300);
    assert_eq!(label(&reader, cx), None, "pendant un glisser");
    cx.simulate_mouse_up(site, MouseButton::Left, Modifiers::none());
    // Out of the window.
    assert_eq!(rest_on(&reader, cx, "le site"), shown, "témoin");
    cx.simulate_event(gpui::MouseExitEvent { position: site, pressed_button: None, modifiers: Modifiers::none() });
    assert_eq!(label(&reader, cx), None, "souris sortie de la fenêtre");
    // Under the help sheet, opened over the label, then moved on.
    assert_eq!(rest_on(&reader, cx, "le site"), shown, "témoin");
    cx.simulate_keystrokes("ctrl-h");
    assert_eq!(label(&reader, cx), None, "fiche ouverte par-dessus");
    cx.simulate_mouse_move(site + point(px(2.), px(0.)), None, Modifiers::none());
    wait(cx, 300);
    assert_eq!(label(&reader, cx), None, "sous la fiche");
    cx.simulate_keystrokes("ctrl-h");
    // Scrolled away from the still mouse.
    assert_eq!(rest_on(&reader, cx, "écrire"), says("a@b.c", ""), "témoin");
    cx.simulate_keystrokes("pagedown");
    assert_eq!(label(&reader, cx), None, "page défilée");
    cx.simulate_keystrokes("home");
    // Another document, the same link at the same place.
    assert_eq!(rest_on(&reader, cx, "le site"), shown, "témoin");
    reader.update(cx, |r, cx| r.reload_doc(Ok(maud_doc::parse(&format!("{LINKS}\n\nAutre."))), cx));
    assert_eq!(label(&reader, cx), None, "document changé");
}

// C181 — at the bottom left, above the status bar, beside the open table of
// contents; at the right when the mouse is in that corner. The page does not
// move, and a link under the label still opens.
#[gpui::test]
fn c181_label_place(cx: &mut TestAppContext) {
    let lines = "[lien](https://x.org/a) et la suite du texte.\\\n".repeat(80);
    let (reader, cx) = open_doc(cx, &format!("{lines}fin."));
    let view = cx.update(|window, _| window.viewport_size());
    let place = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.debug_bounds("link-label").expect("étiquette non dessinée")
    };
    let line = |reader: &Entity<Reader>, cx: &mut VisualTestContext, y: Pixels| {
        // The link of the first line at or below `y`.
        reader.read_with(cx, |r, _| {
            let l = r.layouts[0].as_ref().unwrap();
            let text = &r.doc.text(0).content;
            let starts = text.match_indices("lien").map(|(i, _)| i + 1);
            let p = starts.filter_map(|i| l.position_for_index(i)).find(|p| p.y >= y).expect("ligne");
            point(p.x + px(1.), p.y + l.line_height() / 2.)
        })
    };
    let rest = |cx: &mut VisualTestContext, p| {
        cx.simulate_mouse_move(p, None, Modifiers::none());
        wait(cx, 300);
    };
    let top = line(&reader, cx, px(0.));
    let before = reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds());
    rest(cx, top);
    let b = place(cx);
    assert!(b.left() == px(8.) && b.bottom() == view.height - px(8.), "pas en bas à gauche : {b:?}");
    assert_eq!(reader.read_with(cx, |r, _| r.layouts[0].as_ref().unwrap().bounds()), before, "la page a bougé");
    cx.simulate_keystrokes("ctrl-b");
    rest(cx, top + point(px(1.), px(0.)));
    let bar = cx.debug_bounds("status").expect("barre");
    assert_eq!(place(cx).bottom(), bar.top() - px(8.), "sur la barre de statut");
    cx.simulate_keystrokes("ctrl-b ctrl-t");
    cx.run_until_parked();
    let top = line(&reader, cx, px(0.));
    rest(cx, top);
    assert_eq!(place(cx).left(), px(super::TOC_WIDTH + 8.), "sur la table des matières");
    cx.simulate_keystrokes("ctrl-t");
    // Narrow, the links are in the corner: the label goes to the other side.
    cx.simulate_resize(gpui::size(px(600.), px(500.)));
    cx.run_until_parked();
    let low = line(&reader, cx, px(500. - 45.));
    rest(cx, low);
    let b = place(cx);
    assert!(b.left() >= px(300.) && b.right() <= px(600.), "sous la souris : {b:?}, souris {low:?}");
    // A link covered by the label: the click goes through.
    let high = line(&reader, cx, px(0.));
    rest(cx, high);
    let b = place(cx);
    let under = reader.read_with(cx, |r, _| r.link_at(b.center()).or_else(|| r.link_at(point(low.x, b.center().y))));
    assert!(under.is_some(), "témoin : un lien sous l'étiquette ({b:?})");
    cx.simulate_click(point(low.x, b.center().y), Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("https://x.org/a"), "clic arrêté par l'étiquette");
}

// C177, C181 — whatever its address, the label keeps to its half of the page;
// it changes side when the mouse comes into its corner, even on the same link.
#[gpui::test]
fn c181_label_keeps_to_its_half(cx: &mut TestAppContext) {
    let text = "mot ".repeat(600);
    let md = format!("[{}](https://{}evil.org/{})", text.trim(), "m".repeat(300), "a".repeat(300));
    let (reader, cx) = open_doc(cx, &md);
    cx.simulate_resize(gpui::size(px(600.), px(500.)));
    cx.run_until_parked();
    let mut rest = |x: f32, ms: u64| {
        cx.simulate_mouse_move(point(px(x), px(480.)), None, Modifiers::none());
        wait(cx, ms);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(label(&reader, cx).is_some(), "étiquette absente en {x}");
        cx.debug_bounds("link-label").expect("étiquette dessinée")
    };
    let left = rest(400., 300);
    assert!(left.left() == px(8.) && left.right() <= px(300.), "déborde à gauche : {left:?}");
    let right = rest(60., 0);
    assert!(right.left() >= px(300.) && right.right() <= px(600.), "sous la souris, ou hors de la fenêtre : {right:?}");
    assert_eq!(rest(400., 0), left, "ne revient pas à gauche");
}

/// A table whose second column is centred and third right-aligned, both wider
/// than `centre` and `right`, the leaves 4 and 5.
fn aligned_cells(centre: &str, right: &str) -> String {
    let head = "un en-tête bien plus large que sa cellule";
    format!("| a | {head} | {head} |\n|---|:-:|--:|\n| b | {centre} | {right} |")
}

/// Where gpui paints the line that holds byte `index` of an aligned cell: its
/// left edge, its width and its middle height. Computed from the cell's bounds,
/// not from `position_for_index`, which is what C189 checks.
fn painted_line(r: &Reader, leaf: usize, index: usize, row: usize, right: bool) -> (Pixels, Pixels, Pixels) {
    let l = r.layouts[leaf].as_ref().expect("feuille dessinée");
    let width = l.line_layout_for_index(index).expect("ligne").unwrapped_layout.width;
    let b = l.bounds();
    assert!(b.size.width > width + px(40.), "témoin : la cellule n'est pas plus large que son texte");
    let left = if right { b.right() - width } else { b.center().x - width / 2. };
    (left, width, b.top() + l.line_height() * (row as f32 + 0.5))
}

// C189 — in a centred or right-aligned cell, the link is where it is painted.
#[gpui::test]
fn c189_links_of_aligned_cells_are_under_their_text(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &aligned_cells("[centre](https://c.org)", "[droite](https://d.org)"));
    for (leaf, right, url) in [(4, false, "https://c.org"), (5, true, "https://d.org")] {
        let (left, width, y) = reader.read_with(cx, |r, _| painted_line(r, leaf, 0, 0, right));
        let link = |cx: &mut VisualTestContext, x| reader.read_with(cx, |r, _| r.link_at(point(x, y)));
        assert_eq!(link(cx, left - px(5.)), None, "{url} : suivi à gauche de son texte");
        assert_eq!(link(cx, left + px(2.)).as_deref(), Some(url), "{url} : perdu à son début");
        assert_eq!(link(cx, left + width - px(2.)).as_deref(), Some(url), "{url} : perdu à sa fin");
        assert_eq!(link(cx, left + width + px(5.)), None, "{url} : suivi à droite de son texte");
        cx.simulate_click(point(left + width - px(2.), y), Modifiers::none());
        assert_eq!(cx.opened_url().as_deref(), Some(url), "{url} : clic sans effet");
    }
}

// C189 — each line of an aligned text has its own start: the selection takes
// the characters aimed at, on the short line as on the long one.
#[gpui::test]
fn c189_selection_in_aligned_cells_takes_the_aimed_characters(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &aligned_cells("abcd<br>efghijklmnop", "abcd<br>efghijklmnop"));
    for (leaf, right) in [(4, false), (5, true)] {
        for (row, start, want) in [(0, 0, "bc"), (1, 5, "fg")] {
            let (from, to) = reader.read_with(cx, |r, _| {
                let (left, _, y) = painted_line(r, leaf, start, row, right);
                let line = r.layouts[leaf].as_ref().unwrap().line_layout_for_index(start).unwrap();
                let x = |i| left + line.unwrapped_layout.x_for_index(i) + px(1.);
                (point(x(1), y), point(x(3), y))
            });
            drag(cx, from, to);
            assert_eq!(primary(cx).as_deref(), Some(want), "feuille {leaf}, ligne {row}");
        }
    }
}

// C189 — a line gpui wraps itself (a word wider than its cell): on each row,
// the byte under the right edge is the last of that row, and the one under its
// left edge the first.
#[gpui::test]
fn c189_wrapped_rows_of_an_aligned_cell(cx: &mut TestAppContext) {
    let word = "x".repeat(403);
    let (reader, cx) = open_doc(cx, &format!("| a | b |\n|---|--:|\n| c | [{word}](https://d.org) |"));
    reader.read_with(cx, |r, _| {
        let l = r.layouts[3].as_ref().unwrap();
        let line = l.line_layout_for_index(0).unwrap();
        let whole = &line.unwrapped_layout;
        // Where each row starts: its first byte, and its place before wrapping.
        let mut starts = vec![(0, px(0.))];
        starts.extend(line.wrap_boundaries().iter().map(|b| {
            let glyph = &whole.runs[b.run_ix].glyphs[b.glyph_ix];
            (glyph.index, glyph.position.x)
        }));
        starts.push((word.len(), whole.width));
        assert!(starts.len() > 3, "témoin : le mot tient sur moins de trois lignes");
        let b = l.bounds();
        for (row, pair) in starts.windows(2).enumerate() {
            let [(first, from), (next, to)] = [pair[0], pair[1]];
            let y = b.top() + l.line_height() * (row as f32 + 0.5);
            let left = b.right() - (to - from);
            let at = |x| l.index_for_position(point(x, y));
            assert_eq!(at(left + px(1.)), Ok(first), "début de la ligne {row}");
            assert_eq!(at(b.right() - px(1.)), Ok(next - 1), "fin de la ligne {row}");
            assert_eq!(at(left - px(1.)), Err(first), "à gauche de la ligne {row}");
            // The other way round: the second byte, the first being also the
            // end of the previous row.
            let second = l.position_for_index(first + 1).unwrap();
            let want = left + whole.x_for_index(first + 1) - from;
            assert!((second.x - want).abs() < px(0.1), "place d'un caractère de la ligne {row}");
        }
    });
}

// C189 — a table's alignment stops at its cells: the paragraph that follows
// it, in the same quote, starts at the left edge.
#[gpui::test]
fn c189_alignment_does_not_leave_the_table(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, "> | a |\n> |--:|\n> | b |\n>\n> [lien](https://g.org)");
    reader.read_with(cx, |r, _| {
        let l = r.layouts[2].as_ref().unwrap();
        let p = point(l.bounds().left() + px(2.), l.bounds().top() + l.line_height() / 2.);
        assert_eq!(r.link_at(p).as_deref(), Some("https://g.org"), "lien perdu au bord gauche");
    });
}

// C189 — an inline formula of an aligned cell is painted in its place, here
// under a longer line.
#[gpui::test]
fn c189_formula_of_an_aligned_cell_is_in_its_place(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &aligned_cells("une ligne plus longue<br>$x^2$", "une ligne plus longue<br>$y^2$"));
    reader.read_with(cx, |r, _| {
        for (leaf, right) in [(4, false), (5, true)] {
            let formula = r.splices[leaf].first().expect("témoin : formule non rendue");
            let (left, width, _) = painted_line(r, leaf, formula.display.start, 1, right);
            let painted = r.painted.borrow().iter().rev().find(|(l, _)| *l == leaf).expect("formule peinte").1;
            let (want, got) = (left + width / 2., painted.center().x);
            assert!((want - got).abs() < px(1.), "feuille {leaf} : formule en {got:?}, place en {want:?}");
        }
    });
}

/// The marks Maud painted on leaf `leaf`, of the kinds `keep` retains.
fn marked(r: &Reader, leaf: usize, keep: fn(&Kind) -> bool) -> Vec<Bounds<Pixels>> {
    r.marked.borrow().iter().filter(|(l, k, _)| *l == leaf && keep(k)).map(|(_, _, b)| *b).collect()
}

fn is_background(kind: &Kind) -> bool {
    matches!(kind, Kind::Background(_))
}

/// `got` is one mark, on the whole line `row` that holds byte `index`.
fn assert_covers(
    r: &Reader,
    got: &[Bounds<Pixels>],
    (leaf, right): (usize, bool),
    index: usize,
    row: usize,
    what: &str,
) {
    let (left, width, y) = painted_line(r, leaf, index, row, right);
    let [mark] = got else { panic!("{what}, feuille {leaf} : {} marques au lieu d'une", got.len()) };
    assert!(
        (mark.left() - left).abs() < px(0.1),
        "{what}, feuille {leaf} : début en {:?}, texte en {left:?}",
        mark.left()
    );
    assert!(
        (mark.size.width - width).abs() < px(0.1),
        "{what}, feuille {leaf} : largeur {:?} pour {width:?}",
        mark.size.width
    );
    assert!(mark.top() < y && y < mark.bottom(), "{what}, feuille {leaf} : pas sur sa ligne");
}

// C193 — in an aligned cell, the background of a code reaches the end of its
// line, here the second; gpui is given none. Control: a cell on the left
// keeps gpui's.
#[gpui::test]
fn c193_code_background_covers_its_text(cx: &mut TestAppContext) {
    let head = "un en-tête bien plus large que sa cellule";
    let code = "court<br>`une ligne`";
    let (reader, cx) =
        open_doc(cx, &format!("| {head} | {head} | {head} |\n|---|:-:|--:|\n| {code} | {code} | {code} |"));
    reader.read_with(cx, |r, _| {
        let given = |leaf: usize| r.drawn[leaf].as_ref().unwrap().iter().any(|run| run.background_color.is_some());
        assert!(given(3) && marked(r, 3, |_| true).is_empty(), "témoin : cellule à gauche non laissée à gpui");
        for (leaf, right) in [(4, false), (5, true)] {
            assert!(!given(leaf), "feuille {leaf} : fond laissé à gpui");
            assert_covers(r, &marked(r, leaf, is_background), (leaf, right), 6, 1, "fond du code");
        }
    });
}

// C193 — so do those of the selection, in one piece over two styles, and of a
// search match.
#[gpui::test]
fn c193_selection_and_match_backgrounds_cover_their_text(cx: &mut TestAppContext) {
    let (reader, cx) = open_doc(cx, &aligned_cells("**gras** maigre", "**gras** maigre"));
    cx.simulate_keystrokes("ctrl-a");
    reader.read_with(cx, |r, _| {
        for cell in [(4, false), (5, true)] {
            assert_covers(r, &marked(r, cell.0, is_background), cell, 0, 0, "sélection");
        }
    });
    let (reader, cx) = open_doc(cx, &aligned_cells("chat", "chat"));
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("chat");
    reader.read_with(cx, |r, _| {
        for cell in [(4, false), (5, true)] {
            assert_covers(r, &marked(r, cell.0, is_background), cell, 0, 0, "occurrence");
        }
    });
}

// C193 — the underline of a link and the line of a struck text follow each
// row gpui wrapped, instead of resuming at the left edge.
#[gpui::test]
fn c193_lines_follow_wrapped_rows(cx: &mut TestAppContext) {
    let word = "x".repeat(403);
    let (reader, cx) = open_doc(cx, &format!("| a | b |\n|---|--:|\n| c | [~~{word}~~](https://d.org) |"));
    reader.read_with(cx, |r, _| {
        let given = &r.drawn[3].as_ref().unwrap()[0];
        assert!(given.underline.is_none() && given.strikethrough.is_none(), "traits laissés à gpui");
        let l = r.layouts[3].as_ref().unwrap();
        let line = l.line_layout_for_index(0).unwrap();
        let whole = &line.unwrapped_layout;
        let mut ends: Vec<_> =
            line.wrap_boundaries().iter().map(|b| whole.runs[b.run_ix].glyphs[b.glyph_ix].position.x).collect();
        ends.push(whole.width);
        assert!(ends.len() > 2, "témoin : le mot n'est pas replié");
        for (what, keep) in [
            ("soulignement", (|k| matches!(k, Kind::Underline(_))) as fn(&Kind) -> bool),
            ("trait", |k| matches!(k, Kind::Strikethrough(_))),
        ] {
            let got = marked(r, 3, keep);
            assert_eq!(got.len(), ends.len(), "{what} : un morceau par ligne");
            let mut from = px(0.);
            for (row, (mark, end)) in got.iter().zip(&ends).enumerate() {
                let top = l.bounds().top() + l.line_height() * row as f32;
                // Where gpui puts them on a text on the left, from the
                // baseline; the platform of the tests has a negative descent.
                let baseline = (l.line_height() - line.ascent() - line.descent()) / 2. + line.ascent();
                let below = if what == "trait" {
                    (line.ascent() * 0.5 + baseline) * 0.5
                } else {
                    baseline + line.descent() * 0.618
                };
                assert!((mark.top() - top - below).abs() < px(0.1), "{what} : hauteur sur la ligne {row}");
                assert!((mark.right() - l.bounds().right()).abs() < px(0.1), "{what} : fin de la ligne {row}");
                assert!((mark.size.width - (*end - from)).abs() < px(0.1), "{what} : largeur de la ligne {row}");
                from = *end;
            }
        }
    });
}

// C184 — a paragraph and a heading centred by their HTML are painted in the
// middle, and their links are followed there; control: one that is not.
#[gpui::test]
fn c184_centred_html_is_painted_and_followed_in_the_middle(cx: &mut TestAppContext) {
    let link = "<a href=\"https://x.org\">lien</a>";
    let md = format!("<p align=\"center\">{link}</p>\n\n<h2 align=\"center\">{link}</h2>\n\n<p>{link}</p>");
    let (reader, cx) = open_doc(cx, &md);
    reader.read_with(cx, |r, _| {
        for leaf in [0, 1] {
            let (left, width, y) = painted_line(r, leaf, 0, 0, false);
            assert_eq!(r.link_at(point(left - px(5.), y)), None, "feuille {leaf} : suivi à gauche de son texte");
            assert!(r.link_at(point(left + px(2.), y)).is_some(), "feuille {leaf} : perdu à son début");
            assert!(r.link_at(point(left + width - px(2.), y)).is_some(), "feuille {leaf} : perdu à sa fin");
            let marks = marked(r, leaf, |k| matches!(k, Kind::Underline(_)));
            assert!((marks[0].left() - left).abs() < px(0.1), "feuille {leaf} : souligné ailleurs");
        }
        let l = r.layouts[2].as_ref().unwrap().bounds();
        assert!(r.link_at(point(l.left() + px(2.), l.top() + px(5.))).is_some(), "témoin : paragraphe centré à tort");
    });
}

// C190 — Ctrl+A then Ctrl+C copies an HTML block as it is shown.
#[gpui::test]
fn c190_html_is_copied_without_its_tags(cx: &mut TestAppContext) {
    let (_reader, cx) = open_doc(cx, "<div align=\"center\"><h1>T</h1>un <b>deux</b><br>trois</div>\n\nfin");
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("T\n\nun deux\ntrois\n\nfin"));
}
