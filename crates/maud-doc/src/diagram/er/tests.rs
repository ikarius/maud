use resvg::usvg::roxmltree::{Document, Node};

use super::super::tests::light;
use super::*;

const CASE: &str = r#"erDiagram
    a ||--o{ b : "un libellé long"
    a }|..|| c : court
    a {
        uuid id PK, FK "NULL when disconnected"
        varchar sans_commentaire
        text nom "unique avec un commentaire très long qui doit passer à la ligne"
    }"#;

/// Crowded: a relation to itself, two between the same entities, one that skips a rank.
const CROWD: &str = "erDiagram
    CUSTOMER ||--o{ ORDER : places
    CUSTOMER }|..|{ ADDRESS : uses
    ORDER ||--|{ LINE-ITEM : contains
    ORDER }o--|| ADDRESS : \"shipped to\"
    ORDER |o--o| INVOICE : \"billed by\"
    PRODUCT ||--o{ LINE-ITEM : \"ordered in\"
    CATEGORY }|--|{ PRODUCT : groups
    CATEGORY |o--o{ CATEGORY : parent
    CUSTOMER ||--o{ INVOICE : pays
    INVOICE }o--|| ADDRESS : \"departs from\"
    INVOICE }o--|| ADDRESS : \"arrives at\"
    CUSTOMER { string name
        string email UK }
    ORDER { int id PK
        date created \"UTC\" }";

fn number(n: Node, name: &str) -> f32 {
    n.attribute(name).unwrap().parse().unwrap()
}

fn rect(n: Node) -> Rect {
    let (x, y) = (number(n, "x"), number(n, "y"));
    (x, y, x + number(n, "width"), y + number(n, "height"))
}

/// The points of a path made of lines.
fn points(n: Node) -> Vec<Point> {
    let numbers: Vec<f32> = n.attribute("d").unwrap().split_whitespace().filter_map(|w| w.parse().ok()).collect();
    numbers.chunks(2).map(|p| (p[0], p[1])).collect()
}

#[derive(Debug)]
struct Drawn {
    /// The frame of each entity, its texts in reading order and how many rules separate its rows.
    entities: Vec<(Rect, Vec<String>, usize)>,
    /// The lines of the relations, without their signs.
    routes: Vec<Vec<Point>>,
    /// The signs, two for each relation: their name, their points, their circle.
    signs: Vec<(String, Vec<Point>, Option<Point>)>,
    labels: Vec<Rect>,
}

fn drawn(source: &str) -> Drawn {
    let svg = svg(source, &light()).expect("diagramme non lu");
    let doc = Document::parse(&svg).unwrap();
    let root = doc.root_element();
    let mut d = Drawn { entities: Vec::new(), routes: Vec::new(), signs: Vec::new(), labels: Vec::new() };
    for n in root.children().skip(1) {
        match (n.tag_name().name(), n.attribute("class")) {
            ("g", Some("entity")) => {
                let texts = n.children().filter(|c| c.has_tag_name("text")).map(|c| c.text().unwrap().to_owned());
                let rows = n.children().filter(|c| c.attribute("class") == Some("row")).count();
                d.entities.push((rect(n.first_child().unwrap()), texts.collect(), rows));
            }
            ("g", Some(sign)) => {
                let ring = n.children().find(|c| c.has_tag_name("circle")).map(|c| (number(c, "cx"), number(c, "cy")));
                d.signs.push((sign.to_owned(), points(n.first_child().unwrap()), ring));
            }
            ("path", _) => d.routes.push(points(n)),
            ("rect", _) => d.labels.push(rect(n)),
            _ => {}
        }
    }
    d
}

fn inside(p: Point, r: Rect) -> bool {
    p.0 > r.0 + 0.2 && p.0 < r.2 - 0.2 && p.1 > r.1 + 0.2 && p.1 < r.3 - 0.2
}

/// The rectangle around a sign.
fn around(sign: &(String, Vec<Point>, Option<Point>)) -> Rect {
    let ring = sign.2.iter().flat_map(|c| [(c.0 - 4.5, c.1 - 4.5), (c.0 + 4.5, c.1 + 4.5)]);
    let all = sign.1.iter().copied().chain(ring).map(|p| (p.0, p.1, p.0, p.1));
    all.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))).unwrap()
}

