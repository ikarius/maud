use super::*;

/// The spans of a text, read as (piece of text, style).
fn pieces(t: &Text) -> Vec<(&str, Style)> {
    t.spans.iter().map(|s| (&t.content[s.range.clone()], s.style.clone())).collect()
}

fn only_paragraph(md: &str) -> Text {
    let doc = parse(md);
    match doc.blocks.as_slice() {
        [Block::Paragraph(leaf)] => doc.text(*leaf).clone(),
        other => panic!("un seul paragraphe attendu, obtenu {} bloc(s)", other.len()),
    }
}

/// The headings, at any depth (a quoted heading counts).
fn headings(md: &str) -> Vec<(u8, String, String)> {
    fn walk(doc: &Document, blocks: &[Block], out: &mut Vec<(u8, String, String)>) {
        for b in blocks {
            match b {
                Block::Heading { level, leaf, anchor } => {
                    out.push((*level, doc.text(*leaf).content.clone(), anchor.clone()))
                }
                Block::Quote(body) | Block::Alert { body, .. } => walk(doc, body, out),
                Block::List { items, .. } => items.iter().for_each(|i| walk(doc, &i.body, out)),
                _ => {}
            }
        }
    }
    let doc = parse(md);
    let mut out = Vec::new();
    walk(&doc, &doc.blocks, &mut out);
    out
}

/// The text of a leaf, by its number.
fn leaf(doc: &Document, id: LeafId) -> &str {
    &doc.text(id).content
}

// C1 — ATX and Setext level, anchor as the GitHub slug.
#[test]
fn c1_heading_level_and_github_anchor() {
    let md = "# Un titre\n\n### Ticks aren't in, (vraiment) !\n\nSetext\n------\n\n# Un titre\n\n###### Six\n";
    assert_eq!(
        headings(md),
        vec![
            (1, "Un titre".into(), "un-titre".into()),
            (3, "Ticks aren't in, (vraiment) !".into(), "ticks-arent-in-vraiment-".into()),
            (2, "Setext".into(), "setext".into()),
            (1, "Un titre".into(), "un-titre-1".into()),
            (6, "Six".into(), "six".into()),
        ]
    );
}

// C23 — flat text, contiguous spans and exact styles.
#[test]
fn c23_inline_styles_cover_exactly_their_text() {
    let t = only_paragraph("a *em* **fort** ~~barré~~ `code` [lien](https://x.org) z");
    let plain = Style::default();
    assert_eq!(t.content, "a em fort barré code lien z");
    assert_eq!(
        pieces(&t),
        vec![
            ("a ", plain.clone()),
            ("em", Style { emphasis: true, ..plain.clone() }),
            (" ", plain.clone()),
            ("fort", Style { strong: true, ..plain.clone() }),
            (" ", plain.clone()),
            ("barré", Style { strike: true, ..plain.clone() }),
            (" ", plain.clone()),
            ("code", Style { code: true, ..plain.clone() }),
            (" ", plain.clone()),
            ("lien", Style { link: Some("https://x.org".into()), ..plain.clone() }),
            (" z", plain.clone()),
        ]
    );
}

#[test]
fn c23_spans_are_contiguous_and_cover_everything() {
    // The soft break after "puis" merges with the adjacent text of the same style.
    let t = only_paragraph("***gras italique*** puis\n[`code` dans *lien*](u) fin");
    let mut at = 0;
    for s in &t.spans {
        assert_eq!(s.range.start, at, "trou ou chevauchement à l'octet {at}");
        at = s.range.end;
    }
    assert_eq!(at, t.content.len());
    let nested = pieces(&t);
    assert!(nested.contains(&("gras italique", Style { strong: true, emphasis: true, ..Style::default() })));
    assert!(nested.contains(&("code", Style { code: true, link: Some("u".into()), ..Style::default() })));
}

// C24 — soft break → space, hard break → \n.
#[test]
fn c24_soft_break_is_space_hard_break_is_newline() {
    assert_eq!(only_paragraph("un\ndeux").content, "un deux");
    assert_eq!(only_paragraph("un  \ndeux\\\ntrois").content, "un\ndeux\ntrois");
}

#[test]
fn c23_heading_text_is_styled_too() {
    let doc = parse("# Le *vrai* `titre`");
    let Block::Heading { leaf, .. } = &doc.blocks[0] else {
        panic!("un titre attendu");
    };
    assert_eq!(
        pieces(doc.text(*leaf)),
        vec![
            ("Le ", Style::default()),
            ("vrai", Style { emphasis: true, ..Style::default() }),
            (" ", Style::default()),
            ("titre", Style { code: true, ..Style::default() }),
        ]
    );
}

#[test]
fn c23_bare_url_is_a_link() {
    let t = only_paragraph("voir https://x.org");
    assert!(pieces(&t).contains(&("https://x.org", Style { link: Some("https://x.org".into()), ..Style::default() })));
}

#[test]
fn c23_adjacent_pieces_of_same_style_merge() {
    assert_eq!(pieces(&only_paragraph("a\nb")), vec![("a b", Style::default())]);
}

// C6 — the front matter does not appear.
#[test]
fn c79_front_matter_becomes_a_key_value_table() {
    let doc = parse(
        "---\ntype: plan\ncree: 2026-12-08\nverifie: false\nsources_web:\n  - \"https://a\"\n  - b\nvide:\n---\n\n# T\n",
    );
    let Block::FrontMatter(inner) = &doc.blocks[0] else { panic!("front matter attendu : {:?}", doc.blocks) };
    let Block::Table { rows, .. } = inner.as_ref() else { panic!("tableau attendu : {inner:?}") };
    let cells: Vec<Vec<&str>> = rows.iter().map(|r| r.cells.iter().map(|&c| leaf(&doc, c)).collect()).collect();
    assert_eq!(
        cells,
        [["type", "plan"], ["cree", "2026-12-08"], ["verifie", "false"], ["sources_web", "https://a, b"], ["vide", ""]]
    );
    assert!(rows.iter().all(|r| !r.header), "en-tête dans le front matter");
    assert_eq!(doc.front_matter, 10, "feuilles du front matter");
    assert_eq!(leaf(&doc, 10), "T");
    // Nested, or invalid: its YAML as a code block.
    for md in ["---\nauteur:\n  nom: x\n---\n\nSuite.", "---\nclé: [non fermé\n---\n\nSuite."] {
        let doc = parse(md);
        let Block::FrontMatter(inner) = &doc.blocks[0] else { panic!("{md:?} : {:?}", doc.blocks) };
        assert!(matches!(inner.as_ref(), Block::Code { lang: Some(l), .. } if l == "yaml"), "{md:?} : {inner:?}");
        assert_eq!(doc.front_matter, 1);
    }
    // Empty (nothing but comments): nothing.
    let doc = parse("---\n# rien\n---\n\nSuite.");
    assert!(matches!(doc.blocks.as_slice(), [Block::Paragraph(_)]), "{:?}", doc.blocks);
    assert_eq!(doc.front_matter, 0);
}

/// The content of each leaf, read as (text, all in code style?).
fn contents(md: &str) -> Vec<(String, bool)> {
    parse(md)
        .leaves
        .into_iter()
        .map(|l| {
            let code = !l.text.spans.is_empty() && l.text.spans.iter().all(|s| s.style.code);
            (l.text.content, code)
        })
        .collect()
}

// C26 (replaced) → C2–C5, C35: each block now has its own type.

// C2 — code block: source exact to the character, language = first word.
#[test]
fn c2_code_block_keeps_exact_source_and_language() {
    let doc = parse("```rust ignore\n\tlet  x;\n\n\n```\n\n```\nnu\n```");
    let [Block::Code { lang, leaf: l }, Block::Code { lang: none, .. }] = doc.blocks.as_slice() else {
        panic!("deux blocs de code attendus : {:?}", doc.blocks);
    };
    assert_eq!(lang.as_deref(), Some("rust"));
    assert_eq!(none, &None);
    // comrak's trailing empty line excluded, intended empty lines kept.
    assert_eq!(leaf(&doc, *l), "\tlet  x;\n\n");
    assert!(doc.text(*l).spans.iter().all(|s| s.style.code));
}

