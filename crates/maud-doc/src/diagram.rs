//! Mermaid diagrams: source → SVG in the reader's colors → image.
//!
//! The engine is `mermaid-rs-renderer` (pure Rust), except for the drawing of
//! entity-relationship diagrams ([`er`]); the
//! rasterization is that of [`crate::raster`]. Nothing here
//! depends on a window: the view calls [`render`] off the
//! interface thread and caches the result.

mod er;

use mermaid_rs_renderer::{LayoutConfig, RenderOptions, Theme};

#[cfg(test)]
use crate::raster::fit;
use crate::raster::guarded;

pub use crate::raster::{MAX_SIDE, Raster, rasterize};

/// The reader's colors, as `0xRRGGBB`, and the text font (C18).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Look {
    pub font: String,
    pub background: u32,
    pub ink: u32,
    pub muted: u32,
    /// The background of nodes.
    pub node: u32,
    /// The background of groups, notes, headers.
    pub panel: u32,
    pub rule: u32,
    /// The series colors (pie charts, git branches).
    pub series: [u32; 8],
    /// The slices of a pie chart, under the ink of their percentages (C170).
    pub slices: [u32; 8],
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

/// The engine's theme, in the colors of `look`.
fn theme(look: &Look) -> Theme {
    let (bg, ink, muted, node, panel, rule) =
        (hex(look.background), hex(look.ink), hex(look.muted), hex(look.node), hex(look.panel), hex(look.rule));
    let (series, slices) = (look.series.map(hex), look.slices.map(hex));
    let mut t = Theme::modern();
    // Inserted as is into an SVG attribute: nothing that closes or escapes it.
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
    t.pie_colors = std::array::from_fn(|i| slices[i % slices.len()].clone());
    t.pie_title_text_color = ink.clone();
    t.pie_section_text_color = ink.clone();
    t.pie_legend_text_color = ink.clone();
    t.pie_stroke_color = bg.clone();
    t.pie_outer_stroke_color = rule;
    t
}

/// The engine's layout; the mind map carries its colors there, which the
/// theme does not set: the palette's series, labels on the background.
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

/// `source` patched where the engine falls short (Q2): mermaid-rs-renderer 0.3.1
/// rejects any class annotation (`<<interface>>`, `<<enumeration>>`),
/// even the example from Mermaid's documentation. Their lines are removed:
/// the diagram is shown, without the annotation.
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

/// The line naming the diagram type: the first one that is neither empty, nor
/// a `%%` comment, nor inside the leading `---` front-matter.
fn header(source: &str) -> Option<&str> {
    let mut lines = source.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("%%")).peekable();
    if lines.peek() == Some(&"---") {
        lines.next();
        lines.by_ref().find(|l| *l == "---");
    }
    lines.next()
}

/// The SVG of the diagram `source`, in the colors of `look`; the engine's error otherwise.
pub fn svg(source: &str, look: &Look) -> Result<String, String> {
    svg_with(source, look, |s, o| mermaid_rs_renderer::render_with_options(s, o).map_err(|e| e.to_string()))
}

/// [`svg`], with the engine as a parameter: a test makes its own panic there (C17).
fn svg_with(
    source: &str,
    look: &Look,
    engine: impl FnOnce(&str, RenderOptions) -> Result<String, String>,
) -> Result<String, String> {
    let options = RenderOptions { theme: theme(look), layout: layout(look) };
    let source = adapt(source);
    guarded(crate::lang::tr("le moteur Mermaid", "the Mermaid engine"), || match er::svg(&source, look) {
        Some(svg) => Ok(svg),
        None => engine(&source, options),
    })
}

/// The diagram `source`, ready to display: SVG then image.
pub fn render(source: &str, look: &Look, scale: f32) -> Result<Raster, String> {
    let svg = svg(source, look)?;
    guarded(crate::lang::tr("le moteur Mermaid", "the Mermaid engine"), || rasterize(&svg, scale))
}

#[cfg(test)]
mod tests;