// C194 — a row for each attribute, with everything its source says.
#[test]
fn c194_an_attribute_keeps_all_its_words() {
    let d = drawn(CASE);
    let (_, texts, rules) = &d.entities[0];
    let expected = "a uuid id PK FK NULL when disconnected varchar sans_commentaire text nom \
                    unique avec un commentaire très long qui doit passer à la ligne";
    assert_eq!(texts.join(" "), expected);
    assert_eq!(*rules, 2, "un filet par attribut");
    assert!(texts.len() > 11, "le commentaire long ne passe pas à la ligne : {texts:?}");
    assert_eq!([&d.entities[1].1, &d.entities[2].1], [&["b"], &["c"]]);
    // The whole path: the reader's `svg` draws this, not the engine's.
    assert!(super::super::svg(CASE, &light()).unwrap().contains("class=\"entity\""));
}

// C194 — the forms Mermaid accepts for a name, a type and keys.
#[test]
fn c194_the_forms_of_an_entity() {
    let source = "---\ntitle: x\n---\n%% note\nerDiagram\n direction LR\n p[\"Une personne\"] {\n  varchar(255) n UK\n  \
                  string[] PKx %% note\n Map~string, int~ m fk, uk\n }\n \"Ligne <1>\" { int a \"a & b\" }\n seule\n classDef k fill:#f00\n p:::k ||--|| seule : \"\"";
    let texts: Vec<_> = drawn(source).entities.into_iter().map(|e| e.1.join(" ")).collect();
    assert_eq!(
        texts,
        ["Une personne varchar(255) n UK string[] PKx Map~string, int~ m FK UK", "Ligne <1> int a a & b", "seule"]
    );
}

// C195 — the sign of each cardinality, at each end.
#[test]
fn c195_each_end_has_its_sign() {
    let forms = [
        ("||", "||", "One"),
        ("|o", "o|", "ZeroOrOne"),
        ("}|", "|{", "OneOrMore"),
        ("}o", "o{", "ZeroOrMore"),
        ("only one", "one", "One"),
        ("zero or one", "one or zero", "ZeroOrOne"),
        ("one or more", "many(1)", "OneOrMore"),
        ("zero or many", "0+", "ZeroOrMore"),
    ];
    for direction in ["TB", "BT", "LR", "RL"] {
        for (left, _, from) in forms {
            for (_, right, to) in forms {
                let line = if left.len() > 2 || right.len() > 2 || right == "0+" { "to" } else { "--" };
                let source = format!("erDiagram\n direction {direction}\n a {left} {line} {right} b : \"un libellé\"");
                let d = drawn(&source);
                let names: Vec<_> = d.signs.iter().map(|s| s.0.as_str()).collect();
                assert_eq!(names, [from, to], "{source}");
                for (sign, (frame, ..)) in d.signs.iter().zip(&d.entities) {
                    check_sign(sign, *frame, &source);
                    assert!(overlap(around(sign), d.labels[0]) == 0., "étiquette sur un signe : {source}");
                }
            }
        }
    }
}

/// `sign` is out of its entity `frame`, close to it, and drawn as its name says.
fn check_sign(sign: &(String, Vec<Point>, Option<Point>), frame: Rect, source: &str) {
    let r = around(sign);
    let far = [frame.0 - r.2, r.0 - frame.2, frame.1 - r.3, r.1 - frame.3].into_iter().fold(f32::MIN, f32::max);
    assert!((-0.2..8.).contains(&far), "{} à {far} de l'entité : {source}", sign.0);
    let from =
        |p: Point| [frame.0 - p.0, p.0 - frame.2, frame.1 - p.1, p.1 - frame.3].into_iter().fold(f32::MIN, f32::max);
    // The toes: two points against the entity, further apart than anything else is close.
    let toes = sign.1.iter().filter(|p| from(**p).abs() < 0.2).count();
    let (many, zero) = (sign.0.ends_with("OrMore"), sign.0.starts_with("Zero"));
    assert_eq!(toes, if many { 2 } else { 0 }, "{} : patte d'oie : {source}", sign.0);
    assert_eq!(sign.2.is_some(), zero, "{} : cercle", sign.0);
    let bars = sign.1.len() / 2 - usize::from(many);
    let expected = match sign.0.as_str() {
        "One" => 2,
        "ZeroOrMore" => 0,
        _ => 1,
    };
    // The foot is three points: with a bar, five points.
    assert_eq!(bars, expected, "{} : barres", sign.0);
}

// C195 — a dotted relation is dotted.
#[test]
fn c195_a_dotted_relation_is_dotted() {
    let dashes = |line: &str| {
        svg(&format!("erDiagram\n a ||{line}|| b : x"), &light()).unwrap().matches("stroke-dasharray").count()
    };
    assert_eq!(["--", "..", ".-", "-."].map(dashes), [0, 1, 1, 1]);
}