// C3 — mermaid is never a code block.
#[test]
fn c3_mermaid_block_is_not_code() {
    let doc = parse("```mermaid\ngraph TD; A-->B\n```");
    let [Block::Mermaid { leaf: l }] = doc.blocks.as_slice() else {
        panic!("un bloc mermaid attendu : {:?}", doc.blocks);
    };
    assert_eq!(leaf(&doc, *l), "graph TD; A-->B");
}

// C4 — typed alerts, ordinary quote, inner blocks kept.
#[test]
fn c4_alerts_are_typed_and_quotes_keep_their_blocks() {
    let kinds = [
        ("NOTE", AlertKind::Note),
        ("TIP", AlertKind::Tip),
        ("IMPORTANT", AlertKind::Important),
        ("WARNING", AlertKind::Warning),
        ("CAUTION", AlertKind::Caution),
    ];
    for (tag, want) in kinds {
        let doc = parse(&format!("> [!{tag}]\n> corps"));
        let [Block::Alert { kind, body, .. }] = doc.blocks.as_slice() else {
            panic!("une alerte attendue pour {tag} : {:?}", doc.blocks);
        };
        assert_eq!(*kind, want, "{tag}");
        assert!(matches!(body.as_slice(), [Block::Paragraph(l)] if leaf(&doc, *l) == "corps"));
    }
    let doc = parse("> # Cité\n>\n> suite");
    let [Block::Quote(body)] = doc.blocks.as_slice() else {
        panic!("une citation attendue : {:?}", doc.blocks);
    };
    assert!(matches!(body.as_slice(), [Block::Heading { level: 1, .. }, Block::Paragraph(_)]));
    assert!(headings("> # Cité").contains(&(1, "Cité".into(), "cité".into())));
}

#[test]
fn c4_authored_alert_title_is_a_leaf() {
    let doc = parse("> [!NOTE] Mon titre\n> corps");
    let [Block::Alert { title: Some(t), .. }] = doc.blocks.as_slice() else {
        panic!("une alerte titrée attendue : {:?}", doc.blocks);
    };
    assert_eq!(leaf(&doc, *t), "Mon titre");
    assert!(matches!(parse("> [!NOTE]\n> corps").blocks.as_slice(), [Block::Alert { title: None, .. }]));
}

// C5 — tables: alignments, header, cells.
#[test]
fn c5_table_keeps_alignment_header_and_cells() {
    let doc = parse("| a | b | c | d |\n|:--|:-:|--:|---|\n| un | `deux` | | |\n");
    let [Block::Table { align, rows }] = doc.blocks.as_slice() else {
        panic!("un tableau attendu : {:?}", doc.blocks);
    };
    assert_eq!(align, &[Align::Left, Align::Center, Align::Right, Align::None]);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].header && !rows[1].header);
    let cells: Vec<&str> = rows[1].cells.iter().map(|c| leaf(&doc, *c)).collect();
    assert_eq!(cells, ["un", "deux", "", ""]);
}

// C35 — lists: start, nesting, tasks; horizontal rule.
#[test]
fn c35_lists_keep_start_nesting_and_tasks() {
    let doc = parse("3. trois\n4. quatre\n   - sous\n\n---\n\n- [ ] à faire\n- [x] fait\n- simple");
    let [Block::List { start: Some(3), items }, Block::Rule, Block::List { start: None, items: tasks }] =
        doc.blocks.as_slice()
    else {
        panic!("liste numérotée, filet, liste de tâches attendus : {:?}", doc.blocks);
    };
    assert_eq!(items.len(), 2);
    assert!(matches!(items[1].body.as_slice(), [Block::Paragraph(_), Block::List { start: None, .. }]));
    let states: Vec<Option<bool>> = tasks.iter().map(|i| i.task).collect();
    assert_eq!(states, [Some(false), Some(true), None]);
}

// C7 — minimal HTML: br, kbd, sub/sup, comments, the rest kept literal.
#[test]
fn c7_minimal_html_is_translated_the_rest_kept_literal() {
    let t = only_paragraph("a<br>b <kbd>Ctrl</kbd>+C H<sub>2</sub>O <span>x</span> <!-- caché --> z");
    assert_eq!(t.content, "a\nb Ctrl+C H2O <span>x</span>  z");
    assert!(pieces(&t).contains(&("Ctrl", Style { code: true, ..Style::default() })));
    assert!(pieces(&t).iter().all(|(s, st)| !st.code || *s == "Ctrl"), "seul Ctrl est en code");
    // Block comment: nothing is shown; any other HTML block: literal.
    assert_eq!(contents("<!-- note\nprivée -->\n\n<nav>h</nav>\n"), vec![("<nav>h</nav>".into(), true)]);
}

#[test]
fn c7_heading_anchor_ignores_html_tags() {
    assert_eq!(headings("# a <b>x</b>"), vec![(1, "a <b>x</b>".into(), "a-x".into())]);
}

// C40 — footnotes: order of first citation, at the end of the document.
#[test]
fn c40_footnotes_are_numbered_by_first_citation() {
    let doc = parse("a[^b] c[^a] d[^b]\n\n[^a]: Note A\n[^b]: Note B\n[^z]: jamais citée\n");
    let [
        Block::Paragraph(p),
        Block::Footnote { number: 1, body: first, .. },
        Block::Footnote { number: 2, body: second, .. },
    ] = doc.blocks.as_slice()
    else {
        panic!("un paragraphe puis deux notes attendus : {:?}", doc.blocks);
    };
    assert_eq!(leaf(&doc, *p), "a[1] c[2] d[1]");
    assert!(matches!(first.as_slice(), [Block::Paragraph(l)] if leaf(&doc, *l) == "Note B"));
    assert!(matches!(second.as_slice(), [Block::Paragraph(l)] if leaf(&doc, *l) == "Note A"));
}

// C39 — lone image: a block; path resolved from the document's folder.
#[test]
fn c39_lone_image_is_a_block_and_inline_image_keeps_its_alt() {
    let doc = parse("![un chat](img/chat%20noir.png)\n\nVoir ![le logo](l.png) ici.");
    let [Block::Image { src, alt, .. }, Block::Paragraph(p)] = doc.blocks.as_slice() else {
        panic!("une image puis un paragraphe attendus : {:?}", doc.blocks);
    };
    assert_eq!((src.as_str(), alt.as_str()), ("img/chat%20noir.png", "un chat"));
    assert_eq!(leaf(&doc, *p), "Voir le logo ici.");
}

#[test]
fn c39_image_source_resolves_from_the_document_folder() {
    let dir = std::path::Path::new("/home/x/notes");
    assert_eq!(resolve("img/chat%20noir.png", dir), ImageSrc::Local("/home/x/notes/img/chat noir.png".into()));
    assert_eq!(resolve("/srv/a.png", dir), ImageSrc::Local("/srv/a.png".into()));
    assert_eq!(resolve("file:///srv/b.png", dir), ImageSrc::Local("/srv/b.png".into()));
    assert_eq!(resolve("https://x.org/c.png", dir), ImageSrc::Remote("https://x.org/c.png".into()));
    // A % that does not introduce a byte stays as is.
    assert_eq!(resolve("100%.png", dir), ImageSrc::Local("/home/x/notes/100%.png".into()));
}

#[test]
fn c7_tag_variants_comments_and_orphans() {
    assert_eq!(only_paragraph("a<br/>b<br />c<BR>d").content, "a\nb\nc\nd");
    assert_eq!(only_paragraph("E=mc<sup>2</sup>").content, "E=mc2");
    // Name close to a translated tag: literal.
    assert_eq!(only_paragraph("a<br-x>b <sup-x>y</sup-x>").content, "a<br-x>b <sup-x>y</sup-x>");
    // An orphan </kbd> puts nothing in code.
    let t = only_paragraph("a </kbd> b");
    assert_eq!(t.content, "a  b");
    assert!(t.spans.iter().all(|s| !s.style.code));
    // A block that is not only a comment stays literal.
    assert_eq!(contents("<!-- c --> x\n"), vec![("<!-- c --> x".into(), true)]);
    assert_eq!(contents("<!-- a --> texte <!-- b -->\n"), vec![("<!-- a --> texte <!-- b -->".into(), true)]);
}

