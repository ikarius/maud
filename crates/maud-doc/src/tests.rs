use super::*;

/// Les plages d'un texte, lues comme (morceau de texte, style).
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

/// Les titres, à toute profondeur (un titre cité compte).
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

/// Le texte d'une feuille, par son numéro.
fn leaf(doc: &Document, id: LeafId) -> &str {
    &doc.text(id).content
}

// C1 — niveau ATX et Setext, ancre au slug GitHub.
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

// C23 — texte à plat, plages contiguës et styles exacts.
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
    // Le saut simple après « puis » fusionne avec le texte voisin de même style.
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

// C24 — saut simple → espace, saut dur → \n.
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

// C6 — le front matter n'apparaît pas.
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
    // Imbriqué, ou invalide : son YAML en bloc de code.
    for md in ["---\nauteur:\n  nom: x\n---\n\nSuite.", "---\nclé: [non fermé\n---\n\nSuite."] {
        let doc = parse(md);
        let Block::FrontMatter(inner) = &doc.blocks[0] else { panic!("{md:?} : {:?}", doc.blocks) };
        assert!(matches!(inner.as_ref(), Block::Code { lang: Some(l), .. } if l == "yaml"), "{md:?} : {inner:?}");
        assert_eq!(doc.front_matter, 1);
    }
    // Vide (rien que des commentaires) : rien.
    let doc = parse("---\n# rien\n---\n\nSuite.");
    assert!(matches!(doc.blocks.as_slice(), [Block::Paragraph(_)]), "{:?}", doc.blocks);
    assert_eq!(doc.front_matter, 0);
}

/// Le contenu de chaque feuille, lu comme (texte, tout en style code ?).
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

// C26 (remplacé) → C2–C5, C35 : chaque bloc a désormais son type.

// C2 — bloc de code : source au caractère près, langue = premier mot.
#[test]
fn c2_code_block_keeps_exact_source_and_language() {
    let doc = parse("```rust ignore\n\tlet  x;\n\n\n```\n\n```\nnu\n```");
    let [Block::Code { lang, leaf: l }, Block::Code { lang: none, .. }] = doc.blocks.as_slice() else {
        panic!("deux blocs de code attendus : {:?}", doc.blocks);
    };
    assert_eq!(lang.as_deref(), Some("rust"));
    assert_eq!(none, &None);
    // Ligne vide finale de comrak exclue, lignes vides voulues gardées.
    assert_eq!(leaf(&doc, *l), "\tlet  x;\n\n");
    assert!(doc.text(*l).spans.iter().all(|s| s.style.code));
}

// C3 — mermaid n'est jamais un bloc de code.
#[test]
fn c3_mermaid_block_is_not_code() {
    let doc = parse("```mermaid\ngraph TD; A-->B\n```");
    let [Block::Mermaid { leaf: l }] = doc.blocks.as_slice() else {
        panic!("un bloc mermaid attendu : {:?}", doc.blocks);
    };
    assert_eq!(leaf(&doc, *l), "graph TD; A-->B");
}

// C4 — alertes typées, citation ordinaire, blocs intérieurs gardés.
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

// C5 — tableaux : alignements, en-tête, cellules.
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

// C35 — listes : départ, imbrication, tâches ; filet.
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

// C7 — HTML minimal : br, kbd, sub/sup, commentaires, le reste en littéral.
#[test]
fn c7_minimal_html_is_translated_the_rest_kept_literal() {
    let t = only_paragraph("a<br>b <kbd>Ctrl</kbd>+C H<sub>2</sub>O <span>x</span> <!-- caché --> z");
    assert_eq!(t.content, "a\nb Ctrl+C H2O <span>x</span>  z");
    assert!(pieces(&t).contains(&("Ctrl", Style { code: true, ..Style::default() })));
    assert!(pieces(&t).iter().all(|(s, st)| !st.code || *s == "Ctrl"), "seul Ctrl est en code");
    // Commentaire en bloc : rien ne s'affiche ; autre bloc HTML : littéral.
    assert_eq!(contents("<!-- note\nprivée -->\n\n<div>h</div>\n"), vec![("<div>h</div>".into(), true)]);
}

