//! Coloration du code par grammaire tree-sitter (C8, C9).
//!
//! Une langue reconnue rend des plages typées par [`Token`] qui couvrent toute
//! la source ; une langue inconnue, ou une analyse qui échoue, rend la source
//! en une plage neutre. Le texte n'est jamais modifié : seules les plages
//! changent.
//!
//! Le document est une entrée non fiable : la coloration a un budget de temps
//! et un plafond de taille, au-delà desquels le code reste neutre (C44).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tree_sitter::Language;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

use crate::{Style, Text, literal};

/// La catégorie d'un jeton coloré ; la vue lui donne sa couleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Keyword,
    String,
    Comment,
    Function,
    Type,
    Constant,
    Property,
    Tag,
    Heading,
    Link,
    Added,
    Removed,
}

/// Les noms de captures reconnus, et leur catégorie. tree-sitter-highlight
/// rattache chaque capture au plus long préfixe présent ici (`function.method`
/// → `function`) ; une capture absente reste neutre.
const CAPTURES: &[(&str, Token)] = &[
    ("keyword", Token::Keyword),
    ("conditional", Token::Keyword),
    ("storageclass", Token::Keyword),
    ("import", Token::Keyword),
    ("media", Token::Keyword),
    ("keyframes", Token::Keyword),
    ("supports", Token::Keyword),
    ("charset", Token::Keyword),
    ("namespace", Token::Keyword),
    ("string", Token::String),
    ("string.special.key", Token::Property),
    ("text.literal", Token::String),
    ("escape", Token::Constant),
    ("string.escape", Token::Constant),
    ("comment", Token::Comment),
    ("function", Token::Function),
    ("constructor", Token::Type),
    ("type", Token::Type),
    ("tag", Token::Tag),
    ("attribute", Token::Property),
    ("property", Token::Property),
    ("field", Token::Property),
    ("label", Token::Property),
    ("constant", Token::Constant),
    ("number", Token::Constant),
    ("float", Token::Constant),
    ("boolean", Token::Constant),
    ("variable.builtin", Token::Constant),
    ("text.title", Token::Heading),
    ("text.uri", Token::Link),
    ("text.reference", Token::Link),
    ("diff.plus", Token::Added),
    ("diff.minus", Token::Removed),
    ("diff.meta", Token::Property),
];

/// tree-sitter-diff marque les ajouts `@string` et les retraits `@keyword` :
/// ses propres catégories, pour qu'un ajout soit vert et un retrait rouge.
const DIFF_HIGHLIGHTS: &str = "
[(addition) (new_file)] @diff.plus
[(deletion) (old_file)] @diff.minus
[(commit) (location) (command)] @diff.meta
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grammar {
    Rust,
    Python,
    Go,
    JavaScript,
    TypeScript,
    Tsx,
    Bash,
    Fish,
    Json,
    Toml,
    Yaml,
    C,
    Cpp,
    Sql,
    Html,
    Css,
    Markdown,
    MarkdownInline,
    Diff,
}

/// `Diff` est la dernière variante.
const GRAMMARS: usize = Grammar::Diff as usize + 1;

/// Le temps d'analyse que la coloration d'un document peut prendre en tout,
/// compilation des requêtes non comprise (C44).
pub const BUDGET: Duration = Duration::from_millis(250);

/// Au-delà, un bloc n'est pas coloré : son analyse et ses plages coûteraient
/// à chaque image (C44).
pub const MAX_BYTES: usize = 128 * 1024;

/// Les motifs génériques de Go et de JSON, à placer en tête : leurs requêtes
/// les écrivent après les motifs précis, pour un moteur où le premier motif
/// l'emportait.
const GO_GENERIC: &str = "(type_identifier) @type\n(field_identifier) @property\n(identifier) @variable\n";
const JSON_GENERIC: &str = "(string) @string\n";

/// `query` avec `generic` déplacé en tête. Si la requête change d'écriture,
/// elle reste telle quelle : C8 le verra.
fn generic_first(query: &str, generic: &str) -> String {
    if query.contains(generic) { format!("{generic}{}", query.replacen(generic, "", 1)) } else { query.into() }
}

