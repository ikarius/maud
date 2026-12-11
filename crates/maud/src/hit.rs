//! Rattacher un point de la fenêtre au texte le plus proche (C32, C37).

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// Au-dessus de tout texte : le début du document.
    Start,
    /// Sur la bande verticale d'une feuille : à elle de dire quel octet.
    Inside(usize),
    /// Sous une feuille, avant la suivante (ou après la dernière) : sa fin.
    EndOf(usize),
}

/// Le rectangle d'une feuille dans la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// `leaves` : le rectangle de chaque feuille, dans l'ordre de lecture, `None`
/// pour une feuille non dessinée (ignorée). Parmi les feuilles dont la bande
/// verticale contient `y`, la plus proche en x. Les cellules d'une même ligne
/// partagent une bande : celle de la plus haute (C37).
pub fn locate(leaves: &[Option<Rect>], x: f32, y: f32) -> Hit {
    let bands = row_bands(leaves);
    let drawn = || bands.iter().enumerate().filter_map(|(i, r)| r.map(|r| (i, r)));
    let on_band = drawn().filter(|(_, r)| r.top <= y && y <= r.bottom);
    if let Some((i, _)) = on_band.min_by(|(_, a), (_, b)| gap(a, x).total_cmp(&gap(b, x))) {
        return Hit::Inside(i);
    }
    match drawn().filter(|(_, r)| r.bottom < y).last() {
        Some((i, _)) => Hit::EndOf(i),
        None => Hit::Start,
    }
}

/// Des feuilles consécutives au même haut forment une ligne (les cellules d'une
/// ligne de tableau) : chacune prend le bas de la plus haute.
fn row_bands(leaves: &[Option<Rect>]) -> Vec<Option<Rect>> {
    let mut out = leaves.to_vec();
    let mut start = 0;
    while start < out.len() {
        let Some(first) = out[start] else {
            start += 1;
            continue;
        };
        let same_row = |r: &Option<Rect>| r.is_some_and(|r| (r.top - first.top).abs() < 0.5);
        let end = start + out[start..].iter().take_while(|r| same_row(r)).count();
        let bottom = out[start..end].iter().flatten().map(|r| r.bottom).fold(f32::MIN, f32::max);
        for r in out[start..end].iter_mut().flatten() {
            r.bottom = bottom;
        }
        start = end;
    }
    out
}

/// La distance horizontale de `x` au rectangle, nulle dedans.
fn gap(r: &Rect, x: f32) -> f32 {
    (r.left - x).max(x - r.right).max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(top: f32, bottom: f32) -> Option<Rect> {
        Some(Rect { top, bottom, left: 0., right: 100. })
    }

    fn cell(top: f32, bottom: f32, left: f32, right: f32) -> Option<Rect> {
        Some(Rect { top, bottom, left, right })
    }

    // C32 — hors du texte, le texte le plus proche.
    #[test]
    fn c32_points_outside_text_snap_to_nearest_text() {
        let blocks = [band(10., 30.), band(50., 70.)];
        assert_eq!(locate(&blocks, 5., 0.), Hit::Start);
        assert_eq!(locate(&blocks, 5., 20.), Hit::Inside(0));
        assert_eq!(locate(&blocks, 5., 40.), Hit::EndOf(0));
        assert_eq!(locate(&blocks, 5., 60.), Hit::Inside(1));
        assert_eq!(locate(&blocks, 5., 99.), Hit::EndOf(1));
        assert_eq!(locate(&[], 5., 5.), Hit::Start);
        // Bords exacts.
        assert_eq!(locate(&blocks, 5., 9.9), Hit::Start);
        assert_eq!(locate(&blocks, 5., 10.), Hit::Inside(0));
        assert_eq!(locate(&blocks, 5., 30.), Hit::Inside(0));
        assert_eq!(locate(&blocks, 5., 30.1), Hit::EndOf(0));
    }

    // C37 — des cellules sur la même bande : la plus proche en x.
    #[test]
    fn c37_cells_sharing_a_band_are_chosen_by_x() {
        let row = [cell(0., 20., 0., 100.), cell(0., 20., 100., 200.), cell(30., 50., 0., 100.)];
        assert_eq!(locate(&row, 150., 10.), Hit::Inside(1));
        assert_eq!(locate(&row, 50., 10.), Hit::Inside(0));
        assert_eq!(locate(&row, 900., 10.), Hit::Inside(1));
        assert_eq!(locate(&row, -5., 10.), Hit::Inside(0));
        // Sous la ligne : la fin de sa dernière cellule.
        assert_eq!(locate(&row, 150., 25.), Hit::EndOf(1));
    }

    // C37 — sous le texte d'une cellule courte, à côté d'une cellule haute.
    #[test]
    fn c37_short_cell_owns_its_whole_row_band() {
        // Des hauts à une fraction de pixel près : la même ligne.
        let row = [cell(0., 20., 0., 100.), cell(0.3, 60., 100., 200.), cell(70., 90., 0., 100.)];
        assert_eq!(locate(&row, 50., 40.), Hit::Inside(0));
        assert_eq!(locate(&row, 150., 40.), Hit::Inside(1));
        assert_eq!(locate(&row, 50., 65.), Hit::EndOf(1));
    }

    // C41 — une feuille non dessinée est ignorée.
    #[test]
    fn c41_undrawn_leaf_is_skipped() {
        let leaves = [band(10., 30.), None, band(50., 70.)];
        assert_eq!(locate(&leaves, 5., 60.), Hit::Inside(2));
        assert_eq!(locate(&leaves, 5., 40.), Hit::EndOf(0));
        assert_eq!(locate(&leaves, 5., 99.), Hit::EndOf(2));
    }
}
