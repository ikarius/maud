//! The fonts of the reading mode, in the binary (C167): Atkinson Hyperlegible
//! Next and Mono (Braille Institute, SIL OFL 1.1, `assets/fonts/`), drawn for
//! low vision. Regular and bold only: the mode has no italics (C169).

/// The family of the body and of the headings.
pub const TEXT: &str = "Atkinson Hyperlegible Next";
/// The family of the code.
pub const CODE: &str = "Atkinson Hyperlegible Mono";

/// The font files.
pub const FILES: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.otf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Bold.otf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-Regular.otf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-Bold.otf"),
];