#[test]
fn c1_anchor_keeps_inline_code_and_joins_lines() {
    assert_eq!(headings("# a `b` c")[0].2, "a-b-c");
    assert_eq!(headings("a\nb\n---")[0].2, "a-b");
}

#[test]
fn c40_reference_links_to_its_note() {
    let doc = parse("a[^b]\n\n[^b]: B\n");
    let Block::Paragraph(p) = doc.blocks[0] else { panic!("paragraphe attendu") };
    assert!(pieces(doc.text(p)).contains(&("[1]", Style { link: Some("#fn-b".into()), ..Style::default() })));
}

#[test]
fn c39_image_with_neighbours_stays_inline() {
    assert!(matches!(only_paragraph("![a](x.png) suite").content.as_str(), "a suite"));
    assert_eq!(only_paragraph("![a](x) ![b](y)").content, "a b");
}

#[test]
fn c39_decoding_and_scheme_edges() {
    let dir = std::path::Path::new("/d");
    assert_eq!(resolve("a%2", dir), ImageSrc::Local("/d/a%2".into()));
    assert_eq!(resolve("a%", dir), ImageSrc::Local("/d/a%".into()));
    assert_eq!(resolve("x%ff.png", dir), ImageSrc::Local("/d/x%ff.png".into()));
    assert_eq!(resolve("http://x/a.png", dir), ImageSrc::Remote("http://x/a.png".into()));
    assert_eq!(resolve("HTTPS://x/a.png", dir), ImageSrc::Remote("HTTPS://x/a.png".into()));
}

