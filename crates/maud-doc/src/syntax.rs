//! Code highlighting by tree-sitter grammar (C8, C9).
//!
//! A recognized language yields ranges typed by [`Token`] that cover the whole
//! source; an unknown language, or a failing parse, yields the source
//! as one neutral range. The text is never modified: only the ranges
//! change.
//!
//! The document is untrusted input: highlighting has a time budget
//! and a size cap, beyond which the code stays neutral (C44).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tree_sitter::Language;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

use crate::{Style, Text, literal};

/// The category of a highlighted token; the view gives it its color.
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

/// The recognized capture names, and their category. tree-sitter-highlight
/// maps each capture to the longest prefix present here (`function.method`
/// → `function`); a missing capture stays neutral.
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

/// tree-sitter-diff marks additions `@string` and removals `@keyword`:
/// its own categories, so that an addition is green and a removal red.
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

/// `Diff` is the last variant.
const GRAMMARS: usize = Grammar::Diff as usize + 1;

/// The parsing time a document's highlighting may take in total,
/// query compilation not included (C44).
pub const BUDGET: Duration = Duration::from_millis(250);

/// Beyond this, a block is not highlighted: its parsing and its ranges would cost
/// on every frame (C44).
pub const MAX_BYTES: usize = 128 * 1024;

/// The generic patterns of Go and JSON, to be placed first: their queries
/// write them after the specific patterns, for an engine where the first pattern
/// won.
const GO_GENERIC: &str = "(type_identifier) @type\n(field_identifier) @property\n(identifier) @variable\n";
const JSON_GENERIC: &str = "(string) @string\n";

/// `query` with `generic` moved to the front. If the query's wording changes,
/// it stays as is: C8 will catch it.
fn generic_first(query: &str, generic: &str) -> String {
    if query.contains(generic) { format!("{generic}{}", query.replacen(generic, "", 1)) } else { query.into() }
}

/// The tree-sitter-md injection, with `include-children`: without it, the
/// punctuation children of the `inline` node or of a block's content are removed
/// from the injected ranges, and nothing in them gets highlighted.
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

/// The name of a block (first word after ```), aliases included, case-insensitive. The
/// names are also those used by injection queries (`javascript`
/// in a `<script>` tag, `markdown_inline` in Markdown).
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

/// The configuration of a grammar, built on first request then
/// kept: compiling a query is costly, reusing it is not.
fn config(g: Grammar) -> Option<&'static HighlightConfiguration> {
    static SLOTS: [OnceLock<Option<HighlightConfiguration>>; GRAMMARS] = [const { OnceLock::new() }; GRAMMARS];
    SLOTS[g as usize].get_or_init(|| build(g)).as_ref()
}

fn build(g: Grammar) -> Option<HighlightConfiguration> {
    use Grammar::*;
    let lang = |f: tree_sitter_language::LanguageFn| Language::new(f);
    let js = || format!("{}\n{}", tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY);
    // A derived query comes after its base: when two patterns capture the
    // same node, the last one wins (checked on 0.27.2: JSX placed before
    // JavaScript loses its tags to `(identifier) @variable`).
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

/// The source of a code block, highlighted if the language is known (C8); otherwise,
/// or if parsing fails, a single neutral range (C9). Always in code style.
pub fn highlight(lang: &str, source: &str) -> Text {
    highlight_within(lang, source, &mut BUDGET.clone())
}

/// [`highlight`], within the parsing time left to the document, from which the time
/// spent is deducted. Budget exhausted, parse interrupted or block too large:
/// one neutral range (C44).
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

/// Runs `work` with a cancellation flag that a watchdog raises once
/// `budget` has elapsed; tree-sitter checks it during parsing and traversal.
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
    // A parse that does not yield the whole source is not shown.
    (text.content == source).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ranges follow one another with no gap or overlap, cover the source and
    /// are all in code style.
    fn assert_covers(text: &Text, source: &str) {
        assert_eq!(text.content, source);
        let mut at = 0;
        for s in &text.spans {
            assert_eq!(s.range.start, at, "gap or overlap at {at}");
            assert!(s.style.code, "range outside code style: {:?}", s.range);
            at = s.range.end;
        }
        assert_eq!(at, source.len(), "the source is not covered to the end");
    }

    fn colored(lang: &str, source: &str) -> Vec<(String, Token)> {
        let text = highlight(lang, source);
        assert_covers(&text, source);
        text.spans.iter().filter_map(|s| s.style.token.map(|t| (text.content[s.range.clone()].to_owned(), t))).collect()
    }

    // C8 — each listed language highlights an expected token of a typical snippet.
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
            // Functions, bases of composed queries, distinct categories.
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
            // Markdown: inline code, link, nested block.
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
                (!ok).then(|| format!("{lang}: \"{word}\" expected as {token:?}, got {tokens:?}"))
            })
            .collect();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    // C8 — aliases lead to the same grammar, case-insensitive.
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

    // C8 — an injected language is highlighted too (script in HTML).
    #[test]
    fn c8_injected_language_is_colored() {
        let tokens = colored("html", "<script>const a = 1;</script>");
        assert!(tokens.iter().any(|(w, t)| w == "const" && *t == Token::Keyword), "{tokens:?}");
    }

    // C8 — several bytes per character: correct bounds.
    #[test]
    fn c8_multibyte_source_is_covered() {
        colored("rust", "let é = \"ça\"; // ½ 😀");
    }

    // C9 — unknown language: one neutral range; empty block: no range.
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

    // C44 refusal — a pathological block stays neutral and does not hang;
    // control: the same pattern, small, gets highlighted.
    #[test]
    fn c44_pathological_block_is_cut_short() {
        assert!(colored("rust", &nested_macros(3)).iter().any(|(_, t)| *t == Token::Keyword), "control highlighted");
        config(Grammar::Rust);
        let source = nested_macros(1000);
        let start = Instant::now();
        let text = highlight("rust", &source);
        let took = start.elapsed();
        assert!(took < Duration::from_secs(1), "highlighting {} B in {took:?}", source.len());
        assert_eq!(text.spans.len(), 1, "an interrupted block stays neutral");
        assert_eq!(text.content, source);
    }

    // C44 refusal — beyond the cap, neutral; control: just below, highlighted.
    // An hour of budget: the cap alone decides, whatever the machine's speed.
    #[test]
    fn c44_oversized_block_stays_neutral() {
        let ample = || Duration::from_secs(3600);
        let line = "let x = 1;\n";
        let under = line.repeat(MAX_BYTES / line.len());
        let over = format!("{under}{line}");
        assert!(under.len() <= MAX_BYTES && over.len() > MAX_BYTES);
        let control = highlight_within("rust", &under, &mut ample());
        assert!(control.spans.iter().any(|s| s.style.token.is_some()), "control highlighted");
        assert_eq!(highlight_within("rust", &over, &mut ample()).spans.len(), 1);
    }

    // C44 — the document's budget is consumed; once exhausted, nothing more is highlighted.
    #[test]
    fn c44_spent_budget_leaves_code_neutral() {
        let mut budget = BUDGET;
        assert!(highlight_within("rust", "fn f() {}", &mut budget).spans.len() > 1);
        assert!(budget < BUDGET, "the time spent is deducted");
        let mut none = Duration::ZERO;
        assert_eq!(highlight_within("rust", "fn f() {}", &mut none).spans.len(), 1);
    }
}