#[test]
fn c7_heading_anchor_ignores_html_tags() {
    assert_eq!(headings("# a <b>x</b>"), vec![(1, "a <b>x</b>".into(), "a-x".into())]);
}

// C40 — notes de bas de page : rang de première citation, fin de document.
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

// C39 — image seule : bloc ; chemin résolu depuis le dossier du document.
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
    // Un % qui n'introduit pas d'octet reste tel quel.
    assert_eq!(resolve("100%.png", dir), ImageSrc::Local("/home/x/notes/100%.png".into()));
}

#[test]
fn c7_tag_variants_comments_and_orphans() {
    assert_eq!(only_paragraph("a<br/>b<br />c<BR>d").content, "a\nb\nc\nd");
    assert_eq!(only_paragraph("E=mc<sup>2</sup>").content, "E=mc2");
    // Nom voisin d'une balise traduite : littéral.
    assert_eq!(only_paragraph("a<br-x>b <sup-x>y</sup-x>").content, "a<br-x>b <sup-x>y</sup-x>");
    // Un </kbd> orphelin ne met rien en code.
    let t = only_paragraph("a </kbd> b");
    assert_eq!(t.content, "a  b");
    assert!(t.spans.iter().all(|s| !s.style.code));
    // Un bloc qui n'est pas qu'un commentaire reste littéral.
    assert_eq!(contents("<!-- c --> <b>x</b>\n"), vec![("<!-- c --> <b>x</b>".into(), true)]);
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

// C39 refus : seul un fichier ordinaire et raisonnable se lit ; témoin : une petite image.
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

// C8 — un bloc de code d'un document passe par la coloration.
#[test]
fn c8_document_code_block_is_colored() {
    let doc = parse("```rust\nfn main() {}\n```");
    let [Block::Code { leaf, .. }] = doc.blocks.as_slice() else { panic!("un bloc de code attendu") };
    let text = doc.text(*leaf);
    let fn_span = text.spans.iter().find(|s| &text.content[s.range.clone()] == "fn").expect("plage « fn »");
    assert_eq!(fn_span.style.token, Some(crate::syntax::Token::Keyword));
}

// C9 — un bloc sans langue reste une plage neutre, même si une grammaire le colorerait.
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

// C56 — `$…$` est une plage maths qui garde ses délimiteurs ; `$$…$$` un bloc.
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
    // Une ligne vide ou de la syntaxe Markdown dans le bloc restent des maths.
    let doc = parse("$$\na * b\n\nc * d\n$$");
    let [Block::Math { leaf: l }] = doc.blocks.as_slice() else { panic!("bloc maths coupé : {:?}", doc.blocks) };
    assert_eq!(leaf(&doc, *l), "$$\na * b\n\nc * d\n$$");

    // Ce qui n'est pas des maths reste du texte.
    for md in ["Il coûte 5 $ et 10 $.", r"Un \$ échappé, $ seul.", "Du `$x$` en code."] {
        let t = only_paragraph(md);
        assert!(t.spans.iter().all(|s| !s.style.math), "{md:?} lu comme des maths");
    }
    let doc = parse("```sh\necho $HOME\n```");
    assert!(matches!(doc.blocks.as_slice(), [Block::Code { .. }]));

    // Deux formules accolées restent deux plages.
    let t = only_paragraph("Soit $a$$b$.");
    let math: Vec<&str> = pieces(&t).into_iter().filter(|(_, s)| s.math).map(|(p, _)| p).collect();
    assert_eq!(math, ["$a$", "$b$"], "formules accolées fusionnées");
    // `$$x$$` suivi de texte, ou `$x$` seul, reste un paragraphe ; au fil du
    // texte, `$$x$$` garde ses délimiteurs.
    for (md, formula) in [("$$x$$ et la suite.", "$$x$$"), ("$x$", "$x$"), ("a $$x$$ b", "$$x$$")] {
        let t = only_paragraph(md);
        assert_eq!(t.content, md, "{md:?} : texte perdu");
        assert!(pieces(&t).iter().any(|(p, s)| s.math && *p == formula), "{md:?} : plage maths {formula} attendue");
    }

    // La copie de tout le document rend la source.
    let doc = parse("Soit $x$.\n\n$$\ny^2\n$$");
    assert_eq!(doc.selected_text(&doc.select_all()), "Soit $x$.\n\n$$\ny^2\n$$");
}