// C39 refusal: only a regular file of reasonable size is read; control: a small image.
#[test]
fn c39_only_small_regular_files_are_loaded() {
    let dir = std::env::temp_dir().join(format!("maud-c39-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let small = dir.join("petite.png");
    std::fs::write(&small, [0u8; 64]).unwrap();
    let huge = dir.join("enorme.png");
    std::fs::File::create(&huge).unwrap().set_len(MAX_IMAGE_BYTES + 1).unwrap();

    assert_eq!(resolve("petite.png", &dir).loadable(), Some(small.as_path()), "témoin : une petite image se charge");
    assert_eq!(resolve("enorme.png", &dir).loadable(), None, "trop gros");
    assert_eq!(resolve("/dev/zero", &dir).loadable(), None, "périphérique sans fin");
    assert_eq!(resolve(".", &dir).loadable(), None, "dossier");
    assert_eq!(resolve("absente.png", &dir).loadable(), None, "introuvable");
    assert_eq!(resolve("https://x.org/c.png", &dir).loadable(), None, "distante");
    std::fs::remove_dir_all(&dir).ok();
}

// C8 — a document's code block goes through syntax highlighting.
#[test]
fn c8_document_code_block_is_colored() {
    let doc = parse("```rust\nfn main() {}\n```");
    let [Block::Code { leaf, .. }] = doc.blocks.as_slice() else { panic!("un bloc de code attendu") };
    let text = doc.text(*leaf);
    let fn_span = text.spans.iter().find(|s| &text.content[s.range.clone()] == "fn").expect("plage « fn »");
    assert_eq!(fn_span.style.token, Some(crate::syntax::Token::Keyword));
}

// C9 — a block without a language stays one neutral span, even if a grammar would highlight it.
#[test]
fn c9_block_without_language_is_neutral() {
    let source = "fn main() { echo \"x\" } # note";
    let doc = parse(&format!("```\n{source}\n```"));
    let [Block::Code { leaf, lang: None }] = doc.blocks.as_slice() else { panic!("un bloc sans langue attendu") };
    assert_eq!(
        doc.text(*leaf).spans,
        vec![Span { range: 0..source.len(), style: Style { code: true, ..Style::default() } }]
    );
}

// C56 — `$…$` is a math span that keeps its delimiters; `$$…$$` a block.
#[test]
fn c56_math_is_distinguished_and_keeps_its_source() {
    let t = only_paragraph(r"Soit $\frac{a}{b}$ et $x$.");
    let math: Vec<&str> = pieces(&t).into_iter().filter(|(_, s)| s.math).map(|(p, _)| p).collect();
    assert_eq!(math, [r"$\frac{a}{b}$", "$x$"]);
    assert!(pieces(&t).iter().any(|(p, s)| *p == "Soit " && !s.math), "témoin : le texte autour n'est pas maths");

    for md in ["$$\nE = mc^2\n$$", "$$E = mc^2$$"] {
        let doc = parse(md);
        let [Block::Math { leaf: l }] = doc.blocks.as_slice() else {
            panic!("{md:?} : bloc maths attendu, obtenu {:?}", doc.blocks)
        };
        assert_eq!(leaf(&doc, *l), "$$\nE = mc^2\n$$", "{md:?}");
        assert_eq!(math_source(leaf(&doc, *l)), "E = mc^2");
    }
    assert_eq!(math_source(r"$\frac{a}{b}$"), r"\frac{a}{b}");
    // An empty line or Markdown syntax inside the block stays math.
    let doc = parse("$$\na * b\n\nc * d\n$$");
    let [Block::Math { leaf: l }] = doc.blocks.as_slice() else { panic!("bloc maths coupé : {:?}", doc.blocks) };
    assert_eq!(leaf(&doc, *l), "$$\na * b\n\nc * d\n$$");

    // What is not math stays text.
    for md in ["Il coûte 5 $ et 10 $.", r"Un \$ échappé, $ seul.", "Du `$x$` en code."] {
        let t = only_paragraph(md);
        assert!(t.spans.iter().all(|s| !s.style.math), "{md:?} lu comme des maths");
    }
    let doc = parse("```sh\necho $HOME\n```");
    assert!(matches!(doc.blocks.as_slice(), [Block::Code { .. }]));

    // Two adjoining formulas stay two spans.
    let t = only_paragraph("Soit $a$$b$.");
    let math: Vec<&str> = pieces(&t).into_iter().filter(|(_, s)| s.math).map(|(p, _)| p).collect();
    assert_eq!(math, ["$a$", "$b$"], "formules accolées fusionnées");
    // `$$x$$` followed by text, or `$x$` alone, stays a paragraph; within
    // running text, `$$x$$` keeps its delimiters.
    for (md, formula) in [("$$x$$ et la suite.", "$$x$$"), ("$x$", "$x$"), ("a $$x$$ b", "$$x$$")] {
        let t = only_paragraph(md);
        assert_eq!(t.content, md, "{md:?} : texte perdu");
        assert!(pieces(&t).iter().any(|(p, s)| s.math && *p == formula), "{md:?} : plage maths {formula} attendue");
    }

    // Copying the whole document gives back the source.
    let doc = parse("Soit $x$.\n\n$$\ny^2\n$$");
    assert_eq!(doc.selected_text(&doc.select_all()), "Soit $x$.\n\n$$\ny^2\n$$");
}

// C21 — the table of contents: document order, level, text, anchor.
#[test]
fn c21_toc_lists_headings_in_order() {
    let doc = parse(
        "## Deux\n\n# Un `code`\n\n> ### Cité\n\n- #### Listé\n\n> [!NOTE]\n> ## Alerte\n\n###### Six[^n]\n\n[^n]: Voir.\n\n    ### Noté\n",
    );
    let toc: Vec<(u8, &str, &str)> = doc.toc().iter().map(|e| (e.level, e.text, e.anchor)).collect();
    assert_eq!(
        toc,
        [
            (2, "Deux", "deux"),
            (1, "Un code", "un-code"),
            (3, "Cité", "cité"),
            (4, "Listé", "listé"),
            (2, "Alerte", "alerte"),
            (6, "Six[1]", "six"),
            (3, "Noté", "noté")
        ]
    );
    for e in doc.toc() {
        assert_eq!(doc.text(e.leaf).content, e.text, "feuille de l'entrée");
    }
}

// C66 — the target of an internal link: heading by its anchor, decoded, in
// lowercase as a fallback; footnote by its reference; nothing for an unknown anchor.
#[test]
fn c66_internal_link_target() {
    let doc = parse("# Début\n\nVoir[^n].\n\n## La suite été\n\nFin.\n\n[^n]: La note.");
    let suite = doc.toc()[1].leaf;
    assert_eq!(doc.target("la-suite-été"), Some(suite));
    assert_eq!(doc.target("la-suite-%C3%A9t%C3%A9"), Some(suite), "ancre non décodée");
    assert_eq!(doc.target("La-Suite-Été"), Some(suite), "casse respectée");
    let note = doc.target("fn-n").expect("note introuvable");
    assert_eq!(doc.text(note).content, "La note.");
    assert_eq!(doc.target("absent"), None);
    assert_eq!(doc.target("fn-absent"), None);
}

// C22 — search: every occurrence, ignoring case and accents, wherever
// text is displayed; byte ranges on character boundaries.
#[test]
fn c22_search_finds_every_occurrence() {
    let md = "# Éléphant\n\nUn ELEPHANT, deux éléphants et `elephant`.\n\n```\nlet éléphant = 1;\n```\n\n| a |\n|---|\n| Éléphant |\n\nœuvre et OEUVRE.";
    let doc = parse(md);
    let found = doc.search("elephant");
    let hits: Vec<(usize, &str)> = found.iter().map(|f| (f.leaf, &doc.text(f.leaf).content[f.range.clone()])).collect();
    assert_eq!(hits.len(), 6, "occurrences : {hits:?}");
    assert_eq!(
        hits.iter().map(|(_, s)| *s).collect::<Vec<_>>(),
        ["Éléphant", "ELEPHANT", "éléphant", "elephant", "éléphant", "Éléphant"]
    );
    let code = doc
        .blocks
        .iter()
        .find_map(|b| match b {
            crate::Block::Code { leaf, .. } => Some(*leaf),
            _ => None,
        })
        .unwrap();
    assert!(found.iter().any(|f| f.leaf == code), "bloc de code ignoré");
    // The range names its bytes: "Éléphant" starts at byte 0 of the heading.
    assert_eq!(found[0], crate::find::Found { leaf: 0, range: 0..10 });
    assert_eq!(doc.search("ÉLÉPHANT").len(), 6, "requête accentuée");
    assert_eq!(doc.search("oeuvre").len(), 2, "ligature");
    // No overlap.
    let doc = parse("aaaa");
    assert_eq!(doc.search("aa").iter().map(|f| f.range.clone()).collect::<Vec<_>>(), [0..2, 2..4]);
    // A character folded into several letters: at most one occurrence
    // touches it; "STRASSE" finds it.
    let doc = parse("Straße");
    assert_eq!(doc.search("s").iter().map(|f| f.range.clone()).collect::<Vec<_>>(), [0..1, 4..6]);
    assert_eq!(doc.search("STRASSE").len(), 1, "ß non plié");
    // An occurrence that ends on a multi-byte character ends after it.
    let doc = parse("un café");
    assert_eq!(doc.search("cafe"), [crate::find::Found { leaf: 0, range: 3..8 }]);
    // Nothing for an empty query.
    assert!(doc.search("").is_empty());
    // A diagram or a formula, displayed as an image, is not searched.
    let doc = parse("Un x.\n\n```mermaid\ngraph TD; x-->y\n```\n\n$$\nx\n$$\n\nEt $x$ inline.");
    let hits: Vec<&str> = doc.search("x").iter().map(|f| doc.text(f.leaf).content.as_str()).collect();
    assert_eq!(hits, ["Un x."], "source d'image cherchée");
    // Wherever they are.
    let doc = parse("Un x.\n\n> $$\n> x\n> $$\n\n- ```mermaid\n  graph TD; x\n  ```");
    let hits: Vec<&str> = doc.search("x").iter().map(|f| doc.text(f.leaf).content.as_str()).collect();
    assert_eq!(hits, ["Un x."], "image d'une citation ou d'une liste cherchée");
}

// C69 — a URL in inline code is a link to itself, the code keeping
// its style; a code block is never linked.
#[test]
fn c69_urls_in_inline_code_are_links() {
    let t =
        only_paragraph("Voir `https://drive.google.com/drive/folders/1eth` et `cd http://x.org/a).` puis `ftp://y`.");
    let links: Vec<(&str, String, bool)> =
        pieces(&t).into_iter().filter_map(|(p, s)| s.link.clone().map(|u| (p, u, s.code))).collect();
    let want = |u: &'static str| (u, u.to_string(), true);
    assert_eq!(links, [want("https://drive.google.com/drive/folders/1eth"), want("http://x.org/a")]);
    let codes: Vec<&str> = pieces(&t).into_iter().filter(|(_, s)| s.code && s.link.is_none()).map(|(p, _)| p).collect();
    assert_eq!(codes, ["cd ", ").", "ftp://y"], "texte autour du lien");
    // Code inside an explicit link keeps that link.
    let t = only_paragraph("[`https://a.org`](https://b.org)");
    assert_eq!(pieces(&t).into_iter().filter_map(|(_, s)| s.link).collect::<Vec<_>>(), ["https://b.org"]);
    // A code block is never linked.
    let doc = parse("```\nhttps://x.org\n```");
    assert!(doc.leaves.iter().all(|l| l.text.spans.iter().all(|s| s.style.link.is_none())), "bloc de code lié");
}

// C73 — an HTML block that is only an image: source, alt text, size,
// centering, dark source; otherwise literal.
#[test]
fn c73_html_picture_is_an_image() {
    let md = "<picture>\n  <source media=\"(prefers-color-scheme: dark)\" srcset=\"logo-light.svg\">\n  <img src=\"logo.svg\" alt=\"maud\" height=\"64\">\n</picture>\n\nSuite.";
    let doc = parse(md);
    let Block::Image { src, alt, dark, width, height, center } = &doc.blocks[0] else {
        panic!("image attendue : {:?}", doc.blocks)
    };
    assert_eq!(
        (src.as_str(), alt.as_str(), dark.as_deref(), *width, *height, *center),
        ("logo.svg", "maud", Some("logo-light.svg"), None, Some(64.), false)
    );
    let doc = parse("<p align=\"center\">\n  <img src='a.png' width=\"120px\" alt=\"A\"/>\n</p>");
    let Block::Image { src, width, center, dark, .. } = &doc.blocks[0] else {
        panic!("image attendue : {:?}", doc.blocks)
    };
    assert_eq!((src.as_str(), *width, *center, dark.as_deref()), ("a.png", Some(120.), true, None));
    // A source for the light theme is not the dark one.
    let doc = parse(
        "<picture>\n<source media=\"(prefers-color-scheme: light)\" srcset=\"l.svg\">\n<img src=\"x.svg\">\n</picture>",
    );
    assert!(matches!(&doc.blocks[0], Block::Image { dark: None, .. }), "source claire prise pour la sombre");
    // Without a source, nothing to show: literal.
    let doc = parse("<img alt=\"sans source\">");
    assert!(matches!(&doc.blocks[..], [Block::Paragraph(_)]), "{:?}", doc.blocks);
}

// C97 — one range of leaves per top-level block, contiguous, together
// covering the whole document.
#[test]
fn c97_block_leaves_cover_the_document() {
    let md = "---\ntitre: x\n---\n\n# T\n\n> [!WARNING] Gare\n> corps\n> - a\n>   - b\n\n![img](x.png)\n\n---\n\n| p | q |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn f() {}\n```\n\nfin[^n]\n\n[^n]: La note.";
    let doc = parse(md);
    let ranges = doc.block_leaves();
    assert_eq!(ranges.len(), doc.blocks.len());
    let mut next = 0;
    for r in &ranges {
        assert_eq!(r.start, next, "trou ou chevauchement : {ranges:?}");
        next = r.end;
    }
    assert_eq!(next, doc.leaves.len(), "feuilles finales oubliées : {ranges:?}");
    let text = |r: &std::ops::Range<LeafId>| r.clone().map(|l| doc.text(l).content.clone()).collect::<Vec<_>>();
    let alert = doc.blocks.iter().position(|b| matches!(b, Block::Alert { .. })).unwrap();
    assert_eq!(text(&ranges[alert]), ["Gare", "corps", "a", "b"], "l'alerte n'a pas toutes ses feuilles");
    let table = doc.blocks.iter().position(|b| matches!(b, Block::Table { .. })).unwrap();
    assert_eq!(text(&ranges[table]), ["p", "q", "1", "2"]);
    let image = doc.blocks.iter().position(|b| matches!(b, Block::Image { .. })).unwrap();
    assert!(ranges[image].is_empty(), "une image n'a pas de feuille");
    assert_eq!(text(&ranges[0]), ["titre", "x"], "le front matter, premier");
    assert_eq!(text(ranges.last().unwrap()), ["La note."], "la note, dernière");
}

// C110 — the changed zone: a single one between the common parts, nothing
// if nothing changed or if the changes are scattered.
#[test]
fn c110_changed_zone() {
    let doc = |paras: &[&str]| parse(&paras.join("\n\n"));
    let base = ["Un.", "Deux.", "Trois.", "Quatre.", "Cinq."];
    let old = doc(&base);
    assert_eq!(old.changed_zone(&doc(&base)), None, "rien de changé");
    // One paragraph changed.
    assert_eq!(old.changed_zone(&doc(&["Un.", "Deux.", "Trois !", "Quatre.", "Cinq."])), Some(2..3), "modifié");
    // Two paragraphs inserted after the second one.
    assert_eq!(
        old.changed_zone(&doc(&["Un.", "Deux.", "A.", "B.", "Trois.", "Quatre.", "Cinq."])),
        Some(2..4),
        "insérés"
    );
    // The last one deleted: the zone is empty, at the end.
    assert_eq!(old.changed_zone(&doc(&["Un.", "Deux.", "Trois.", "Quatre."])), Some(4..4), "supprimé");
    // A changed image, which has no leaf.
    let img = |s: &str| parse(&format!("Un.\n\n![x]({s})\n\nDeux."));
    assert_eq!(img("a.png").changed_zone(&img("b.png")), Some(1..2), "image");
    // Same text, changed attribute: a checked box, a heading level.
    let task = |c: &str| parse(&format!("Un.\n\n- [{c}] tâche\n\nDeux."));
    assert_eq!(task(" ").changed_zone(&task("x")), Some(1..2), "case cochée");
    let level = |h: &str| parse(&format!("Un.\n\n{h} Titre\n\nDeux."));
    assert_eq!(level("##").changed_zone(&level("###")), Some(1..2), "niveau de titre");
    // A heading with the same name inserted above renames the other's anchor:
    // only the insertion counts.
    let twins = |extra: &str| parse(&format!("Un.\n\n{extra}Deux.\n\n## Exemple\n\nTrois."));
    assert_eq!(twins("").changed_zone(&twins("## Exemple\n\n")), Some(1..2), "ancre renommée comptée");
    // A changed style, same text: bold, link target.
    let para = |p: &str| parse(&format!("Un.\n\n{p}\n\nDeux."));
    assert_eq!(para("un mot").changed_zone(&para("un **mot**")), Some(1..2), "gras ignoré");
    assert_eq!(para("[lien](a.md)").changed_zone(&para("[lien](b.md)")), Some(1..2), "cible de lien ignorée");
    // Highlighting alone, cut off by the budget (C44), is not a change.
    let colored = parse("Un.\n\n```rust\nfn main() {}\n```\n\nDeux.");
    let mut plain = colored.clone();
    let code = plain.leaves.iter_mut().find(|l| l.text.content.starts_with("fn")).unwrap();
    assert!(code.text.spans.iter().any(|s| s.style.token.is_some()), "témoin : code coloré");
    let len = code.text.content.len();
    code.text.spans = vec![Span { range: 0..len, style: Style { code: true, ..Style::default() } }];
    assert_eq!(colored.changed_zone(&plain), None, "coloration comptée");
    // Two changes separated by an untouched block: scattered.
    assert_eq!(old.changed_zone(&doc(&["Un !", "Deux.", "Trois !", "Quatre.", "Cinq."])), None, "dispersées");
}

// C129 — the changed blocks: for an equal count, those not identical in their
// place; otherwise the whole zone; nothing changed, none.
#[test]
fn c129_changed_blocks() {
    let doc = |paras: &[&str]| parse(&paras.join("\n\n"));
    let base = ["Un.", "Deux.", "Trois.", "Quatre.", "Cinq."];
    let old = doc(&base);
    assert_eq!(old.changed_blocks(&doc(&base)), Vec::<usize>::new(), "rien de changé");
    assert_eq!(old.changed_blocks(&doc(&["Un !", "Deux.", "Trois !", "Quatre.", "Cinq."])), [0, 2], "dispersées");
    assert_eq!(
        old.changed_blocks(&doc(&["Un.", "Deux.", "A.", "B.", "Trois.", "Quatre.", "Cinq."])),
        [2, 3],
        "insérés"
    );
    assert_eq!(
        old.changed_blocks(&doc(&["A.", "Un.", "Deux.", "Trois.", "Quatre.", "Cinq !"])),
        [0, 1, 2, 3, 4, 5],
        "longueurs différentes : toute la zone"
    );
    // The old zone is the longer one, with a block identical in its place: the whole zone.
    assert_eq!(old.changed_blocks(&doc(&["Un.", "Deux !", "Trois.", "Cinq."])), [1, 2], "ancienne plus longue");
    assert_eq!(old.changed_blocks(&doc(&["Un.", "Deux.", "Trois.", "Quatre."])), Vec::<usize>::new(), "suppression");
}

// C113 — a block is found again by its print: same rank, same rank
// from the end, otherwise the closest; not found, nothing.
#[test]
fn c113_block_located_by_its_print() {
    let doc = |paras: &[&str]| parse(&paras.join("\n\n"));
    let old = doc(&["A.", "B.", "C.", "D.", "E."]);
    let c = old.print(2).unwrap();
    assert_eq!(doc(&["A.", "B !", "C.", "D.", "E."]).locate(&c), Some(2), "même rang");
    assert_eq!(doc(&["Z.", "Y.", "A.", "B.", "C.", "D.", "E."]).locate(&c), Some(4), "même rang depuis la fin");
    assert_eq!(doc(&["C.", "Y.", "A.", "C.", "D.", "Z.", "W.", "V."]).locate(&c), Some(3), "le plus proche");
    assert_eq!(doc(&["A.", "B.", "C modifié.", "D.", "E."]).locate(&c), None, "modifié : introuvable");
}

/// The paragraph of `md` read in `flavor`.
fn paragraph_in(md: &str, flavor: Flavor) -> Text {
    let doc = parse_with(md, flavor);
    match doc.blocks.as_slice() {
        [Block::Paragraph(leaf), ..] => doc.text(*leaf).clone(),
        other => panic!("un paragraphe attendu, obtenu {other:?}"),
    }
}

/// The links of a text: (text, url).
fn links(t: &Text) -> Vec<(String, String)> {
    pieces(t).into_iter().filter_map(|(s, st)| st.link.map(|l| (s.to_owned(), l))).collect()
}

// C153 — in GitHub's flavor, Obsidian's syntax stays text, exactly as with
// `parse`; the same document in Obsidian's flavor gives a link.
#[test]
fn c153_github_flavor_is_unchanged() {
    let md = "Voir [[note]], ![[doc.pdf]], ==fort== et %%caché%%. ^abc123\n\n> [!info]\n> Dedans.\n";
    let gfm = parse_with(md, Flavor::Gfm);
    assert_eq!(gfm, parse(md), "parse et la saveur GitHub divergent");
    let text = paragraph_in(md, Flavor::Gfm);
    assert_eq!(
        text.content, "Voir [[note]], ![[doc.pdf]], ==fort== et %%caché%%. ^abc123",
        "syntaxe Obsidian lue en GitHub"
    );
    assert!(links(&text).is_empty(), "un lien en saveur GitHub : {:?}", links(&text));
    assert!(matches!(gfm.blocks[1], Block::Quote(_)), "[!info] n'est pas une citation : {:?}", gfm.blocks[1]);
    let obsidian = paragraph_in(md, Flavor::Obsidian);
    assert_eq!(links(&obsidian)[0], ("note".to_owned(), "wiki:note".to_owned()), "témoin : pas de lien en Obsidian");
}

// C155 — `[[note]]` is a link labelled `note`, `[[note|label]]` labelled `label`.
#[test]
fn c155_wikilink_label() {
    let text = paragraph_in("Voir [[note]] et [[dossier/autre|une autre]].", Flavor::Obsidian);
    assert_eq!(
        links(&text),
        [("note".to_owned(), "wiki:note".to_owned()), ("une autre".to_owned(), "wiki:dossier/autre".to_owned())]
    );
}

// C155 — `[[photo.png]]` alone stays a link: only `![[…]]` is an image.
#[test]
fn c155_lone_wikilink_stays_a_link() {
    let text = paragraph_in("[[photo.png]]", Flavor::Obsidian);
    assert_eq!(links(&text), [("photo.png".to_owned(), "wiki:photo.png".to_owned())]);
}

// C157 — the heading written in clear becomes its anchor; alone, an anchor of
// this document.
#[test]
fn c157_wikilink_heading_is_an_anchor() {
    let text = paragraph_in("[[note#Un Titre]] et [[#Plus bas]].", Flavor::Obsidian);
    let urls: Vec<String> = links(&text).into_iter().map(|(_, u)| u).collect();
    assert_eq!(urls, ["wiki:note#un-titre", "#plus-bas"]);
}

/// The image block of `md`: (src, alt, width, height).
fn image_in(md: &str, flavor: Flavor) -> (String, String, Option<f32>, Option<f32>) {
    match parse_with(md, flavor).blocks.as_slice() {
        [Block::Image { src, alt, width, height, .. }] => (src.clone(), alt.clone(), *width, *height),
        other => panic!("une image attendue, obtenu {other:?}"),
    }
}

// C159 — `![[image.png]]` alone is an image of the vault; `|300` its width,
// `|300x200` too, the height along.
#[test]
fn c159_embedded_image_and_its_size() {
    let o = Flavor::Obsidian;
    assert_eq!(image_in("![[photo.png]]", o), ("wiki:photo.png".into(), "photo.png".into(), None, None));
    assert_eq!(image_in("![[photo.png|300]]", o).2, Some(300.), "taille ignorée");
    assert_eq!(
        image_in("![[photo.PNG|300x200]]", o).2..=image_in("![[photo.PNG|300x200]]", o).3,
        Some(300.)..=Some(200.)
    );
}

// C160 — `![text|300](x.png)`: in both flavors, a width (and a height), the
// alt text without it; no number after the last bar, the alt text whole.
#[test]
fn c160_size_in_alt_text_in_both_flavors() {
    for flavor in [Flavor::Gfm, Flavor::Obsidian] {
        assert_eq!(
            image_in("![Le logo|300](logo.png)", flavor),
            ("logo.png".into(), "Le logo".into(), Some(300.), None)
        );
        assert_eq!(image_in("![a|b|120x80](x.png)", flavor), ("x.png".into(), "a|b".into(), Some(120.), Some(80.)));
        assert_eq!(image_in("![a|b](x.png)", flavor).1, "a|b", "texte alternatif coupé");
        assert_eq!(image_in("![a|0](x.png)", flavor).1, "a|0", "taille nulle acceptée");
        assert_eq!(image_in("![a| 300](x.png)", flavor).2, Some(300.), "espaces refusés");
        assert_eq!(image_in("![a|300x](x.png)", flavor).1, "a|300x", "300x pris pour une taille");
    }
}

// C161 — another embedded file, or a note, is a link to it.
#[test]
fn c161_other_embeds_are_links() {
    for md in ["![[rapport.pdf]]", "![[une note]]"] {
        let text = paragraph_in(md, Flavor::Obsidian);
        let name = md.trim_start_matches("![[").trim_end_matches("]]");
        assert_eq!(links(&text), [(name.to_owned(), format!("wiki:{name}"))], "{md}");
    }
}

/// The alert of `md` in Obsidian's flavor: (kind, title, body's first text).
fn callout(md: &str) -> (AlertKind, Option<String>, String) {
    let doc = parse_with(md, Flavor::Obsidian);
    match doc.blocks.as_slice() {
        [Block::Alert { kind, title, body }] => {
            let first = match body.first() {
                Some(Block::Paragraph(leaf)) => doc.text(*leaf).content.clone(),
                other => panic!("corps inattendu : {other:?}"),
            };
            (*kind, title.map(|t| doc.text(t).content.clone()), first)
        }
        other => panic!("un encadré attendu pour {md:?}, obtenu {other:?}"),
    }
}

// C162 — Obsidian's callouts: the alert of the nearest colour, its written
// title, or else its type's name; unknown, a note; folded, open.
#[test]
fn c162_obsidian_callouts() {
    assert_eq!(callout("> [!info] Mon titre\n> Corps."), (AlertKind::Note, Some("Mon titre".into()), "Corps.".into()));
    assert_eq!(callout("> [!bug]\n> Corps."), (AlertKind::Caution, Some("Bug".into()), "Corps.".into()));
    assert_eq!(
        callout("> [!état-des-lieux]\n> Corps."),
        (AlertKind::Note, Some("État des lieux".into()), "Corps.".into())
    );
    assert_eq!(callout("> [!note]-\n> Corps."), (AlertKind::Note, None, "Corps.".into()), "replié non ouvert");
    assert_eq!(callout("> [!NOTE]\n> Corps.").1, None, "une alerte GitHub garde son libellé");
    use AlertKind::*;
    let table = [
        (Note, &["note", "info", "todo", "quote", "cite"][..]),
        (Tip, &["tip", "hint", "abstract", "summary", "tldr", "success", "check", "done"]),
        (Important, &["important", "example"]),
        (Warning, &["warning", "caution", "attention", "question", "help", "faq"]),
        (Caution, &["failure", "fail", "missing", "danger", "error", "bug"]),
    ];
    for (kind, names) in table {
        for name in names {
            assert_eq!(callout(&format!("> [!{name}]\n> x")).0, kind, "{name}");
        }
    }
    // Maud's translated label for GitHub's four; the others, their name.
    for name in ["note", "tip", "important", "warning"] {
        assert_eq!(callout(&format!("> [!{name}]\n> x")).1, None, "{name} sans son libellé traduit");
    }
    assert_eq!(callout("> [!caution]\n> x").1.as_deref(), Some("Caution"), "caution pris pour un type GitHub");
    assert_eq!(callout("> [!CAUTION]\n> x"), (Warning, Some("Caution".into()), "x".into()), "CAUTION hors d'Obsidian");
    assert_eq!(callout("> [! ]\n> x"), (Note, None, "x".into()), "type vide");
    assert_eq!(callout("> [!note]+\n> x"), (Note, None, "x".into()), "déplié");
    assert_eq!(callout("> [!info|large] Titre\n> x").1.as_deref(), Some("Titre"), "métadonnée dans le titre");
    // Nested, and in a list.
    let doc = parse_with("> [!tip] Dehors\n> > [!bug] Dedans\n> > x", Flavor::Obsidian);
    let nested = match doc.blocks.as_slice() {
        [Block::Alert { kind: Tip, body, .. }] => matches!(body.as_slice(), [Block::Alert { kind: Caution, .. }]),
        _ => false,
    };
    assert!(nested, "encadré imbriqué : {:?}", doc.blocks);
    let doc = parse_with("- Point\n\n  > [!info]\n  > x", Flavor::Obsidian);
    let Block::List { items, .. } = &doc.blocks[0] else { panic!("liste attendue") };
    assert!(items[0].body.iter().any(|b| matches!(b, Block::Alert { kind: Note, .. })), "encadré dans une liste");
}

// C163 — `%%comments%%`, inline or as a block, are not in the document: not
// drawn, searched or copied.
#[test]
fn c163_comments_are_left_out() {
    let doc = parse_with("Avant %%caché%% après.\n\n%%\nBloc caché.\n%%\n\nFin.", Flavor::Obsidian);
    let all = doc.selected_text(&doc.select_all());
    assert!(!all.contains("caché"), "commentaire présent : {all:?}");
    assert!(
        all.contains("Avant") && all.contains("après") && all.contains("Fin"),
        "témoin : le texte autour : {all:?}"
    );
    // Alone on its line: no empty paragraph.
    let doc = parse_with("Avant.\n\n%% à faire %%\n\nFin.", Flavor::Obsidian);
    assert_eq!(doc.selected_text(&doc.select_all()), "Avant.\n\nFin.", "paragraphe vide laissé");
    // At the end of a heading: no space, the anchor of the text.
    assert_eq!(anchors_in("# Plan %%à revoir%%\n"), ["plan"], "ancre faussée par le commentaire");
}

/// The heading anchors of `md` in Obsidian's flavor.
fn anchors_in(md: &str) -> Vec<String> {
    parse_with(md, Flavor::Obsidian)
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Heading { anchor, .. } => Some(anchor.clone()),
            _ => None,
        })
        .collect()
}