/// L'injection de tree-sitter-md, avec `include-children` : sans lui, les
/// ponctuations enfants du nœud `inline` ou du contenu d'un bloc sont retirées
/// des plages injectées, et rien ne s'y colore.
const MD_INJECTIONS: &str = r#"
(fenced_code_block
  (info_string (language) @injection.language)
  (code_fence_content) @injection.content
  (#set! injection.include-children))
((html_block) @injection.content
  (#set! injection.language "html")
  (#set! injection.include-children))
(document . (section . (thematic_break) (_) @injection.content (thematic_break))
  (#set! injection.language "yaml"))
((minus_metadata) @injection.content (#set! injection.language "yaml"))
((plus_metadata) @injection.content (#set! injection.language "toml"))
((inline) @injection.content
  (#set! injection.language "markdown_inline")
  (#set! injection.include-children))
"#;

/// Le nom d'un bloc (premier mot après ```), alias compris, sans casse. Les
/// noms sont aussi ceux qu'emploient les requêtes d'injection (`javascript`
/// dans une balise `<script>`, `markdown_inline` dans le Markdown).
fn grammar(name: &str) -> Option<Grammar> {
    use Grammar::*;
    Some(match name.to_ascii_lowercase().as_str() {
        "rust" | "rs" => Rust,
        "python" | "py" | "python3" => Python,
        "go" | "golang" => Go,
        "javascript" | "js" | "jsx" | "mjs" | "cjs" | "node" => JavaScript,
        "typescript" | "ts" | "mts" | "cts" => TypeScript,
        "tsx" => Tsx,
        "bash" | "sh" | "shell" | "zsh" | "shellscript" => Bash,
        "fish" => Fish,
        "json" | "jsonc" => Json,
        "toml" => Toml,
        "yaml" | "yml" => Yaml,
        "c" | "h" => C,
        "cpp" | "c++" | "cc" | "cxx" | "hpp" => Cpp,
        "sql" => Sql,
        "html" | "htm" | "xhtml" => Html,
        "css" => Css,
        "markdown" | "md" => Markdown,
        "markdown_inline" => MarkdownInline,
        "diff" | "patch" => Diff,
        _ => return None,
    })
}

/// La configuration d'une grammaire, construite à la première demande puis
/// gardée : compiler une requête coûte, la réutiliser non.
fn config(g: Grammar) -> Option<&'static HighlightConfiguration> {
    static SLOTS: [OnceLock<Option<HighlightConfiguration>>; GRAMMARS] = [const { OnceLock::new() }; GRAMMARS];
    SLOTS[g as usize].get_or_init(|| build(g)).as_ref()
}

fn build(g: Grammar) -> Option<HighlightConfiguration> {
    use Grammar::*;
    let lang = |f: tree_sitter_language::LanguageFn| Language::new(f);
    let js = || format!("{}\n{}", tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY);
    // Une requête dérivée vient après sa base : quand deux motifs capturent le
    // même nœud, le dernier l'emporte (vérifié sur 0.27.2 : JSX placé avant
    // JavaScript perd ses balises au profit de `(identifier) @variable`).
    let (language, highlights, injections): (Language, String, &str) = match g {
        Rust => (
            lang(tree_sitter_rust::LANGUAGE),
            tree_sitter_rust::HIGHLIGHTS_QUERY.into(),
            tree_sitter_rust::INJECTIONS_QUERY,
        ),
        Python => (lang(tree_sitter_python::LANGUAGE), tree_sitter_python::HIGHLIGHTS_QUERY.into(), ""),
        Go => (lang(tree_sitter_go::LANGUAGE), generic_first(tree_sitter_go::HIGHLIGHTS_QUERY, GO_GENERIC), ""),
        JavaScript => (lang(tree_sitter_javascript::LANGUAGE), js(), tree_sitter_javascript::INJECTIONS_QUERY),
        TypeScript => (
            lang(tree_sitter_typescript::LANGUAGE_TYPESCRIPT),
            format!("{}\n{}", tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_typescript::HIGHLIGHTS_QUERY),
            "",
        ),
        Tsx => (
            lang(tree_sitter_typescript::LANGUAGE_TSX),
            format!("{}\n{}", js(), tree_sitter_typescript::HIGHLIGHTS_QUERY),
            "",
        ),
        Bash => (lang(tree_sitter_bash::LANGUAGE), tree_sitter_bash::HIGHLIGHT_QUERY.into(), ""),
        Fish => (tree_sitter_fish::language(), tree_sitter_fish::HIGHLIGHTS_QUERY.into(), ""),
        Json => (lang(tree_sitter_json::LANGUAGE), generic_first(tree_sitter_json::HIGHLIGHTS_QUERY, JSON_GENERIC), ""),
        Toml => (lang(tree_sitter_toml_ng::LANGUAGE), tree_sitter_toml_ng::HIGHLIGHTS_QUERY.into(), ""),
        Yaml => (lang(tree_sitter_yaml::LANGUAGE), tree_sitter_yaml::HIGHLIGHTS_QUERY.into(), ""),
        C => (lang(tree_sitter_c::LANGUAGE), tree_sitter_c::HIGHLIGHT_QUERY.into(), ""),
        Cpp => (
            lang(tree_sitter_cpp::LANGUAGE),
            format!("{}\n{}", tree_sitter_c::HIGHLIGHT_QUERY, tree_sitter_cpp::HIGHLIGHT_QUERY),
            "",
        ),
        Sql => (lang(tree_sitter_sequel::LANGUAGE), tree_sitter_sequel::HIGHLIGHTS_QUERY.into(), ""),
        Html => (
            lang(tree_sitter_html::LANGUAGE),
            tree_sitter_html::HIGHLIGHTS_QUERY.into(),
            tree_sitter_html::INJECTIONS_QUERY,
        ),
        Css => (lang(tree_sitter_css::LANGUAGE), tree_sitter_css::HIGHLIGHTS_QUERY.into(), ""),
        Markdown => (lang(tree_sitter_md::LANGUAGE), tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.into(), MD_INJECTIONS),
        MarkdownInline => (
            lang(tree_sitter_md::INLINE_LANGUAGE),
            tree_sitter_md::HIGHLIGHT_QUERY_INLINE.into(),
            tree_sitter_md::INJECTION_QUERY_INLINE,
        ),
        Diff => (lang(tree_sitter_diff::LANGUAGE), DIFF_HIGHLIGHTS.into(), ""),
    };
    let mut c = HighlightConfiguration::new(language, format!("{g:?}"), &highlights, injections, "").ok()?;
    let names: Vec<&str> = CAPTURES.iter().map(|(n, _)| *n).collect();
    c.configure(&names);
    Some(c)
}

/// La source d'un bloc de code, colorée si la langue est connue (C8) ; sinon,
/// ou si l'analyse échoue, une seule plage neutre (C9). Toujours en style code.
pub fn highlight(lang: &str, source: &str) -> Text {
    highlight_within(lang, source, &mut BUDGET.clone())
}

/// [`highlight`], dans le temps d'analyse qui reste au document, dont le temps
/// passé est retranché. Budget épuisé, analyse interrompue ou bloc trop gros :
/// une plage neutre (C44).
pub(crate) fn highlight_within(lang: &str, source: &str, budget: &mut Duration) -> Text {
    let cfg = (source.len() <= MAX_BYTES && !budget.is_zero()).then(|| grammar(lang).and_then(config)).flatten();
    let colored = cfg.and_then(|cfg| {
        let start = Instant::now();
        let text = within(*budget, |cancel| tokens(cfg, source, cancel));
        *budget = budget.saturating_sub(start.elapsed());
        text
    });
    colored.unwrap_or_else(|| literal(source))
}

/// Lance `work` avec un drapeau d'annulation qu'un veilleur lève une fois
/// `budget` écoulé ; tree-sitter le consulte pendant l'analyse et le parcours.
fn within<T>(budget: Duration, work: impl FnOnce(&AtomicUsize) -> T) -> T {
    let cancel = AtomicUsize::new(0);
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        let watchdog = s.spawn(|| {
            let deadline = Instant::now() + budget;
            while !done.load(Ordering::SeqCst) {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    cancel.store(1, Ordering::SeqCst);
                    return;
                }
                std::thread::park_timeout(left);
            }
        });
        let out = work(&cancel);
        done.store(true, Ordering::SeqCst);
        watchdog.thread().unpark();
        out
    })
}

fn tokens(cfg: &'static HighlightConfiguration, source: &str, cancel: &AtomicUsize) -> Option<Text> {
    let mut highlighter = Highlighter::new();
    let events = highlighter
        .highlight(cfg, source.as_bytes(), None, Some(cancel), |name| grammar(name).and_then(config))
        .ok()?;
    let mut text = Text::default();
    let mut stack: Vec<Token> = Vec::new();
    for event in events {
        match event.ok()? {
            HighlightEvent::HighlightStart(h) => stack.push(CAPTURES[h.0].1),
            HighlightEvent::HighlightEnd => {
                stack.pop();
            }
            HighlightEvent::Source { start, end } => {
                let style = Style { code: true, token: stack.last().copied(), ..Style::default() };
                text.push(source.get(start..end)?, &style);
            }
        }
    }
    // Une analyse qui ne rend pas toute la source ne s'affiche pas.
    (text.content == source).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les plages se suivent sans trou ni chevauchement, couvrent la source et
    /// sont toutes en style code.
    fn assert_covers(text: &Text, source: &str) {
        assert_eq!(text.content, source);
        let mut at = 0;
        for s in &text.spans {
            assert_eq!(s.range.start, at, "trou ou chevauchement à {at}");
            assert!(s.style.code, "plage hors style code : {:?}", s.range);
            at = s.range.end;
        }
        assert_eq!(at, source.len(), "la source n'est pas couverte jusqu'au bout");
    }

    fn colored(lang: &str, source: &str) -> Vec<(String, Token)> {
        let text = highlight(lang, source);
        assert_covers(&text, source);
        text.spans.iter().filter_map(|s| s.style.token.map(|t| (text.content[s.range.clone()].to_owned(), t))).collect()
    }

    // C8 — chaque langue de la liste colore un jeton attendu d'un extrait typique.
    #[test]
    fn c8_every_listed_language_colors_a_typical_token() {
        let cases: &[(&str, &str, &str, Token)] = &[
            ("rust", "fn main() { let x = 1; }", "fn", Token::Keyword),
            ("python", "def f():\n    return 'a'", "def", Token::Keyword),
            ("go", "package main\nfunc f() {}", "func", Token::Keyword),
            ("javascript", "const a = \"s\";", "const", Token::Keyword),
            ("jsx", "const e = <div />;", "div", Token::Tag),
            ("typescript", "let n: number = 1;", "number", Token::Type),
            ("tsx", "type P = { a: string };", "string", Token::Type),
            ("bash", "echo \"hi\" # note", "# note", Token::Comment),
            ("fish", "function f\n    echo hi\nend", "function", Token::Keyword),
            ("json", "{\"a\": 1}", "1", Token::Constant),
            ("toml", "[pkg]\nname = \"x\"", "\"x\"", Token::String),
            ("yaml", "a: true", "true", Token::Constant),
            ("c", "int main(void) { return 0; }", "return", Token::Keyword),
            ("cpp", "class A { public: int x; };", "class", Token::Keyword),
            ("sql", "SELECT a FROM t;", "SELECT", Token::Keyword),
            ("html", "<p class=\"x\">a</p>", "p", Token::Tag),
            ("css", "a { color: red; }", "color", Token::Property),
            ("markdown", "# Titre\n\ntexte", "Titre", Token::Heading),
            ("diff", "-old\n+new\n", "+new", Token::Added),
            // Fonctions, bases des requêtes composées, catégories distinctes.
            ("rust", "fn main() { let x = 1; }", "main", Token::Function),
            ("go", "func main() { foo(); fmt.Println(x) }", "foo", Token::Function),
            ("go", "func main() { foo(); fmt.Println(x) }", "Println", Token::Function),
            ("go", "func (s *S) Run() {}", "Run", Token::Function),
            ("typescript", "let n: number = 1;", "let", Token::Keyword),
            ("tsx", "const e = <div />;", "div", Token::Tag),
            ("cpp", "int f() { return 0; }", "return", Token::Keyword),
            ("diff", "@@ -1 +1 @@\n-old\n+new\n", "-old", Token::Removed),
            ("diff", "@@ -1 +1 @@\n-old\n+new\n", "@@ -1 +1 @@", Token::Property),
            ("html", "<p class=\"x\">a</p>", "class", Token::Property),
            ("json", "{\"a\": 1}", "\"a\"", Token::Property),
            ("sql", "SELECT CASE WHEN a THEN 1 END FROM t;", "CASE", Token::Keyword),
            // Markdown : code inline, lien, bloc imbriqué.
            ("markdown", "Un `code` et [lien](http://x).", "code", Token::String),
            ("markdown", "Un `code` et [lien](http://x).", "http://x", Token::Link),
            ("markdown", "```rust\n// note\nfn foo() {}\n```", "// note", Token::Comment),
            ("markdown", "```rust\n// note\nfn foo() {}\n```", "foo", Token::Function),
        ];
        let failed: Vec<String> = cases
            .iter()
            .filter_map(|(lang, source, word, token)| {
                let tokens = colored(lang, source);
                let ok = tokens.iter().any(|(w, t)| w.contains(word) && t == token);
                (!ok).then(|| format!("{lang} : « {word} » attendu en {token:?}, obtenu {tokens:?}"))
            })
            .collect();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    // C8 — les alias mènent à la même grammaire, sans casse.
    #[test]
    fn c8_aliases_reach_their_grammar() {
        for (alias, canonical) in [
            ("rs", "rust"),
            ("py", "python"),
            ("python3", "python"),
            ("golang", "go"),
            ("js", "javascript"),
            ("jsx", "javascript"),
            ("mjs", "javascript"),
            ("cjs", "javascript"),
            ("node", "javascript"),
            ("ts", "typescript"),
            ("mts", "typescript"),
            ("cts", "typescript"),
            ("sh", "bash"),
            ("shell", "bash"),
            ("zsh", "bash"),
            ("shellscript", "bash"),
            ("jsonc", "json"),
            ("yml", "yaml"),
            ("h", "c"),
            ("c++", "cpp"),
            ("cc", "cpp"),
            ("cxx", "cpp"),
            ("hpp", "cpp"),
            ("htm", "html"),
            ("xhtml", "html"),
            ("md", "markdown"),
            ("patch", "diff"),
            ("RUST", "rust"),
        ] {
            assert_eq!(grammar(alias), grammar(canonical), "{alias}");
            assert!(grammar(alias).is_some(), "{alias}");
        }
    }

    // C8 — une langue injectée se colore aussi (script dans du HTML).
    #[test]
    fn c8_injected_language_is_colored() {
        let tokens = colored("html", "<script>const a = 1;</script>");
        assert!(tokens.iter().any(|(w, t)| w == "const" && *t == Token::Keyword), "{tokens:?}");
    }

    // C8 — plusieurs octets par caractère : bornes justes.
    #[test]
    fn c8_multibyte_source_is_covered() {
        colored("rust", "let é = \"ça\"; // ½ 😀");
    }

    // C9 — langue inconnue : une plage neutre ; bloc vide : aucune plage.
    #[test]
    fn c9_unknown_language_is_one_neutral_span() {
        let t = highlight("klingon", "fn x");
        assert_eq!(t.spans.len(), 1);
        assert_eq!(t.spans[0].style, Style { code: true, ..Style::default() });
        assert!(highlight("rust", "").spans.is_empty());
    }

    fn nested_macros(depth: usize) -> String {
        format!("fn f() {{ {}{} }}", "a!(".repeat(depth), ")".repeat(depth))
    }

    // C44 refus — un bloc pathologique reste neutre et ne bloque pas ;
    // témoin : le même motif, petit, se colore.
    #[test]
    fn c44_pathological_block_is_cut_short() {
        assert!(colored("rust", &nested_macros(3)).iter().any(|(_, t)| *t == Token::Keyword), "témoin coloré");
        config(Grammar::Rust);
        let source = nested_macros(1000);
        let start = Instant::now();
        let text = highlight("rust", &source);
        let took = start.elapsed();
        assert!(took < Duration::from_secs(1), "coloration de {} o en {took:?}", source.len());
        assert_eq!(text.spans.len(), 1, "un bloc interrompu reste neutre");
        assert_eq!(text.content, source);
    }

    // C44 refus — au-delà du plafond, neutre ; témoin : juste en dessous, coloré.
    #[test]
    fn c44_oversized_block_stays_neutral() {
        let line = "let x = 1;\n";
        let under = line.repeat(MAX_BYTES / line.len());
        let over = format!("{under}{line}");
        assert!(under.len() <= MAX_BYTES && over.len() > MAX_BYTES);
        assert!(highlight("rust", &under).spans.iter().any(|s| s.style.token.is_some()), "témoin coloré");
        assert_eq!(highlight("rust", &over).spans.len(), 1);
    }

    // C44 — le budget du document se consume ; épuisé, plus rien ne se colore.
    #[test]
    fn c44_spent_budget_leaves_code_neutral() {
        let mut budget = BUDGET;
        assert!(highlight_within("rust", "fn f() {}", &mut budget).spans.len() > 1);
        assert!(budget < BUDGET, "le temps passé est retranché");
        let mut none = Duration::ZERO;
        assert_eq!(highlight_within("rust", "fn f() {}", &mut none).spans.len(), 1);
    }
}
