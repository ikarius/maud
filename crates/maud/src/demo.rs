//! The demo mode (C111): `maud --demo <scenario> <file>` plays a timed
//! scenario in the window, to film Maud without touching the keyboard.

use std::time::Duration;

use gpui::Keystroke;

/// A step of the scenario.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Pause(Duration),
    Keys(Vec<Keystroke>),
    Type(String),
    Repeat { key: Keystroke, times: u32, every: Duration },
    Replace { old: String, new: String },
    End,
}

/// The scenario, line by line; the first invalid line refuses it, naming
/// itself.
pub fn parse(source: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fail = |why: String| maud_doc::tr!("scénario, ligne {} : {why}", "scenario, line {}: {why}", n + 1);
        let (command, rest) = line.split_once(' ').map_or((line, ""), |(c, r)| (c, r.trim()));
        // gpui accepts an empty key (`ctrl-`): it does nothing, it is
        // a mistake.
        let key = |k: &str| {
            Keystroke::parse(k)
                .ok()
                .filter(|s| !s.key.is_empty())
                .ok_or_else(|| fail(maud_doc::tr!("touche invalide « {k} »", "invalid key \"{k}\"")))
        };
        let ms = |v: &str| {
            v.parse::<u64>()
                .map(Duration::from_millis)
                .map_err(|_| fail(maud_doc::tr!("durée invalide « {v} »", "invalid duration \"{v}\"")))
        };
        steps.push(match command {
            "pause" => Step::Pause(ms(rest)?),
            "keys" if !rest.is_empty() => Step::Keys(rest.split_whitespace().map(key).collect::<Result<_, _>>()?),
            "type" if !rest.is_empty() => Step::Type(rest.to_string()),
            "repeat" => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                let [times, k, every] = parts[..] else {
                    return Err(fail(
                        maud_doc::lang::tr("attendu : repeat <n> <touche> <ms>", "expected: repeat <n> <key> <ms>")
                            .into(),
                    ));
                };
                let times = times
                    .parse()
                    .map_err(|_| fail(maud_doc::tr!("nombre invalide « {times} »", "invalid number \"{times}\"")))?;
                Step::Repeat { key: key(k)?, times, every: ms(every)? }
            }
            "replace" => {
                let Some((old, new)) = rest.split_once(" => ") else {
                    return Err(fail(
                        maud_doc::lang::tr(
                            "attendu : replace <ancien> => <nouveau>",
                            "expected: replace <old> => <new>",
                        )
                        .into(),
                    ));
                };
                Step::Replace { old: old.to_string(), new: new.to_string() }
            }
            "end" => Step::End,
            other => return Err(fail(maud_doc::tr!("commande inconnue « {other} »", "unknown command \"{other}\""))),
        });
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    // C111 — the scenario is read line by line; an invalid line refuses
    // it, naming itself.
    #[test]
    fn c111_scenario_parses_and_refuses_by_line() {
        let ok = parse(
            "# démo\n\npause 500\nkeys ctrl-t down\ntype licorne\nrepeat 3 pagedown 200\nreplace Un => Deux\nend\n",
        )
        .unwrap();
        assert_eq!(
            ok,
            vec![
                Step::Pause(Duration::from_millis(500)),
                Step::Keys(vec![Keystroke::parse("ctrl-t").unwrap(), Keystroke::parse("down").unwrap()]),
                Step::Type("licorne".into()),
                Step::Repeat {
                    key: Keystroke::parse("pagedown").unwrap(),
                    times: 3,
                    every: Duration::from_millis(200)
                },
                Step::Replace { old: "Un".into(), new: "Deux".into() },
                Step::End,
            ]
        );
        let refused = |s: &str| parse(s).unwrap_err();
        assert_eq!(refused("pause 1\nvole haut"), "scénario, ligne 2 : commande inconnue « vole »");
        assert!(refused("keys ctrl-").starts_with("scénario, ligne 1 : touche invalide"), "{}", refused("keys ctrl-"));
        assert!(refused("\n\npause bientôt").starts_with("scénario, ligne 3 : durée invalide"));
        // The help of a malformed line names the English keyword, in French
        // as in English.
        assert_eq!(refused("replace Un Deux"), "scénario, ligne 1 : attendu : replace <ancien> => <nouveau>");
        assert_eq!(refused("repeat 3 down"), "scénario, ligne 1 : attendu : repeat <n> <touche> <ms>");
        maud_doc::lang::set_local(Some(maud_doc::lang::Lang::En));
        let english = (refused("replace Un Deux"), refused("repeat 3 down"));
        maud_doc::lang::set_local(None);
        assert_eq!(english.0, "scenario, line 1: expected: replace <old> => <new>");
        assert_eq!(english.1, "scenario, line 1: expected: repeat <n> <key> <ms>");
        // `keys` and `type` need an argument.
        for bare in ["keys", "type"] {
            assert!(refused(bare).starts_with("scénario, ligne 1 : "), "{bare} accepted without argument");
        }
        // The former French keywords are refused, with no alias; their English
        // equivalents parse above, in the same test.
        for old in ["touches ctrl-t", "tape licorne", "répète 3 down 200", "remplace Un => Deux", "fin"] {
            let word = old.split(' ').next().unwrap();
            assert_eq!(refused(old), format!("scénario, ligne 1 : commande inconnue « {word} »"), "{old}");
        }
    }

    // C111 — the scenario of the demo video reads without error, and edits
    // the file once.
    #[test]
    fn c111_video_scenario_parses() {
        let steps = parse(include_str!("../../../scripts/demo/scenario.txt")).unwrap();
        assert!(steps.iter().any(|s| matches!(s, Step::Replace { .. })), "no replace in the video scenario");
    }
}