// C164 — `==text==` is highlighted, and its text is plain text.
#[test]
fn c164_highlight() {
    let text = paragraph_in("Un ==mot fort== ici.", Flavor::Obsidian);
    assert_eq!(text.content, "Un mot fort ici.");
    let marked: Vec<&str> = pieces(&text).into_iter().filter(|(_, st)| st.highlight).map(|(s, _)| s).collect();
    assert_eq!(marked, ["mot fort"], "surlignage perdu");
}

// C165 — a block id at the end of a paragraph is not drawn.
#[test]
fn c165_block_id_is_hidden() {
    let text = paragraph_in("Une idée. ^abc123", Flavor::Obsidian);
    assert_eq!(text.content, "Une idée.", "identifiant ou espace dessiné");
    assert_eq!(anchors_in("# Plan ^abc\n"), ["plan"], "ancre faussée par l'identifiant");
}

// C173 — the diagrams' engine has the fonts of the reading mode too: a text in
// each family is not drawn as that of a missing one.
#[test]
fn c173_images_know_the_reading_fonts() {
    let drawn = |family: &str, weight: u32| {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"40\">\
             <text x=\"5\" y=\"30\" font-size=\"24\" font-weight=\"{weight}\" font-family=\"{family}\">Il1 0O mg</text></svg>"
        );
        crate::raster::rasterize(&svg, 1.).unwrap().rgba
    };
    let missing = drawn("Famille Absente", 400);
    for family in [crate::fonts::TEXT, crate::fonts::CODE] {
        let regular = drawn(family, 400);
        assert!(regular.iter().any(|&b| b != 0), "{family} : rien de dessiné");
        assert_ne!(regular, missing, "{family} inconnue du moteur d'images");
        assert_ne!(regular, drawn(family, 700), "{family} : pas de gras");
    }
}

