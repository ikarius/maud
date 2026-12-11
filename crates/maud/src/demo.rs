//! Le mode démo (C111) : `maud --demo <scénario> <fichier>` joue un scénario
//! minuté dans la fenêtre, pour filmer Maud sans toucher au clavier.

use std::time::Duration;

use gpui::Keystroke;

/// Un pas du scénario.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Pause(Duration),
    Keys(Vec<Keystroke>),
    Type(String),
    Repeat { key: Keystroke, times: u32, every: Duration },
    Replace { old: String, new: String },
    End,
}

/// Le scénario, ligne par ligne ; la première ligne invalide le refuse en se
/// nommant.
pub fn parse(source: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fail = |why: String| maud_doc::tr!("scénario, ligne {} : {why}", "scenario, line {}: {why}", n + 1);
        let (command, rest) = line.split_once(' ').map_or((line, ""), |(c, r)| (c, r.trim()));
        // gpui accepte une touche vide (`ctrl-`) : elle ne fait rien, c'est
        // une faute.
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
            "touches" if !rest.is_empty() => Step::Keys(rest.split_whitespace().map(key).collect::<Result<_, _>>()?),
            "tape" if !rest.is_empty() => Step::Type(rest.to_string()),
            "répète" => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                let [times, k, every] = parts[..] else {
                    return Err(fail(
                        maud_doc::lang::tr("attendu : répète <n> <touche> <ms>", "expected: répète <n> <key> <ms>")
                            .into(),
                    ));
                };
                let times = times
                    .parse()
                    .map_err(|_| fail(maud_doc::tr!("nombre invalide « {times} »", "invalid number \"{times}\"")))?;
                Step::Repeat { key: key(k)?, times, every: ms(every)? }
            }
            "remplace" => {
                let Some((old, new)) = rest.split_once(" => ") else {
                    return Err(fail(
                        maud_doc::lang::tr(
                            "attendu : remplace <ancien> => <nouveau>",
                            "expected: remplace <old> => <new>",
                        )
                        .into(),
                    ));
                };
                Step::Replace { old: old.to_string(), new: new.to_string() }
            }
            "fin" => Step::End,
            other => return Err(fail(maud_doc::tr!("commande inconnue « {other} »", "unknown command \"{other}\""))),
        });
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    // C111 — le scénario se lit ligne par ligne ; une ligne invalide le
    // refuse en se nommant.
    #[test]
    fn c111_scenario_parses_and_refuses_by_line() {
        let ok = parse(
            "# démo\n\npause 500\ntouches ctrl-t down\ntape licorne\nrépète 3 pagedown 200\nremplace Un => Deux\nfin\n",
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
        assert!(
            refused("touches ctrl-").starts_with("scénario, ligne 1 : touche invalide"),
            "{}",
            refused("touches ctrl-")
        );
        assert!(refused("\n\npause bientôt").starts_with("scénario, ligne 3 : durée invalide"));
        assert!(refused("remplace Un Deux").contains("ligne 1"));
        assert!(refused("répète 3 down").contains("ligne 1"));
    }
}