// C21 — la table des matières : ordre du document, niveau, texte, ancre.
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

// C66 — la cible d'un lien interne : titre par son ancre, décodée, en
// minuscules à défaut ; note par son appel ; rien pour une ancre inconnue.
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

// C22 — la recherche : toutes les occurrences, sans casse ni accents, partout
// où du texte s'affiche ; plages d'octets aux bornes de caractères.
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
    // La plage nomme ses octets : « Éléphant » commence à l'octet 0 du titre.
    assert_eq!(found[0], crate::find::Found { leaf: 0, range: 0..10 });
    assert_eq!(doc.search("ÉLÉPHANT").len(), 6, "requête accentuée");
    assert_eq!(doc.search("oeuvre").len(), 2, "ligature");
    // Sans chevauchement.
    let doc = parse("aaaa");
    assert_eq!(doc.search("aa").iter().map(|f| f.range.clone()).collect::<Vec<_>>(), [0..2, 2..4]);
    // Un caractère plié en plusieurs lettres : une occurrence au plus le
    // touche ; « STRASSE » le trouve.
    let doc = parse("Straße");
    assert_eq!(doc.search("s").iter().map(|f| f.range.clone()).collect::<Vec<_>>(), [0..1, 4..6]);
    assert_eq!(doc.search("STRASSE").len(), 1, "ß non plié");
    // Une occurrence qui finit sur un caractère multi-octet finit après lui.
    let doc = parse("un café");
    assert_eq!(doc.search("cafe"), [crate::find::Found { leaf: 0, range: 3..8 }]);
    // Rien pour une requête vide.
    assert!(doc.search("").is_empty());
    // Un diagramme ou une formule, affichés en image, ne sont pas cherchés.
    let doc = parse("Un x.\n\n```mermaid\ngraph TD; x-->y\n```\n\n$$\nx\n$$\n\nEt $x$ inline.");
    let hits: Vec<&str> = doc.search("x").iter().map(|f| doc.text(f.leaf).content.as_str()).collect();
    assert_eq!(hits, ["Un x."], "source d'image cherchée");
    // Où qu'elles soient.
    let doc = parse("Un x.\n\n> $$\n> x\n> $$\n\n- ```mermaid\n  graph TD; x\n  ```");
    let hits: Vec<&str> = doc.search("x").iter().map(|f| doc.text(f.leaf).content.as_str()).collect();
    assert_eq!(hits, ["Un x."], "image d'une citation ou d'une liste cherchée");
}

// C69 — une URL dans du code inline est un lien vers elle-même, le code
// gardant son style ; un bloc de code n'est jamais lié.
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
    // Un code dans un lien explicite garde ce lien.
    let t = only_paragraph("[`https://a.org`](https://b.org)");
    assert_eq!(pieces(&t).into_iter().filter_map(|(_, s)| s.link).collect::<Vec<_>>(), ["https://b.org"]);
    // Un bloc de code n'est jamais lié.
    let doc = parse("```\nhttps://x.org\n```");
    assert!(doc.leaves.iter().all(|l| l.text.spans.iter().all(|s| s.style.link.is_none())), "bloc de code lié");
}

// C73 — un bloc HTML qui n'est qu'une image : source, alternative, taille,
// centrage, source sombre ; sinon littéral.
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
    // Une source pour le thème clair n'est pas la sombre.
    let doc = parse(
        "<picture>\n<source media=\"(prefers-color-scheme: light)\" srcset=\"l.svg\">\n<img src=\"x.svg\">\n</picture>",
    );
    assert!(matches!(&doc.blocks[0], Block::Image { dark: None, .. }), "source claire prise pour la sombre");
    // Deux images, une autre balise, du texte : littéral.
    for md in [
        "<p><img src=\"a.png\"><img src=\"b.png\"></p>",
        "<div><b>x</b><img src=\"a.png\"></div>",
        "<p>Logo <img src=\"a.png\"></p>",
        "<img alt=\"sans source\">",
    ] {
        let doc = parse(md);
        assert!(matches!(&doc.blocks[..], [Block::Paragraph(_)]), "{md:?} : {:?}", doc.blocks);
    }
}

