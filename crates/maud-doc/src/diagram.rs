//! Les diagrammes Mermaid : source → SVG aux couleurs du lecteur → image.
//!
//! Le moteur est `mermaid-rs-renderer` (Rust pur) ; la
//! rastérisation est celle de [`crate::raster`]. Rien ici ne
//! dépend d'une fenêtre : la vue appelle [`render`] hors du fil de
//! l'interface et met le résultat en cache.

use mermaid_rs_renderer::{LayoutConfig, RenderOptions, Theme};

#[cfg(test)]
use crate::raster::fit;
use crate::raster::guarded;
pub use crate::raster::{MAX_SIDE, Raster, rasterize};

/// Les couleurs du lecteur, en `0xRRGGBB`, et la police du texte (C18).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Look {
    pub font: String,
    pub background: u32,
    pub ink: u32,
    pub muted: u32,
    /// Le fond des nœuds.
    pub node: u32,
    /// Le fond des groupes, des notes, des en-têtes.
    pub panel: u32,
    pub rule: u32,
    /// Les couleurs des séries (camemberts, branches git).
    pub series: [u32; 8],
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

/// Le thème du moteur, aux couleurs de `look`.
fn theme(look: &Look) -> Theme {
    let (bg, ink, muted, node, panel, rule) =
        (hex(look.background), hex(look.ink), hex(look.muted), hex(look.node), hex(look.panel), hex(look.rule));
    let series = look.series.map(hex);
    let mut t = Theme::modern();
    // Inséré tel quel dans un attribut du SVG : rien qui le ferme ou l'échappe.
    let font: String = look.font.chars().filter(|c| !matches!(c, '"' | '\'' | '&' | '<' | '>')).collect();
    t.font_family = format!("\"{font}\", sans-serif");
    t.primary_color = node.clone();
    t.primary_text_color = ink.clone();
    t.primary_border_color = muted.clone();
    t.line_color = muted.clone();
    t.secondary_color = panel.clone();
    t.tertiary_color = bg.clone();
    t.edge_label_background = bg.clone();
    t.cluster_background = panel.clone();
    t.cluster_border = rule.clone();
    t.background = bg.clone();
    t.sequence_actor_fill = node.clone();
    t.sequence_actor_border = muted.clone();
    t.sequence_actor_line = muted.clone();
    t.sequence_note_fill = panel.clone();
    t.sequence_note_border = rule.clone();
    t.sequence_activation_fill = panel.clone();
    t.sequence_activation_border = muted.clone();
    t.text_color = ink.clone();
    t.git_colors = series.clone();
    t.git_inv_colors = series.clone();
    t.git_branch_label_colors = std::array::from_fn(|_| bg.clone());
    t.git_commit_label_color = ink.clone();
    t.git_commit_label_background = panel.clone();
    t.git_tag_label_color = ink.clone();
    t.git_tag_label_background = panel.clone();
    t.git_tag_label_border = rule.clone();
    t.pie_colors = std::array::from_fn(|i| series[i % series.len()].clone());
    t.pie_title_text_color = ink.clone();
    t.pie_section_text_color = ink.clone();
    t.pie_legend_text_color = ink.clone();
    t.pie_stroke_color = bg.clone();
    t.pie_outer_stroke_color = rule;
    t
}

/// La mise en page du moteur ; la carte mentale y porte ses couleurs, que le
/// thème ne règle pas : les séries de la palette, étiquettes sur le fond.
fn layout(look: &Look) -> LayoutConfig {
    let mut l = LayoutConfig::default();
    let series: Vec<String> = look.series.iter().map(|&c| hex(c)).collect();
    l.mindmap.section_colors = series.clone();
    l.mindmap.section_line_colors = series;
    l.mindmap.section_label_colors = vec![hex(look.background); look.series.len()];
    l.mindmap.root_fill = Some(hex(look.series[0]));
    l.mindmap.root_text = Some(hex(look.background));
    l
}

/// `source` complété là où le moteur manque (Q2) : mermaid-rs-renderer 0.3.1
/// refuse toute annotation de classe (`<<interface>>`, `<<enumeration>>`),
/// même l'exemple de la documentation de Mermaid. Ses lignes sont retirées :
/// le diagramme s'affiche, sans la mention.
fn adapt(source: &str) -> std::borrow::Cow<'_, str> {
    let header = header(source);
    let annotation = |l: &str| {
        let l = l.trim();
        l.starts_with("<<") && l.contains(">>")
    };
    if header.is_some_and(|h| h.starts_with("classDiagram")) && source.lines().any(annotation) {
        source.lines().filter(|l| !annotation(l)).collect::<Vec<_>>().join("\n").into()
    } else {
        source.into()
    }
}

/// La ligne qui nomme le type du diagramme : la première qui n'est ni vide, ni
/// un commentaire `%%`, ni dans le front-matter `---` de tête.
fn header(source: &str) -> Option<&str> {
    let mut lines = source.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("%%")).peekable();
    if lines.peek() == Some(&"---") {
        lines.next();
        lines.by_ref().find(|l| *l == "---");
    }
    lines.next()
}

/// Le SVG du diagramme `source`, aux couleurs de `look` ; l'erreur du moteur sinon.
pub fn svg(source: &str, look: &Look) -> Result<String, String> {
    svg_with(source, look, |s, o| mermaid_rs_renderer::render_with_options(s, o).map_err(|e| e.to_string()))
}

/// [`svg`], avec le moteur en paramètre : un test y fait paniquer le sien (C17).
fn svg_with(
    source: &str,
    look: &Look,
    engine: impl FnOnce(&str, RenderOptions) -> Result<String, String>,
) -> Result<String, String> {
    let options = RenderOptions { theme: theme(look), layout: layout(look) };
    let source = adapt(source);
    guarded(crate::lang::tr("le moteur Mermaid", "the Mermaid engine"), || engine(&source, options))
}

/// Le diagramme `source`, prêt à afficher : SVG puis image.
pub fn render(source: &str, look: &Look, scale: f32) -> Result<Raster, String> {
    let svg = svg(source, look)?;
    guarded(crate::lang::tr("le moteur Mermaid", "the Mermaid engine"), || rasterize(&svg, scale))
}

#[cfg(test)]
mod tests;