/// The top-level blocks, one line each: `>` if centred, then `p text`,
/// `h2#anchor text` or `img source`; anything else by its variant's name.
fn shape(md: &str) -> Vec<String> {
    let doc = parse(md);
    let line = |b: &Block| {
        let of = |leaf: LeafId| (doc.leaves[leaf].center, doc.text(leaf).content.clone());
        let (center, line) = match b {
            Block::Paragraph(leaf) => (of(*leaf).0, format!("p {}", of(*leaf).1)),
            Block::Heading { level, leaf, anchor } => (of(*leaf).0, format!("h{level}#{anchor} {}", of(*leaf).1)),
            Block::Image { src, center, .. } => (*center, format!("img {src}")),
            Block::List { items, .. } => match &items[0].body[0] {
                Block::Paragraph(leaf) => (of(*leaf).0, format!("li {}", of(*leaf).1)),
                other => panic!("élément inattendu : {other:?}"),
            },
            Block::Table { rows, .. } => (of(rows[0].cells[0]).0, "table".into()),
            Block::Code { leaf, .. } => (of(*leaf).0, "code".into()),
            other => panic!("bloc inattendu : {other:?}"),
        };
        if center { format!("> {line}") } else { line }
    };
    doc.blocks.iter().map(line).collect()
}