// C97 — une plage de feuilles par bloc de premier niveau, contiguës, qui
// couvrent tout le document.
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

// C110 — la zone modifiée : unique entre les parties communes, rien si
// rien n'a changé ou si les modifications sont dispersées.
#[test]
fn c110_changed_zone() {
    let doc = |paras: &[&str]| parse(&paras.join("\n\n"));
    let base = ["Un.", "Deux.", "Trois.", "Quatre.", "Cinq."];
    let old = doc(&base);
    assert_eq!(old.changed_zone(&doc(&base)), None, "rien de changé");
    // Un paragraphe modifié.
    assert_eq!(old.changed_zone(&doc(&["Un.", "Deux.", "Trois !", "Quatre.", "Cinq."])), Some(2..3), "modifié");
    // Deux paragraphes insérés après le deuxième.
    assert_eq!(
        old.changed_zone(&doc(&["Un.", "Deux.", "A.", "B.", "Trois.", "Quatre.", "Cinq."])),
        Some(2..4),
        "insérés"
    );
    // Le dernier supprimé : la zone est vide, à la fin.
    assert_eq!(old.changed_zone(&doc(&["Un.", "Deux.", "Trois.", "Quatre."])), Some(4..4), "supprimé");
    // Une image changée, sans feuille.
    let img = |s: &str| parse(&format!("Un.\n\n![x]({s})\n\nDeux."));
    assert_eq!(img("a.png").changed_zone(&img("b.png")), Some(1..2), "image");
    // Même texte, attribut changé : une case cochée, un niveau de titre.
    let task = |c: &str| parse(&format!("Un.\n\n- [{c}] tâche\n\nDeux."));
    assert_eq!(task(" ").changed_zone(&task("x")), Some(1..2), "case cochée");
    let level = |h: &str| parse(&format!("Un.\n\n{h} Titre\n\nDeux."));
    assert_eq!(level("##").changed_zone(&level("###")), Some(1..2), "niveau de titre");
    // Un titre homonyme inséré au-dessus renomme l'ancre de l'autre : seule
    // l'insertion compte.
    let twins = |extra: &str| parse(&format!("Un.\n\n{extra}Deux.\n\n## Exemple\n\nTrois."));
    assert_eq!(twins("").changed_zone(&twins("## Exemple\n\n")), Some(1..2), "ancre renommée comptée");
    // Un style changé, sans le texte : gras, cible d'un lien.
    let para = |p: &str| parse(&format!("Un.\n\n{p}\n\nDeux."));
    assert_eq!(para("un mot").changed_zone(&para("un **mot**")), Some(1..2), "gras ignoré");
    assert_eq!(para("[lien](a.md)").changed_zone(&para("[lien](b.md)")), Some(1..2), "cible de lien ignorée");
    // La coloration seule, coupée par le budget (C44), n'est pas une modification.
    let colored = parse("Un.\n\n```rust\nfn main() {}\n```\n\nDeux.");
    let mut plain = colored.clone();
    let code = plain.leaves.iter_mut().find(|l| l.text.content.starts_with("fn")).unwrap();
    assert!(code.text.spans.iter().any(|s| s.style.token.is_some()), "témoin : code coloré");
    let len = code.text.content.len();
    code.text.spans = vec![Span { range: 0..len, style: Style { code: true, ..Style::default() } }];
    assert_eq!(colored.changed_zone(&plain), None, "coloration comptée");
    // Deux modifications séparées par un bloc intact : dispersées.
    assert_eq!(old.changed_zone(&doc(&["Un !", "Deux.", "Trois !", "Quatre.", "Cinq."])), None, "dispersées");
}

// C113 — un bloc se retrouve par son empreinte : même rang, même rang
// depuis la fin, sinon le plus proche ; introuvable, rien.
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
