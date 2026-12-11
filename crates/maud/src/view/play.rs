//! Playing a demo scenario in the window (C111).

use gpui::{Context, Window};

use super::Reader;
use crate::demo::Step;

/// Between two typed letters.
const TYPING: std::time::Duration = std::time::Duration::from_millis(90);

impl Reader {
    /// Plays `steps`, each key through the window's shortcuts, like the
    /// keyboard; `remplace` writes into the open file, like an
    /// editor.
    pub(crate) fn play(&mut self, steps: Vec<Step>, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        cx.spawn_in(window, async move |_, cx| {
            for step in steps {
                match step {
                    Step::Pause(d) => cx.background_executor().timer(d).await,
                    Step::Keys(keys) => {
                        for k in keys {
                            cx.update(|window, cx| window.dispatch_keystroke(k, cx)).ok();
                        }
                    }
                    Step::Type(text) => {
                        for c in text.chars() {
                            let key = if c == ' ' { "space".to_string() } else { c.to_string() };
                            if let Ok(k) = gpui::Keystroke::parse(&key) {
                                let k = gpui::Keystroke { key_char: Some(c.to_string()), ..k };
                                cx.update(|window, cx| window.dispatch_keystroke(k, cx)).ok();
                            }
                            cx.background_executor().timer(TYPING).await;
                        }
                    }
                    Step::Repeat { key, times, every } => {
                        for _ in 0..times {
                            let k = key.clone();
                            cx.update(|window, cx| window.dispatch_keystroke(k, cx)).ok();
                            cx.background_executor().timer(every).await;
                        }
                    }
                    Step::Replace { old, new } => {
                        if let Some(path) = &path
                            && let Ok(text) = std::fs::read_to_string(path)
                        {
                            let tmp = path.with_extension("demo-tmp");
                            if std::fs::write(&tmp, text.replacen(&old, &new, 1)).is_ok() {
                                std::fs::rename(&tmp, path).ok();
                            }
                        }
                    }
                    Step::End => {
                        cx.update(|window, _| window.remove_window()).ok();
                        return;
                    }
                }
            }
        })
        .detach();
    }
}