// C196 — an entity is as high as its rows, and its text fits in it.
#[test]
fn c196_an_entity_fits_its_text() {
    let source = format!("{CASE}\n \"Un titre bien plus long que ses attributs\" {{ int i }}");
    let svg = svg(&source, &light()).unwrap();
    let doc = Document::parse(&svg).unwrap();
    let entities: Vec<_> = doc.descendants().filter(|n| n.attribute("class") == Some("entity")).collect();
    assert_eq!(entities.len(), 4);
    for n in entities {
        let frame = rect(n.first_child().unwrap());
        let texts: Vec<Node> = n.children().filter(|c| c.has_tag_name("text")).collect();
        let columns = n.children().filter(|c| c.attribute("class") == Some("column")).map(|c| points(c)[0].0);
        let edges: Vec<f32> = columns.chain([frame.2]).collect();
        let text = Text { size: 14., line: 20., family: escape(texts[0].attribute("font-family").unwrap()) };
        for t in &texts {
            let (x, words) = (number(*t, "x"), t.text().unwrap());
            let width = text.widths(&[words])[0];
            assert!(width > 0., "largeur non mesurée");
            let right = if t.attribute("text-anchor") == Some("middle") { x + width / 2. } else { x + width };
            let title = t == &texts[0];
            let edge = edges.iter().copied().find(|e| !title && *e > x).unwrap_or(frame.2);
            assert!(right <= edge, "« {words} » dépasse : {right} pour {edge}");
        }
        let last = texts.iter().map(|t| number(*t, "y")).fold(0., f32::max);
        let below = frame.3 - last;
        assert!((4. ..20.).contains(&below), "{below} px sous le dernier texte");
    }
}

// C197 — what is not read whole goes to the engine.
#[test]
fn c197_an_unknown_form_goes_to_the_engine() {
    let bad = [
        "a ||--o{ b : x\n inconnu ici",
        "a { int }",
        "a { int i \"sans fin }",
        "a { int i",
        "a ||--o{ b x",
        "a ||==o{ b",
        "a[b",
        "direction XX",
        "",
        "class ||==o{ b",
        "classDef x fill:#f00; a ||--o{ b : x\n c",
        "a { int id pk int b }\n b { pk int }",
    ];
    for body in bad {
        assert!(parse(&format!("erDiagram\n {body}")).is_none(), "{body}");
    }
    assert!(parse("flowchart LR\n a").is_none());
    assert!(parse("erDiagramme\n a").is_none());
    assert!(parse("erDiagram\n a ||--o{ b : x").is_some(), "témoin");
    // The whole path: the engine still answers.
    let through = super::super::svg("erDiagram\n a ||--o{ b : x\n inconnu ici", &light()).unwrap();
    assert!(!through.contains("class=\"entity\"") && through.contains("inconnu"), "{through}");
}

// C197 — an entity named like a directive is one.
#[test]
fn c197_an_entity_named_like_a_directive() {
    let source = "erDiagram\n class ||--o{ style : x\n title ||--|| class : y\n style ||--|| title : z\n class { int id }\n class class rouge\n style class fill:#f00";
    let d = drawn(source);
    let texts: Vec<_> = d.entities.iter().map(|e| e.1.join(" ")).collect();
    assert_eq!((texts, d.routes.len()), (["class int id", "style", "title"].map(String::from).to_vec(), 3));
}

// C199 — the title is shown; what is for screen readers is not, nor makes the engine draw.
#[test]
fn c199_the_title_is_shown() {
    let body = "a ||--o{ b : x\n accTitle: Schéma\n accDescr: Une phrase\n accDescr {\n deux\n lignes }";
    for source in [
        format!("---\ntitle: Les commandes\n---\nerDiagram\n {body}"),
        format!("erDiagram\n title Les commandes\n {body}"),
    ] {
        let svg = svg(&source, &light()).expect("diagramme non lu");
        let doc = Document::parse(&svg).unwrap();
        let title = doc.descendants().find(|n| n.text() == Some("Les commandes")).expect("titre absent");
        let top = doc.descendants().filter(|n| n.attribute("class") == Some("entity"));
        let top = top.map(|n| rect(n.first_child().unwrap()).1).fold(f32::MAX, f32::min);
        assert!(number(title, "y") < top, "titre sur une entité");
        assert!(!svg.contains("Schéma") && !svg.contains("Une phrase") && !svg.contains("deux"));
    }
}