// C183 — the tags that are read style their text and are not shown; blanks
// collapse, entities are decoded.
#[test]
fn c183_html_text_is_read() {
    let on = |f: fn(&mut Style)| {
        let mut style = Style::default();
        f(&mut style);
        style
    };
    let cases: [(&str, Style); 11] = [
        ("<strong>x</strong>", on(|s| s.strong = true)),
        ("<b>x</b>", on(|s| s.strong = true)),
        ("<em>x</em>", on(|s| s.emphasis = true)),
        ("<i>x</i>", on(|s| s.emphasis = true)),
        ("<code>x</code>", on(|s| s.code = true)),
        ("<kbd>x</kbd>", on(|s| s.code = true)),
        ("<sub>x</sub>", on(|_| {})),
        ("<sup>x</sup>", on(|_| {})),
        ("<a href=\"u?a=1&amp;b=2\">x</a>", on(|s| s.link = Some("u?a=1&b=2".into()))),
        ("<A HREF='u'>x</A>", on(|s| s.link = Some("u".into()))),
        ("<a href=u>x</a>", on(|s| s.link = Some("u".into()))),
    ];
    for (tag, style) in cases {
        let t = only_paragraph(&format!("<p>\n  avant {tag} après\n</p>"));
        assert_eq!(t.content, "avant x après", "{tag}");
        let x = pieces(&t).into_iter().find(|(s, _)| s.contains('x')).unwrap();
        assert_eq!(x.1, style, "{tag}");
        assert!(style == Style::default() || x.0 == "x", "{tag} déborde : {x:?}");
    }
    // One tag in another: both styles, then only the outer one.
    let t = only_paragraph("<p><b>a<i>b</i></b>c</p>");
    let strong = |emphasis| Style { strong: true, emphasis, ..Style::default() };
    assert_eq!(pieces(&t), [("a", strong(false)), ("b", strong(true)), ("c", Style::default())]);
    // Breaks and blanks; a no-break space stays.
    let t = only_paragraph("<p>\n  <br>un   deux\n\t trois  <br/>\n  quatre&nbsp;&nbsp;! <br>\n</p>");
    assert_eq!(t.content, "un deux trois\nquatre\u{a0}\u{a0}!");
    let t = only_paragraph("<p>&lt;p&gt; &amp;amp; &#233;&#xE9; &copy; &inconnue; a & b; 1 < 2</p>");
    assert_eq!(t.content, "<p> &amp; éé © &inconnue; a & b; 1 < 2");
    // A comment is left out, and an empty block shows nothing.
    assert_eq!(shape("<p>a<!-- <b> -->b</p>\n\n<br>\n\n<p></p>\n\nfin"), ["p ab", "p fin"]);
    // A `>` in an attribute does not end the tag.
    assert_eq!(shape("<p><a title=\"a > b\" href=\"u\">x</a></p>"), ["p x"]);
}

