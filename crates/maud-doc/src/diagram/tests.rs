use super::*;

pub(super) fn light() -> Look {
    Look {
        font: "Noto Sans".into(),
        background: 0xffffff,
        ink: 0x1f2328,
        muted: 0x59636e,
        node: 0xf6f8fa,
        panel: 0xeef1f4,
        rule: 0xd1d9e0,
        series: [0x0969da, 0x1a7f37, 0x8250df, 0x9a6700, 0xcf222e, 0x116329, 0x953800, 0x6639ba],
        slices: [0x0969da, 0x1a7f37, 0x8250df, 0x9a6700, 0xcf222e, 0x116329, 0x953800, 0x6639ba],
    }
}

fn dark() -> Look {
    Look {
        font: "Noto Sans".into(),
        background: 0x0d1117,
        ink: 0xf0f6fc,
        muted: 0x9198a1,
        node: 0x151b23,
        panel: 0x212830,
        rule: 0x3d444d,
        series: [0x4493f8, 0x3fb950, 0xab7df8, 0xd29922, 0xf85149, 0x56d364, 0xdb6d28, 0xbe8fff],
        slices: [0x4493f8, 0x3fb950, 0xab7df8, 0xd29922, 0xf85149, 0x56d364, 0xdb6d28, 0xbe8fff],
    }
}

/// The pixels that are neither transparent nor the background color.
fn drawn_pixels(r: &Raster, background: u32) -> usize {
    let bg = [(background >> 16) as u8, (background >> 8) as u8, background as u8];
    r.rgba.chunks_exact(4).filter(|p| p[3] > 0 && p[..3] != bg).count()
}

fn corpus() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/mermaid");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    files
        .into_iter()
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap()))
        .collect()
}

// C16 — each diagram type in the corpus gives a drawn image.
#[test]
fn c16_each_corpus_diagram_renders_a_drawn_image() {
    let kinds: Vec<_> = corpus().into_iter().map(|(k, _)| k).collect();
    assert_eq!(kinds, ["class", "er", "flowchart", "gantt", "mindmap", "pie", "sequence", "state"]);
    for (kind, source) in corpus() {
        let raster = render(&source, &light(), 1.).unwrap_or_else(|e| panic!("{kind} : {e}"));
        assert!(raster.width > 50 && raster.height > 20, "{kind} : {}×{}", raster.width, raster.height);
        let drawn = drawn_pixels(&raster, light().background);
        assert!(drawn > 200, "{kind} : {drawn} pixels dessinés");
    }
}

// C17 — an invalid diagram gives the engine's error, readable.
#[test]
fn c17_invalid_diagram_gives_the_engine_message() {
    let err = svg("pas un diagramme", &light()).unwrap_err();
    assert!(err.contains("unexpected token") && err.contains("1:1"), "{err}");
    assert!(render("flowchart LR\n A -->", &light(), 1.).is_err());
}

// C17 — an engine panic becomes an error; control: a success goes through.
#[test]
fn c17_engine_panic_is_an_error() {
    let err = crate::raster::guarded::<()>("le moteur Mermaid", || panic!("graphe impossible")).unwrap_err();
    assert!(err.contains("graphe impossible"), "{err}");
    assert_eq!(crate::raster::guarded("le moteur Mermaid", || Ok(3)), Ok(3));
    // At the real call site: an engine panic inside `svg`.
    let err = svg_with("flowchart LR\n A", &light(), |_, _| panic!("moteur en panne")).unwrap_err();
    assert!(err.contains("moteur en panne"), "{err}");
}

