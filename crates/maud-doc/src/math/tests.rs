use super::*;

fn look() -> Look {
    Look { ink: 0x1f2328, size: 16. }
}

/// La dernière rangée qui porte un pixel dessiné, en pixels logiques.
fn ink_bottom(r: &Raster) -> f32 {
    let w = r.width as usize;
    let rows = r.rgba.chunks_exact(4 * w).enumerate().filter(|(_, row)| row.chunks_exact(4).any(|p| p[3] > 64));
    (rows.last().unwrap().0 + 1) as f32 / r.scale
}

/// Le nombre de pixels dessinés (alpha non nul) : le fond est transparent.
fn drawn(r: &Raster) -> usize {
    r.rgba.chunks_exact(4).filter(|p| p[3] > 0).count()
}

// C19 — inline et bloc donnent une image dessinée ; l'inline sa ligne de base.
#[test]
fn c19_inline_and_block_are_drawn_with_a_baseline() {
    let x = render("x", false, &look(), 1.).unwrap();
    let frac = render(r"\frac{a}{b}", false, &look(), 1.).unwrap();
    for f in [&x, &frac] {
        assert!(drawn(&f.raster) > 20, "formule non dessinée");
        assert!(
            f.baseline > 0. && f.baseline <= f.raster.height as f32,
            "ligne de base hors de l'image : {}",
            f.baseline
        );
    }
    // `x` n'a pas de jambage : son encre s'arrête sur la ligne de base.
    assert!(
        (ink_bottom(&x.raster) - x.baseline).abs() < 1.5,
        "x : encre jusqu'à {}, base à {}",
        ink_bottom(&x.raster),
        x.baseline
    );
    // Le dénominateur descend nettement sous la ligne.
    assert!(
        ink_bottom(&frac.raster) - frac.baseline > 4.,
        "fraction : encre jusqu'à {}, base à {}",
        ink_bottom(&frac.raster),
        frac.baseline
    );
    // Un bloc est en style display : la même fraction, plus haute.
    let block = render(r"\frac{a}{b}", true, &look(), 1.).unwrap();
    assert!(block.raster.height > frac.raster.height, "bloc composé comme l'inline");
}

// C19 — l'encre est celle demandée.
#[test]
fn c19_ink_is_the_reader_ink() {
    let f = render("x", false, &Look { ink: 0xff0000, size: 16. }, 1.).unwrap();
    let solid = f.raster.rgba.chunks_exact(4).find(|p| p[3] == 255).expect("un pixel plein");
    assert_eq!(&solid[..3], [0xff, 0, 0]);
}

// C20 — une formule invalide est une erreur, pas une panique ni une image vide.
#[test]
fn c20_invalid_formula_is_an_error() {
    // (Un environnement non fermé passe : mitex le referme.)
    for bad in [r"\frac{a}", r"\nimporte{x}"] {
        assert!(render(bad, false, &look(), 1.).is_err(), "{bad} accepté");
    }
    assert!(render("", false, &look(), 1.).is_err(), "formule vide acceptée");
    // Une formule qui ne dessine rien (une espace) n'est pas une image.
    assert!(render(r"\,", false, &look(), 1.).is_err(), "image vide acceptée");
}

// C59 — les commandes courantes se composent.
#[test]
fn c59_common_latex_compiles() {
    let corpus = [
        r"\frac{a+b}{c}",
        r"\sqrt{x^2 + y^2}",
        r"\sqrt[3]{x}",
        r"x_i^2",
        r"\alpha + \beta = \Gamma",
        r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}",
        r"\int_0^\infty e^{-x}\,dx",
        r"\text{si } x > 0",
        r"\mathbf{v} \cdot \mathbb{R}",
        r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
        r"f(x) = \begin{cases} 1 & x > 0 \\ 0 & \text{sinon} \end{cases}",
        r"\begin{aligned} a &= b \\ c &= d \end{aligned}",
        r"A \xrightarrow{f} B",
        r"\left( \frac{1}{2} \right)",
        r"E = mc^2",
    ];
    for tex in corpus {
        let f = render(tex, true, &look(), 1.).unwrap_or_else(|e| panic!("{tex} : {e}"));
        assert!(drawn(&f.raster) > 20, "{tex} non dessinée");
    }
    // Dans `cases`, un cadratin sépare la valeur de sa condition, comme en LaTeX.
    let apart = render(r"\begin{cases} 1 & x \end{cases}", true, &look(), 1.).unwrap();
    let close = render(r"\begin{cases} 1 x \end{cases}", true, &look(), 1.).unwrap();
    assert!(
        apart.raster.width as f32 >= close.raster.width as f32 + 0.8 * look().size,
        "cases sans écart : {} contre {}",
        apart.raster.width,
        close.raster.width
    );
    // La flèche s'étire sous son étiquette.
    let short = render(r"A \xrightarrow{f} B", true, &look(), 1.).unwrap();
    let long = render(r"A \xrightarrow{une longue étiquette} B", true, &look(), 1.).unwrap();
    assert!(long.raster.width > short.raster.width + 40, "flèche non étirée");
}
