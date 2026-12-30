//! The HTML that READMEs are laid out with: a closed list of tags, read as
//! text, links, headings and images (C183–C188). A block with anything else
//! is not read, and is shown as written (C185).

use std::collections::HashMap;
use std::sync::LazyLock;

/// A piece of a block that was read; names in lowercase, entities decoded.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token {
    Text(String),
    Open(String, Attributes),
    Close(String),
    /// `<br>`, `<img>`, `<source>`: nothing to close.
    Void(String, Attributes),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Attributes(Vec<(String, String)>);

impl Attributes {
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// The tags whose content goes in blocks of its own.
pub(crate) fn is_container(name: &str) -> bool {
    matches!(name, "p" | "div" | "center") || heading_level(name).is_some()
}

pub(crate) fn heading_level(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [b'h', n @ b'1'..=b'6'] => Some(n - b'0'),
        _ => None,
    }
}

fn is_inline(name: &str) -> bool {
    matches!(name, "strong" | "b" | "em" | "i" | "code" | "kbd" | "sub" | "sup" | "a" | "picture")
}

/// The pieces of an HTML block, comments left out; `None` if it holds a tag
/// outside the list, a malformed one, an image without a source, or no tag.
pub(crate) fn read(html: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = &comment[comment.find("-->")? + 3..];
            continue;
        }
        let inner = &rest[1..];
        if !inner.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            text.push('<');
            rest = inner;
            continue;
        }
        if !text.is_empty() {
            out.push(Token::Text(decode(&std::mem::take(&mut text))));
        }
        let (token, after) = tag(inner)?;
        out.push(token);
        rest = after;
    }
    text.push_str(rest);
    if !text.is_empty() {
        out.push(Token::Text(decode(&text)));
    }
    out.iter().any(|t| !matches!(t, Token::Text(_))).then_some(out)
}

/// The tag that starts after a `<`, and what follows its `>`.
fn tag(s: &str) -> Option<(Token, &str)> {
    let (closing, s) = s.strip_prefix('/').map_or((false, s), |s| (true, s));
    let end = s.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(s.len());
    let name = s[..end].to_ascii_lowercase();
    let (attributes, after) = attributes(&s[end..])?;
    let token = match name.as_str() {
        "img" if closing || attributes.get("src").is_none() => return None,
        "br" | "source" if closing => return None,
        "br" | "img" | "source" => Token::Void(name, attributes),
        n if !is_container(n) && !is_inline(n) => return None,
        _ if closing => Token::Close(name),
        _ => Token::Open(name, attributes),
    };
    Some((token, after))
}

/// The attributes up to the `>`, quoted or not, and what follows it.
fn attributes(mut s: &str) -> Option<(Attributes, &str)> {
    let mut out = Vec::new();
    // `<br-x>` is not `<br>`.
    if !s.starts_with(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>') {
        return None;
    }
    loop {
        s = s.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if let Some(after) = s.strip_prefix('>') {
            return Some((Attributes(out), after));
        }
        let end = s.find(|c: char| c.is_ascii_whitespace() || "=/>".contains(c))?;
        let key = s[..end].to_ascii_lowercase();
        let after = s[end..].trim_start();
        let Some(value) = after.strip_prefix('=') else {
            out.push((key, String::new()));
            s = after;
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next()? {
            quote @ ('"' | '\'') => value[1..].split_once(quote)?,
            _ => value.split_at(value.find(|c: char| c.is_ascii_whitespace() || c == '>')?),
        };
        out.push((key, decode(value)));
        s = after;
    }
}

/// Drops from `blocks`, the HTML blocks among siblings, those with a tag
/// without its pair. `<p>`, `<div>` and `<center>` may close in a later block
/// (C188), and are then dropped together; the others close in their own.
pub(crate) fn keep_paired(blocks: &mut [Option<Vec<Token>>]) {
    let mut bad = vec![false; blocks.len()];
    let mut linked: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
    let mut open: Vec<(usize, &str)> = Vec::new();
    // How many of each are open: a close without its pair does not search.
    let mut count: HashMap<&str, usize> = HashMap::new();
    for (ix, token) in blocks.iter().enumerate().flat_map(|(ix, b)| b.iter().flatten().map(move |t| (ix, t))) {
        match token {
            Token::Open(name, _) => {
                open.push((ix, name));
                *count.entry(name).or_default() += 1;
            }
            Token::Close(name) if count.get(name.as_str()).is_none_or(|n| *n == 0) => bad[ix] = true,
            Token::Close(name) => {
                while let Some((from, opened)) = open.pop() {
                    *count.entry(opened).or_default() -= 1;
                    if opened != name {
                        bad[from] = true;
                        continue;
                    }
                    if from != ix {
                        linked[from].push(ix);
                        linked[ix].push(from);
                        bad[ix] |= !matches!(opened, "p" | "div" | "center");
                    }
                    break;
                }
            }
            Token::Text(_) | Token::Void(..) => {}
        }
    }
    open.iter().for_each(|(ix, _)| bad[*ix] = true);
    let mut left: Vec<usize> = (0..blocks.len()).filter(|&ix| bad[ix]).collect();
    while let Some(ix) = left.pop() {
        blocks[ix] = None;
        for &other in &linked[ix] {
            if !std::mem::replace(&mut bad[other], true) {
                left.push(other);
            }
        }
    }
}

/// `&amp;`, `&#233;` and `&#xE9;` decoded; anything else as it is.
fn decode(s: &str) -> String {
    static NAMED: LazyLock<HashMap<&str, &str>> =
        LazyLock::new(|| entities::ENTITIES.iter().map(|e| (e.entity, e.characters)).collect());
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // The longest name is `&CounterClockwiseContourIntegral;`.
        let end = rest.bytes().take(40).position(|b| b == b';').map(|i| i + 1);
        let decoded = end.and_then(|end| {
            let number = rest[..end - 1].strip_prefix("&#").map(|n| match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => n.parse(),
            });
            match number {
                Some(n) => char::from_u32(n.ok()?).filter(|c| *c != '\0').map(String::from),
                None => NAMED.get(&rest[..end]).map(|c| c.to_string()),
            }
        });
        match (decoded, end) {
            (Some(c), Some(end)) => {
                out.push_str(&c);
                rest = &rest[end..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