// C184 — `align="center"` and `<center>` centre texts, headings and images,
// in inner blocks too; lists, tables and code stay on the left.
#[test]
fn c184_html_centres_its_content() {
    assert_eq!(shape("<p align=\"center\">a</p>"), ["> p a"]);
    assert_eq!(shape("<p align=CENTER>a</p>"), ["> p a"]);
    assert_eq!(shape("<center>a</center>"), ["> p a"]);
    assert_eq!(shape("<h1 align=\"center\">a</h1>"), ["> h1#a a"]);
    assert_eq!(shape("<p>a</p>\n\n<div align=\"right\">b</div>"), ["p a", "p b"]);
    assert_eq!(
        shape("<div align=\"center\"><h2>a</h2><p>b</p><img src=\"c.png\"><p align=\"left\">d</p>e</div>"),
        ["> h2#a a", "> p b", "> img c.png", "p d", "> p e"]
    );
    let md = "<div align=\"center\">\n\n- a\n\n| t |\n|---|\n\n```\nc\n```\n\nfin\n\n</div>";
    assert_eq!(shape(md), ["li a", "table", "code", "> p fin"]);
    // A change of alignment alone is a change (C110).
    let (left, centred) = (parse("<p>a</p>"), parse("<p align=\"center\">a</p>"));
    assert_eq!(left.changed_zone(&centred), Some(0..1));
}

// C185 — a tag outside the list, or without its pair: the block as written.
// Control: without it, the block is read.
#[test]
fn c185_other_html_stays_as_written() {
    assert_eq!(shape("<div><p>a</p></div>"), ["p a"], "témoin");
    for html in [
        "<div><table><tr><td>a</td></tr></table></div>",
        "<details><summary>a</summary>b</details>",
        "<div><ul><li>a</li></ul></div>",
        "<div><video src=\"a.mp4\"></video>a</div>",
        "<div><span>a</span></div>",
        "<div><b-x>a</b-x></div>",
        "<p>a",
        "</p>a",
        "<p><b>a</p>",
        "<p>a</b></p>",
        "<p><b><i>a</b></i></p>",
        "<p>a <b",
        "<p>a <!-- b</p>",
        "<p>a</br></p>",
    ] {
        assert_eq!(contents(html), [(html.to_owned(), true)], "{html}");
    }
}

// C186 — an HTML heading is a heading: its level, its anchor, the table of
// contents.
#[test]
fn c186_html_headings_are_headings() {
    for level in 1..=6u8 {
        let md = format!("<h{level}>Un <em>beau</em> titre</h{level}>");
        assert_eq!(shape(&md), [format!("h{level}#un-beau-titre Un beau titre")]);
    }
    // The same anchor as in Markdown, its number included; what follows the
    // heading is not one.
    assert_eq!(shape("# Titre\n\n<h2>Titre</h2>suite"), ["h1#titre Titre", "h2#titre-1 Titre", "p suite"]);
    let anchor = |md| headings(md)[0].2.clone();
    assert_eq!(anchor("<h1>Un<br>titre</h1>"), anchor("# Un<br>titre"), "<br> dans l'ancre");
    assert_eq!(shape("<h1><p>a</p>b</h1>"), ["h1#a a", "h1#b b"]);
    let doc = parse("<h2>Titre</h2>");
    assert_eq!(doc.toc().iter().map(|e| (e.level, e.anchor, e.text)).collect::<Vec<_>>(), [(2, "titre", "Titre")]);
}

// C187 — a local image has a line of its own, in its place; a remote one
// leaves its alt text in the sentence.
#[test]
fn c187_images_among_text() {
    assert_eq!(shape("<p>a<img src=\"b.png\"><br>c <img src=\"d.png\"></p>"), ["p a", "img b.png", "p c", "img d.png"]);
    let md = "<div><picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"n.svg 2x\"><img src=\"j.svg\" alt=\"J\" width=\"300\"></picture><img src=\"k.svg\" height=\"20px\"></div>";
    let image = |src: &str, alt: &str, dark: Option<&str>, width, height| Block::Image {
        src: src.into(),
        alt: alt.into(),
        dark: dark.map(str::to_owned),
        width,
        height,
        center: false,
    };
    assert_eq!(
        parse(md).blocks,
        [image("j.svg", "J", Some("n.svg"), Some(300.), None), image("k.svg", "", None, None, Some(20.))]
    );
    // Remote: badges make a line of links.
    let t = only_paragraph(
        "<p>\n<a href=\"u\"><img src=\"https://b/ci.svg\" alt=\"CI\"></a>\n<img src=\"HTTPS://b/v.svg\">\n<img src=\"https://b/w.svg\" alt=\" \">\n</p>",
    );
    let link = Style { link: Some("u".into()), ..Style::default() };
    assert_eq!(pieces(&t), [("CI", link.clone()), (" image image", Style::default())]);
    // Alone: an image, unless it is a link (C139).
    assert_eq!(shape("<p><img src=\"https://b/ci.svg\" alt=\"CI\"></p>"), ["img https://b/ci.svg"]);
    let t = only_paragraph("<p><a href=\"u\"><img src=\"https://b/ci.svg\" alt=\"CI\"></a></p>");
    assert_eq!(pieces(&t), [("CI", link)]);
}

// C188 — a tag opened in one block and closed in a later one: the Markdown
// between them is rendered, centred; without its close, it stays visible.
#[test]
fn c188_html_around_markdown() {
    for (open, close) in
        [("<div align=\"center\">", "</div>"), ("<p align=\"center\">", "</p>"), ("<center>", "</center>")]
    {
        let md = format!("{open}\n\n# T\n\n**a**\n\n![i](i.png)\n\n{close}\n\nb");
        assert_eq!(shape(&md), ["> h1#t T", "> p a", "> img i.png", "p b"], "{open}");
    }
    assert_eq!(shape("<div>\n\na\n\n</div>"), ["p a"]);
    // The blocks at both ends have content too.
    let md = "<div align=\"center\">\n<h1>T</h1>\n\na\n\n<p>b</p>\n</div>\n\nc";
    assert_eq!(shape(md), ["> h1#t T", "> p a", "> p b", "p c"]);
    // Never closed: as written, and nothing is centred; what is paired inside is read.
    let md = "<div align=\"center\">\n\na\n\n<p align=\"center\">b</p>";
    assert_eq!(shape(md), ["p <div align=\"center\">", "p a", "> p b"]);
    // Nor are the two ends of a pair when one of them is not read.
    let md = "<div align=\"center\">\n\na\n\n<nav></nav></div>\n\nb";
    assert_eq!(shape(md), ["p <div align=\"center\">", "p a", "p <nav></nav></div>", "p b"]);
    let md = "<div align=\"center\">\n\na\n\n</div><b>";
    assert_eq!(shape(md), ["p <div align=\"center\">", "p a", "p </div><b>"]);
    let md = "<div align=\"center\"><b>\n\na\n\n</div>";
    assert_eq!(shape(md), ["p <div align=\"center\"><b>", "p a", "p </div>"]);
    // The other tags close in their own block.
    assert_eq!(shape("<b>\n\na\n\n</b>"), ["p <b>", "p a", "p </b>"]);
}

// C190 — what is searched is what is shown.
#[test]
fn c190_html_text_is_searched_without_its_tags() {
    let doc = parse("<p align=\"center\">un <b>chat</b> noir</p>");
    let found: Vec<_> = doc.search("chat noir").into_iter().map(|f| (f.leaf, f.range)).collect();
    assert_eq!(found, [(0, 3..12)]);
    assert!(doc.search("center").is_empty(), "balise trouvée");
}

// C192 — Maud's own READMEs, the reason for all this, show no tag.
#[test]
fn c192_readmes_show_no_tag() {
    for (name, md, tagline) in [
        ("README.md", include_str!("../../../README.md"), "A native, minimalist Markdown reader"),
        ("README.fr.md", include_str!("../../../README.fr.md"), "Un lecteur Markdown natif et minimaliste"),
    ] {
        let doc = parse(md);
        for block in doc.flat() {
            if let Block::Paragraph(leaf) | Block::Heading { leaf, .. } = block {
                for (piece, style) in pieces(doc.text(*leaf)) {
                    assert!(style.code && !piece.contains("</") || !piece.contains('<'), "{name} : {piece}");
                }
            }
        }
        let first = doc.leaves.first().unwrap();
        assert!(first.center && first.text.content.starts_with(tagline), "{name} : en-tête {:?}", first.text.content);
    }
}