// C200 — `<br/>` ends a line; a long label takes several.
#[test]
fn c200_a_break_ends_a_line() {
    let long = "un libellé qui n'en finit pas de dire ce que la relation veut dire";
    let source = format!(
        "erDiagram\n a ||--o{{ b : \"passe<br/>commande\"\n b ||--|| c : \"{long}\"\n a[\"Un<br>nom\"] {{ int i \"dit<br />ceci\" }}"
    );
    let svg = svg(&source, &light()).unwrap();
    let doc = Document::parse(&svg).unwrap();
    let texts: Vec<&str> = doc.descendants().filter(|n| n.has_tag_name("text")).filter_map(|n| n.text()).collect();
    for expected in ["passe", "commande", "Un nom", "dit", "ceci"] {
        assert!(texts.contains(&expected), "« {expected} » absent de {texts:?}");
    }
    assert!(!texts.contains(&long) && texts.join(" ").contains(long), "{texts:?}");
}

// C198 — two relations around the same entity do not run over each other.
#[test]
fn c198_detours_are_apart() {
    let obstacle = (0., 100., 200., 300.);
    let clear = |way: &[Point]| !way.windows(2).any(|w| crosses(w[0], w[1], obstacle));
    let mut channels = Vec::new();
    let mut sides = Vec::new();
    for _ in 0..4 {
        let way = detour(&[obstacle], (90., 50.), (90., 350.), &mut channels, clear).expect("aucun détour");
        assert!(clear(&way), "{way:?}");
        sides.push(way[1].0);
    }
    for (i, a) in sides.iter().enumerate() {
        assert!(sides[..i].iter().all(|b| (a - b).abs() > 9.), "détours superposés : {sides:?}");
    }
}

// C201 — a label covers no entity, no sign and no other label.
#[test]
fn c201_labels_cover_nothing() {
    let tall: String = (0..20).map(|i| format!("  int c{i}\n")).collect();
    let behind =
        format!("erDiagram\n A ||--|| B : x\n B ||--|| C : y\n A ||--o{{ C : \"est rattaché à\"\n B {{\n{tall} }}");
    let fan = "erDiagram\n A ||--o{ B : \"un long libellé un\"\n A ||--o{ C : \"un long libellé deux\"\n A ||--o{ D : \"un long libellé trois\"\n \
               A ||--o{ E : \"un long libellé quatre\"\n A ||--o{ F : \"un long libellé cinq\"";
    for (name, source) in [("serré", CROWD), ("haut", &behind), ("éventail", fan)] {
        for direction in ["TB", "BT", "LR", "RL"] {
            let d = drawn(&source.replacen("erDiagram", &format!("erDiagram\n direction {direction}"), 1));
            for (i, label) in d.labels.iter().enumerate() {
                let entities = d.entities.iter().map(|e| e.0);
                let others = entities.chain(d.signs.iter().map(around)).chain(d.labels[..i].iter().copied());
                let covered = others.map(|o| overlap(*label, o)).fold(0., f32::max);
                // Lengths are written to a tenth of a pixel.
                assert!(covered < 20., "{name} {direction} : étiquette {i} recouvre {covered} px²");
            }
        }
    }
}

// C196 — the engine keeps the room asked for around each entity.
#[test]
fn c196_entities_are_apart() {
    for direction in ["TB", "BT", "LR", "RL"] {
        let d = drawn(&CROWD.replacen("erDiagram", &format!("erDiagram\n direction {direction}"), 1));
        for (i, (a, ..)) in d.entities.iter().enumerate() {
            for (b, ..) in &d.entities[..i] {
                let apart = [a.0 - b.2, b.0 - a.2, a.1 - b.3, b.1 - a.3].into_iter().fold(f32::MIN, f32::max);
                assert!(apart >= 2. * STUB - 1., "{direction} : {apart} px");
            }
        }
    }
}

// C198 — a relation goes over no entity, and the signs of a side are apart.
#[test]
fn c198_relations_go_around_the_entities() {
    for direction in ["TB", "BT", "LR", "RL"] {
        let d = drawn(&CROWD.replacen("erDiagram", &format!("erDiagram\n direction {direction}"), 1));
        assert_eq!((d.entities.len(), d.routes.len(), d.signs.len()), (7, 11, 22));
        for (i, route) in d.routes.iter().enumerate() {
            for w in route.windows(2) {
                for part in 0..=100 {
                    let t = part as f32 / 100.;
                    let p = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
                    let over = d.entities.iter().find(|e| inside(p, e.0));
                    assert!(over.is_none(), "{direction} : relation {i} sur {:?}", over.unwrap().1);
                }
            }
        }
        for (i, a) in d.signs.iter().enumerate() {
            for b in &d.signs[..i] {
                assert!(overlap(around(a), around(b)) == 0., "{direction} : {a:?} touche {b:?}");
            }
        }
    }
}