// C18 — colors and font follow the reader's theme.
#[test]
fn c18_colors_and_font_follow_the_theme() {
    let source = "flowchart LR\n A[Un] --> B[Deux]";
    let (l, d) = (svg(source, &light()).unwrap(), svg(source, &dark()).unwrap());
    for (svg, look, other) in [(&l, light(), dark()), (&d, dark(), light())] {
        for c in [look.background, look.ink, look.node] {
            assert!(svg.contains(&hex(c)), "{} absent", hex(c));
        }
        assert!(!svg.contains(&hex(other.ink)), "encre de l'autre thème présente");
    }
    // The mind map too, which the engine's theme does not set.
    let mind = svg("mindmap\n  root((R))\n    A\n    B", &dark()).unwrap();
    assert!(mind.contains(&hex(dark().series[0])), "carte mentale hors palette");
    assert!(!mind.to_lowercase().contains("hsl("), "couleurs d'origine du moteur restées");
    let mut serif = light();
    serif.font = "Noto Serif".into();
    assert!(svg(source, &serif).unwrap().contains("Noto Serif"));
    // A quote mark in the name does not break the SVG.
    serif.font = "Noto\" Serif & co".into();
    assert!(render(source, &serif, 1.).is_ok(), "nom de police non échappé");
    // In dark mode, the image is dark: the painted background is the palette's.
    let r = render(source, &dark(), 1.).unwrap();
    let corner = &r.rgba[..4];
    assert_eq!(corner, [0x0d, 0x11, 0x17, 0xff]);
}

// C52 — the screen scale doubles the pixels.
#[test]
fn c52_scale_multiplies_pixels() {
    let s = svg("flowchart LR\n A --> B", &light()).unwrap();
    let (one, two) = (rasterize(&s, 1.).unwrap(), rasterize(&s, 2.).unwrap());
    assert!(two.width.abs_diff(2 * one.width) <= 1, "{} contre {}", two.width, one.width);
    assert!(two.height.abs_diff(2 * one.height) <= 1);
    assert_eq!(two.scale, 2.);
}

// C52 — beyond 8192 px per side, the image is scaled down, not refused.
#[test]
fn c52_huge_image_is_scaled_down() {
    let s = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="100"><rect width="20000" height="100" fill="red"/></svg>"#;
    let r = rasterize(s, 2.).unwrap();
    assert_eq!(r.width, MAX_SIDE);
    assert!(r.height <= 42, "{}", r.height);
    assert!((r.scale - MAX_SIDE as f32 / 20000.).abs() < 1e-4);
    assert_eq!(fit(100., 50., 2.), 2., "témoin : petite image à l'échelle demandée");
}

// C16 — a class annotation, which the engine rejects, does not make the diagram
// fail; anywhere other than in a classDiagram, nothing is removed.
#[test]
fn c16_class_annotations_are_dropped() {
    let src = "classDiagram\n class Shape{\n <<interface>>\n draw()\n }\n <<abstract>> Shape";
    assert!(svg(src, &light()).is_ok());
    assert_eq!(adapt(src), "classDiagram\n class Shape{\n draw()\n }");
    let seq = "sequenceDiagram\n A->>B: <<salut>>";
    assert_eq!(adapt(seq), seq);
    // A line starting with `<<` outside a classDiagram stays.
    let flow = "flowchart LR\n<<A>> --> B";
    assert_eq!(adapt(flow), flow);
    // Behind a front matter or a comment, the header is still found.
    let fm = "---\ntitle: Formes\n---\nclassDiagram\n class Shape{\n <<interface>>\n draw()\n }";
    assert!(svg(fm, &light()).is_ok(), "{:?}", svg(fm, &light()));
    assert!(!adapt(fm).contains("<<interface>>"));
    assert!(!adapt("%% titre\nclassDiagram\n<<interface>> A\nclass A").contains("<<"));
}

// C170 — a pie chart takes its slices' colours, not the series'.
#[test]
fn c170_pie_takes_the_slices() {
    let look =
        Look { slices: [0x9cc4f0, 0x9ed3a8, 0xcdb0ec, 0xf0c878, 0xf2a9a4, 0xd9b08c, 0x8fd0d0, 0xc8c8c8], ..light() };
    let svg = svg("pie\n  \"A\" : 60\n  \"B\" : 40", &look).unwrap().to_lowercase();
    assert!(svg.contains("#9cc4f0") && svg.contains("#9ed3a8"), "parts d'une autre couleur");
    assert!(!svg.contains("#0969da"), "couleur de série sur une part");
}
