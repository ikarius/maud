//! The window: a centred column of text, nothing around it.
//!
//! Fonts, sizes and colours come from the resolved look (`look`), itself
//! drawn from the configuration, reloaded live (C47).

use gpui::{
    AnyElement, App, Application, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, ElementId, FocusHandle,
    FontFeatures, FontStyle, FontWeight, Hsla, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, Render, ScrollHandle, SharedString, StrikethroughStyle,
    StyledText, TextRun, TitlebarOptions, UnderlineStyle, Window, WindowAppearance, WindowBounds, WindowOptions,
    actions, canvas, div, font, img, prelude::*, px, relative, rgb, size,
};
use maud_doc::selection::{Pos, Selection, highlight};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use maud_doc::find::Found;
use maud_doc::{AlertKind, Align, Block, Document, LeafId, Style, Text, resolve};

use crate::config::{self, Config, Loaded};
use crate::hit::{Hit, Rect, locate};
use crate::look::{FontPicker, Look, palette};
use crate::pictures::{Entry, Job, Looks, Pictures};
use crate::scroll::{self, Heading, Mark};
use crate::watch::{Watch, watch};
use futures::channel::mpsc::UnboundedReceiver;
use maud_doc::lang::tr;

mod frame;
mod help;
mod images;
mod laid;
mod link;
mod nav;
mod page;
mod play;
mod status;
#[cfg(test)]
mod tests;
mod welcome;

#[cfg(test)]
use frame::Frame;
use frame::{app_id, borders, corners, opening_size, screen_size, window_decorations};
use laid::{Laid, is_aligned, take_marks};
use page::{Built, Goal, Page, Sheet};

const GAP: f32 = 16.;
/// Horizontal margin of the column, on each side.
const SIDE: f32 = 32.;

const CONTEXT: &str = "Reader";

actions!(
    maud,
    [
        Copy,
        SelectAll,
        ToggleToc,
        OpenSearch,
        Close,
        Top,
        Bottom,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Back,
        Forward,
        ToggleFrontMatter,
        ToggleStatus,
        ToggleHelp,
        InvertTheme,
        ToggleReading,
        Up,
        Down,
        PageUp,
        PageDown,
        TableLeft,
        TableRight,
        OpenFile
    ]
);

/// A document of the history, and where it was being read (C77).
#[derive(Debug, Clone)]
struct Place {
    path: PathBuf,
    mark: Mark,
}

/// What to do with a loaded document: a new one, opened at an anchor, or
/// a step in the history (C77).
enum Step {
    New(Option<String>),
    Back,
    Forward,
}

/// The zoom, in tenths of the configured size: from 50 % to 300 % (C71).
const ZOOM_MIN: i32 = 5;
/// The delay that groups ready pictures into a single render (C96).
const PICTURES_SETTLE: std::time::Duration = std::time::Duration::from_millis(80);
/// How long the position in the history shows after a change of document
/// (C147).
const POSITION_FOR: std::time::Duration = std::time::Duration::from_millis(1200);
/// How long the button of a code block says “Copied” (C89).
const COPIED_FOR: std::time::Duration = std::time::Duration::from_millis(1500);
/// How long a changed block stays highlighted after a reload (C129).
const FLASH_FOR: std::time::Duration = std::time::Duration::from_millis(800);
/// How long the banner of a message stays after the last one (C109).
const NOTICE_FOR: std::time::Duration = std::time::Duration::from_secs(4);
/// The quiet after the last step of a zoom burst (C85).
const ZOOM_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);
const ZOOM_MAX: i32 = 30;
/// On a touchpad, the wheel comes in pixels: one step every 40 px.
const ZOOM_PIXELS: f32 = 40.;

/// The width of the table of contents panel.
const TOC_WIDTH: f32 = 280.;

/// An open search: its query, its matches, the current one (C61).
#[derive(Default)]
struct Search {
    query: String,
    found: Vec<Found>,
    current: usize,
}

impl Search {
    /// “2/5”; nothing while the query is empty.
    fn label(&self) -> String {
        match (self.query.is_empty(), self.found.len()) {
            (true, _) => String::new(),
            (false, 0) => "0/0".into(),
            (false, n) => format!("{}/{n}", self.current + 1),
        }
    }
}

pub struct Reader {
    doc: Document,
    selection: Selection,
    /// The text of each leaf as drawn in the last frame, by
    /// leaf number; `None` if it was not drawn.
    layouts: Vec<Option<Laid>>,
    /// Per leaf, the ready formulas replaced on display (C57): mouse
    /// positions are mapped back to the model through them.
    splices: Vec<Vec<Splice>>,
    /// Where the inline formulas were painted in the last frame.
    #[cfg(test)]
    pub(crate) painted: std::rc::Rc<std::cell::RefCell<Vec<(LeafId, Bounds<Pixels>)>>>,
    /// Where the marks of the aligned texts were painted in the last frame.
    #[cfg(test)]
    marked: Marked,
    /// A drag started from a single click is under way: it alone moves the head.
    dragging: bool,
    /// The link under the last press, opened if the click ends without a selection.
    pressed_link: Option<String>,
    /// The document's folder: relative images resolve against it.
    dir: PathBuf,
    config: Config,
    fonts: FontPicker,
    appearance: WindowAppearance,
    /// The displayed look: the configuration's (`base`), enlarged by the zoom.
    look: Look,
    base: Look,
    /// The two looks of the configuration; `base.reading` says which one is
    /// worn (C166).
    looks: ModeLooks,
    /// The zoom in tenths (10: the configured size), and what the pixel wheel
    /// has accumulated towards the next step (C71).
    zoom: i32,
    zoom_pixels: f32,
    /// The watches (configuration, document), while the window lives.
    /// The watch on the document, then on the configuration (C14, C47):
    /// dropped, its reloading stops.
    doc_watch: Option<Watch>,
    /// The front matter is shown (C80): the configuration decides at
    /// opening, Ctrl+M afterwards.
    front_matter: bool,
    /// The status bar is shown, what it says about the file, and what
    /// redraws it so that the date stays right (C83).
    status: bool,
    file: Option<status::FileInfo>,
    status_tick: Option<gpui::Task<()>>,
    /// The zoom aimed at by a burst under way, and what will apply it (C85).
    pending_zoom: Option<i32>,
    /// The gesture sheet is shown (C86).
    help: bool,
    /// The code block just copied by its button, and what will forget it
    /// (C89).
    copied: Option<LeafId>,
    copied_task: Option<gpui::Task<()>>,
    /// The position in the history shown after a change of document, and
    /// what will hide it (C147).
    place_shown: Option<(usize, usize)>,
    place_task: Option<gpui::Task<()>>,
    /// The image just copied by its button (C137).
    copied_image: Option<ImageKey>,
    /// The image designated by a click, and its displayed source: Ctrl+C
    /// copies it (C142).
    designated: Option<(ImageKey, String)>,
    /// What puts an image on the clipboard: `wl-copy`; the tests record
    /// (C137).
    image_clipboard: images::Clipboard,
    /// The last message said, for the time of its banner (C109).
    notice: Option<String>,
    notice_task: Option<gpui::Task<()>>,
    /// The displayed theme is the inverse of the chosen theme (C87).
    inverted: bool,
    zoom_task: Option<gpui::Task<()>>,
    /// Its text, computed after drawing: the positions of the headings are
    /// only known then.
    status_text: (String, String),
    /// The displayed file, if there is one, and the history (C77).
    path: Option<PathBuf>,
    /// Launched without a file: the welcome page, until the first one opened
    /// (C108).
    welcome: bool,
    /// The welcome logo, rasterised for a background and a scale (C108).
    logo: Option<(u32, f32, std::sync::Arc<gpui::RenderImage>)>,
    /// The file pickers requested, for the tests (C108).
    #[cfg(test)]
    prompted: usize,
    back: Vec<Place>,
    forward: Vec<Place>,
    /// The anchor at which to open the document a link has just loaded (C76).
    anchor: Option<String>,
    config_watch: Option<Watch>,
    /// The scrolling of the virtualised page.
    scroll: Page,
    /// What the current frame shares between its blocks, and what it has built.
    sheet: Option<Sheet>,
    built: Built,
    /// The number of the displayed document: when it changes, the height table and
    /// the picture cache start over (C98, C100).
    doc_gen: usize,
    /// Per top-level block, its leaves; per leaf, its block (C97).
    block_leaves: Vec<std::ops::Range<LeafId>>,
    leaf_block: Vec<usize>,
    /// The stable ids of the stateful blocks (C50), computed per document.
    ids: HashMap<(&'static str, LeafId), usize>,
    /// The search matches, per leaf, and whether each is the current one.
    found_map: HashMap<LeafId, Vec<(std::ops::Range<usize>, bool)>>,
    /// The pictures served to the current frame, and those kept since the
    /// last change of document or appearance (C98).
    used: HashMap<u64, Job>,
    kept: HashMap<u64, Job>,
    kept_for: Option<(usize, u64)>,
    /// A jump to a leaf, settled after each frame (C101).
    goal: Option<Goal>,
    /// What a large keyboard step still has to travel (C102).
    pending_scroll: f32,
    /// The modified block a reload must show (C110).
    follow: Option<usize>,
    /// The changed blocks of the last reload, highlighted while they fade (C129).
    pub(crate) flash: Vec<usize>,
    flash_task: Option<gpui::Task<()>>,
    /// The last load requested; an older return is lost (C114).
    load_gen: u64,
    /// The generation of the document the derived tables are drawn from (C112).
    derived_for: usize,
    /// The block at the top of the list in each frame, for the tests (C103).
    #[cfg(test)]
    tops: Vec<usize>,
    /// In each frame of a jump: the position of the view if the target was
    /// painted, nothing otherwise, for the tests (C106).
    #[cfg(test)]
    jump_trace: Vec<Option<f32>>,
    /// Since a reload, where to hold the view: reapplied in each frame
    /// until the user scrolls (C15).
    restore: Option<Mark>,
    /// The last position set for the mark, a block and its offset or
    /// `usize::MAX` and document pixels (C113): the view is only set again
    /// if the target changes, never in a loop against gpui, which clamps it.
    applied: Option<(usize, f32)>,
    /// The block of the mark, found again in the displayed document, and the part
    /// of its height above the view (C113).
    restore_block: Option<(usize, f32)>,
    /// The computed pictures, rendered or in progress (C51, C58).
    pictures: Pictures,
    /// The date and size of each local image at the last load: an
    /// image whose date or size changes is read again (C53).
    image_stamps: HashMap<PathBuf, Stamp>,
    /// The images to read again, evicted in the next frame, where the window
    /// also allows freeing the atlas.
    stale_images: Vec<PathBuf>,
    /// The original size of local images, in px, measured once (C74);
    /// `None`: unreadable.
    natural: std::cell::RefCell<HashMap<PathBuf, Option<gpui::Size<f32>>>>,
    /// The messages said on stderr, so that the tests see them (C14).
    #[cfg(test)]
    said: Vec<String>,
    focus: FocusHandle,
    /// The table of contents is displayed (C60).
    toc: bool,
    /// The open search, if there is one (C61).
    search: Option<Search>,
    /// The link under the mouse, and its label (C176).
    hover: Option<link::Hover>,
    /// In tests: the imposed decorations (the test window has none), the
    /// requests made to the windowing system, the cursor requested.
    #[cfg(test)]
    pub(crate) decorations: Option<gpui::Decorations>,
    /// The last title given to the window: the test window does not render it.
    #[cfg(test)]
    pub(crate) title: Option<String>,
    #[cfg(test)]
    frames: Vec<Frame>,
    #[cfg(test)]
    cursor: std::rc::Rc<std::cell::Cell<CursorStyle>>,
    /// The `TextRun`s of each leaf in the last frame, so that the tests
    /// see what is really painted (C45, C46).
    #[cfg(test)]
    drawn: Vec<Option<Vec<TextRun>>>,
    /// Per drawn table, its left and right fades (C91).
    #[cfg(test)]
    fades: Vec<(bool, bool)>,
    /// The scrolling of each table, from one frame to the next, and the extent
    /// they had in the last one: when it changes, the fades are redrawn
    /// (C91).
    table_scrolls: std::cell::RefCell<HashMap<usize, ScrollHandle>>,
    table_extent: f32,
    /// The highlighted entry of the table of contents, and the scrolling of the
    /// table, which keeps it in view (C93).
    toc_current: Option<usize>,
    toc_scroll: ScrollHandle,
    /// The transient position bar (C94): the scrolling seen in the
    /// last frame, if it is shown, and what will hide it.
    last_offset: Option<Pixels>,
    position: bool,
    position_task: Option<gpui::Task<()>>,
    /// The render that will show the pictures ready since the last one (C96).
    pictures_task: Option<gpui::Task<()>>,
    #[cfg(test)]
    renders: usize,
}

/// `doc` returns the document: called once the application is ready, it lets
/// parsing happen during initialisation. `doc_path` is watched and
/// reloaded on each change (C14); `config_path`, if there is one, too.
pub fn open(
    title: String,
    doc: impl FnOnce() -> Document + 'static,
    doc_path: Option<PathBuf>,
    dir: PathBuf,
    config: Config,
    config_path: Option<PathBuf>,
    demo: Option<Vec<crate::demo::Step>>,
    ahead: Vec<PathBuf>,
) {
    Application::new().run(move |cx: &mut App| {
        bind_keys(cx);
        if let Err(e) = crate::look::embed_fonts(cx.text_system()) {
            eprintln!("{}", maud_doc::tr!("maud : polices de lecture : {e}", "maud: reading fonts: {e}"));
        }
        let fonts = FontPicker::from_system(cx.text_system().all_font_names());
        let doc = doc();
        // Under Wayland, gpui has no primary display: the known displays (C64).
        let primary = cx.primary_display().map(|d| d.bounds().size);
        let screens: Vec<_> = cx.displays().iter().map(|d| d.bounds().size).collect();
        let bounds = Bounds::centered(None, opening_size(screen_size(primary, &screens)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            app_id: Some(app_id(std::env::var("FLATPAK_ID").ok().as_deref())),
            // GNOME draws no decorations: the window takes care of them (C63).
            window_decorations: Some(window_decorations(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref())),
            ..Default::default()
        };
        let window = cx
            .open_window(options, |window, cx| cx.new(|cx| Reader::new(doc, dir, config, fonts, window, cx)))
            .expect("opening the window");
        window
            .update(cx, |reader, _, cx| match doc_path {
                Some(path) => {
                    reader.watch_doc(path, cx);
                    reader.queue_ahead(ahead, cx);
                }
                None => reader.welcome = true,
            })
            .ok();
        // The demo, in the window at its size (C111).
        if let Some(steps) = demo {
            window.update(cx, |reader, window, cx| reader.play(steps, window, cx)).ok();
        }
        window
            .update(cx, |reader, _, cx| {
                if let Some(path) = config_path {
                    reader.watch_config(path, cx);
                }
            })
            .ok();
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-c", Copy, Some(CONTEXT)),
        KeyBinding::new("ctrl-a", SelectAll, Some(CONTEXT)),
        KeyBinding::new("ctrl-t", ToggleToc, Some(CONTEXT)),
        KeyBinding::new("ctrl-f", OpenSearch, Some(CONTEXT)),
        KeyBinding::new("ctrl-q", Close, Some(CONTEXT)),
        KeyBinding::new("home", Top, Some(CONTEXT)),
        KeyBinding::new("ctrl-=", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("ctrl-+", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-=", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("ctrl--", ZoomOut, Some(CONTEXT)),
        KeyBinding::new("ctrl-0", ZoomReset, Some(CONTEXT)),
        KeyBinding::new("alt-left", Back, Some(CONTEXT)),
        KeyBinding::new("ctrl-m", ToggleFrontMatter, Some(CONTEXT)),
        KeyBinding::new("ctrl-b", ToggleStatus, Some(CONTEXT)),
        KeyBinding::new("ctrl-h", ToggleHelp, Some(CONTEXT)),
        KeyBinding::new("ctrl-i", InvertTheme, Some(CONTEXT)),
        KeyBinding::new("ctrl-l", ToggleReading, Some(CONTEXT)),
        KeyBinding::new("up", Up, Some(CONTEXT)),
        KeyBinding::new("down", Down, Some(CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(CONTEXT)),
        KeyBinding::new("alt-right", Forward, Some(CONTEXT)),
        KeyBinding::new("ctrl-left", Back, Some(CONTEXT)),
        KeyBinding::new("ctrl-right", Forward, Some(CONTEXT)),
        KeyBinding::new("end", Bottom, Some(CONTEXT)),
        KeyBinding::new("ctrl-w", Close, Some(CONTEXT)),
        KeyBinding::new("ctrl-o", OpenFile, Some(CONTEXT)),
        KeyBinding::new("shift-left", TableLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", TableRight, Some(CONTEXT)),
    ]);
}

impl Reader {
    pub fn new(
        doc: Document,
        dir: PathBuf,
        config: Config,
        mut fonts: FontPicker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        // `auto` follows the system appearance (C45).
        cx.observe_window_appearance(window, |r, window, cx| r.appearance_changed(window.appearance(), cx)).detach();
        let appearance = window.appearance();
        let looks = ModeLooks::new(&config, &mut fonts, appearance);
        let look = looks.of(config.reading.enabled).clone();
        let mut image_stamps = HashMap::new();
        changed_images(&doc, &dir, &mut image_stamps);
        let shows_front_matter = config.layout.front_matter == config::FrontMatter::Table;
        let shows_status = config.layout.status_bar;
        Reader {
            doc,
            selection: Selection::default(),
            layouts: Vec::new(),
            splices: Vec::new(),
            #[cfg(test)]
            painted: Default::default(),
            #[cfg(test)]
            marked: Default::default(),
            dragging: false,
            pressed_link: None,
            dir,
            config,
            fonts,
            appearance,
            base: look.clone(),
            look,
            looks,
            zoom: 10,
            zoom_pixels: 0.,
            doc_watch: None,
            front_matter: shows_front_matter,
            status: shows_status,
            file: None,
            status_text: Default::default(),
            pending_zoom: None,
            help: false,
            copied: None,
            copied_task: None,
            copied_image: None,
            designated: None,
            place_shown: None,
            place_task: None,
            image_clipboard: images::wl_copy(),
            flash: Vec::new(),
            flash_task: None,
            notice: None,
            notice_task: None,
            inverted: false,
            zoom_task: None,
            status_tick: shows_status.then(|| Self::status_ticker(cx)),
            path: None,
            welcome: false,
            logo: None,
            #[cfg(test)]
            prompted: 0,
            back: Vec::new(),
            forward: Vec::new(),
            anchor: None,
            config_watch: None,
            scroll: Page::new(),
            sheet: None,
            built: Built::default(),
            doc_gen: 0,
            block_leaves: Vec::new(),
            leaf_block: Vec::new(),
            ids: HashMap::new(),
            found_map: HashMap::new(),
            used: HashMap::new(),
            kept: HashMap::new(),
            kept_for: None,
            goal: None,
            pending_scroll: 0.,
            follow: None,
            derived_for: usize::MAX,
            load_gen: 0,
            #[cfg(test)]
            tops: Vec::new(),
            #[cfg(test)]
            jump_trace: Vec::new(),
            restore: None,
            applied: None,
            restore_block: None,
            pictures: Pictures::default(),
            image_stamps,
            stale_images: Vec::new(),
            natural: Default::default(),
            #[cfg(test)]
            said: Vec::new(),
            focus,
            toc: false,
            search: None,
            hover: None,
            #[cfg(test)]
            decorations: None,
            #[cfg(test)]
            title: None,
            #[cfg(test)]
            frames: Vec::new(),
            #[cfg(test)]
            cursor: std::rc::Rc::new(std::cell::Cell::new(CursorStyle::Arrow)),
            #[cfg(test)]
            drawn: Vec::new(),
            #[cfg(test)]
            fades: Vec::new(),
            table_scrolls: Default::default(),
            table_extent: 0.,
            toc_current: None,
            toc_scroll: ScrollHandle::new(),
            last_offset: None,
            position: false,
            position_task: None,
            pictures_task: None,
            #[cfg(test)]
            renders: 0,
        }
    }

    /// The system appearance has changed: in `auto`, the palette follows (C45).
    pub(crate) fn appearance_changed(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        self.appearance = appearance;
        // Only the palette depends on the appearance: no fonts or numbers to
        // revisit, no warnings to repeat (Wayland announces it in several goes).
        self.base.palette = self.shown_palette();
        self.look.palette = self.base.palette;
        // The designated image may show another source now (C143).
        self.designated = None;
        cx.notify();
    }

    fn shown_palette(&self) -> &'static crate::look::Palette {
        shown_palette(self.config.theme.mode, self.appearance, self.inverted, self.base.reading)
    }

    /// Wears the look of the reading mode, or the ordinary one, in the theme
    /// `mode` asks for and at the current zoom.
    fn wear(&mut self, reading: bool, mode: config::Mode) {
        self.base = self.looks.of(reading).clone();
        // The inversion applies to the palette the configuration chooses (C87).
        self.base.palette = shown_palette(mode, self.appearance, self.inverted, reading);
        self.look = self.base.zoomed(self.zoom as f32 / 10.);
    }

    /// The reading mode, or back to the ordinary look; the view stays where it
    /// was, as for a zoom step (C166).
    fn toggle_reading(&mut self, _: &ToggleReading, _: &mut Window, cx: &mut Context<Self>) {
        self.restore = Some(self.mark());
        self.applied = None;
        self.wear(!self.base.reading, self.config.theme.mode);
        cx.notify();
    }

    fn invert_theme(&mut self, _: &InvertTheme, _: &mut Window, cx: &mut Context<Self>) {
        self.inverted = !self.inverted;
        self.base.palette = self.shown_palette();
        self.look.palette = self.base.palette;
        // The designated image may show another source now (C143).
        self.designated = None;
        cx.notify();
    }

    /// A reloaded configuration: applied if it is valid, otherwise the current
    /// look stays and the error is said (C47).
    pub(crate) fn reload(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        match loaded {
            Ok((config, ignored)) => {
                apply_language(&config);
                // Another flavor, or other vaults: the document is read again (C154).
                if crate::vault::Settings::of(&config) != crate::vault::settings()
                    && let Some(path) = self.path.clone()
                {
                    cx.spawn(async move |this, cx| {
                        let loaded = cx.background_executor().spawn(async move { load_at(&path) }).await;
                        this.update(cx, |r, cx| r.reload_at(loaded, cx)).ok();
                    })
                    .detach();
                }
                crate::vault::set(&config);
                ignored.iter().for_each(|m| self.say(cx, m.clone()));
                self.looks = ModeLooks::new(&config, &mut self.fonts, self.appearance);
                // A changed key applies; unchanged, the toggle holds (C171).
                let changed = config.reading.enabled != self.config.reading.enabled;
                let reading = if changed { config.reading.enabled } else { self.base.reading };
                // The current zoom survives a reloaded configuration (C71).
                self.wear(reading, config.theme.mode);
                // Another theme may show another source (C143).
                self.designated = None;
                // A changed key applies; unchanged, the toggle holds (C80).
                if config.layout.status_bar != self.config.layout.status_bar {
                    self.set_status(config.layout.status_bar, cx);
                }
                if config.layout.front_matter != self.config.layout.front_matter {
                    self.front_matter = config.layout.front_matter == config::FrontMatter::Table;
                    self.find(false);
                }
                self.config = config;
                cx.notify();
            }
            Err(e) => {
                self.say(cx, maud_doc::tr!("{e} ; configuration précédente gardée", "{e}; previous configuration kept"))
            }
        }
    }

    /// Says `message` on stderr, and in a banner until 4 s after the last
    /// message (C109).
    fn say(&mut self, cx: &mut Context<Self>, message: String) {
        eprintln!("{}", maud_doc::tr!("maud : {message}", "maud: {message}"));
        #[cfg(test)]
        self.said.push(message.clone());
        self.notice = Some(message);
        self.notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE_FOR).await;
            this.update(cx, |r, cx| {
                r.notice = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Watches the document and reloads it on each change (C14).
    pub(crate) fn watch_doc(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.file = status::file_info(&path);
        self.path = Some(path.clone());
        match watch(&path) {
            Ok(w) => self.doc_watch = Some(self.follow(path, w, load_at, Self::reload_at, cx)),
            Err(e) => {
                self.doc_watch = None;
                self.say(
                    cx,
                    maud_doc::tr!("surveillance de {} impossible : {e}", "cannot watch {}: {e}", path.display()),
                );
            }
        }
    }

    /// Watches the configuration and rereads it on each change (C47).
    pub(crate) fn watch_config(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match watch(&path) {
            Ok(w) => self.config_watch = Some(self.follow(path, w, config::load, Self::reload, cx)),
            Err(e) => {
                if let Some(message) = config_watch_failure(&path, &e) {
                    self.say(cx, message);
                }
            }
        }
    }

    /// Rereads `path` with `load`, off the interface thread, on each change
    /// signalled by `w`, and hands the result to `apply`; a burst
    /// of events (write then rename) rereads only once. Returns the
    /// watch, to keep as long as we follow.
    fn follow<T: Send + 'static>(
        &mut self,
        path: PathBuf,
        (w, mut changes): (Watch, UnboundedReceiver<()>),
        load: fn(&Path) -> T,
        apply: fn(&mut Self, T, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Watch {
        cx.spawn(async move |this, cx| {
            use futures::StreamExt;
            while changes.next().await.is_some() {
                cx.background_executor().timer(DEBOUNCE).await;
                while changes.try_recv().is_ok() {}
                let path = path.clone();
                let loaded = cx.background_executor().spawn(async move { load(&path) }).await;
                if this.update(cx, |r, cx| apply(r, loaded, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        w
    }

    /// Files dropped on the window (C75): the first Markdown one, read
    /// off the interface thread, replaces the document; none, or
    /// unreadable, and nothing changes.
    pub(crate) fn drop_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_in(move || dropped(&paths).map_err(Unread::from), Step::New(None), window, cx);
    }

    /// The other files of the command line wait ahead in the history, in
    /// their order, read when reached (C146).
    pub(crate) fn queue_ahead(&mut self, ahead: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.forward = ahead.into_iter().rev().map(|path| Place { path, mark: scroll::mark(&[], 0.) }).collect();
        self.show_position(cx);
    }

    /// The displayed document's place in the history, from the oldest, and
    /// the history's length; none with a single document (C147, C148).
    fn history_position(&self) -> Option<(usize, usize)> {
        self.path.as_ref()?;
        let total = self.back.len() + 1 + self.forward.len();
        (total >= 2).then_some((self.back.len() + 1, total))
    }

    /// After a change of document, its place “k/n” for 1.2 s; a later change
    /// starts the delay again (C147, C151).
    fn show_position(&mut self, cx: &mut Context<Self>) {
        self.place_shown = self.history_position();
        if self.place_shown.is_none() {
            self.place_task = None;
            return;
        }
        self.place_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(POSITION_FOR).await;
            this.update(cx, |r, cx| {
                r.place_shown = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The previous document (C77), at the place where it was being read.
    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        self.step(Step::Back, window, cx);
    }

    fn forward(&mut self, _: &Forward, window: &mut Window, cx: &mut Context<Self>) {
        self.step(Step::Forward, window, cx);
    }

    /// A reread of `path`: applied only if it is still the
    /// displayed file; that of a file left behind is lost (C114).
    fn reload_at(&mut self, (path, loaded): (PathBuf, Result<Document, String>), cx: &mut Context<Self>) {
        if self.path.as_ref() == Some(&path) {
            self.reload_doc(loaded, cx);
        }
    }

    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let list = if matches!(step, Step::Back) { &self.back } else { &self.forward };
        let Some(Place { path, .. }) = list.last().cloned() else { return };
        self.open_in(move || read_doc(&path).map(|doc| (path, doc)), step, window, cx);
    }

    /// Reads a document with `load`, off the interface thread, and opens it in
    /// place of the displayed one, at `anchor` if there is one; an error is said.
    fn open_in(
        &mut self,
        load: impl FnOnce() -> Result<(PathBuf, Document), Unread> + Send + 'static,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only the last load requested applies (C114).
        self.load_gen += 1;
        let token = self.load_gen;
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx.background_executor().spawn(async move { load() }).await;
            this.update_in(cx, |r, window, cx| match loaded {
                _ if r.load_gen != token => {}
                Ok((path, doc)) => {
                    // The document left, and where it was being read.
                    let here = r.path.clone().map(|path| Place { path, mark: r.mark() });
                    let (anchor, mark) = match step {
                        Step::New(anchor) => {
                            r.back.extend(here);
                            r.forward.clear();
                            (anchor, None)
                        }
                        Step::Back => {
                            let place = r.back.pop();
                            r.forward.extend(here);
                            (None, place.map(|p| p.mark))
                        }
                        Step::Forward => {
                            let place = r.forward.pop();
                            r.back.extend(here);
                            (None, place.map(|p| p.mark))
                        }
                    };
                    r.replace_doc(path, doc, window, cx);
                    r.show_position(cx);
                    r.anchor = anchor;
                    // Back in the history: where we were reading (C15, C77).
                    if mark.is_some() {
                        r.restore = mark;
                        r.applied = None;
                    }
                }
                Err(e) => {
                    // A document of the history that is no text leaves it:
                    // otherwise it would stand in the way for good (C152). A
                    // missing file stays, it may come back (C77).
                    if e.not_text {
                        match step {
                            Step::Back => drop(r.back.pop()),
                            Step::Forward => drop(r.forward.pop()),
                            Step::New(_) => {}
                        }
                    }
                    r.say(cx, e.message);
                    r.show_position(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Once the new document is drawn, the view goes to the requested anchor
    /// (C76); an unknown anchor leaves it at the top.
    fn go_to_anchor(&mut self, cx: &mut Context<Self>) {
        let Some(anchor) = self.anchor.take() else { return };
        if let Some(leaf) = self.doc.target(&anchor) {
            self.go_to(leaf, cx);
        }
    }

    /// Another document takes the window: shown from its start, its
    /// images relative to its folder, and it is the one being watched (C75).
    fn replace_doc(&mut self, path: PathBuf, doc: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.welcome = false;
        self.dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        self.image_stamps.clear();
        changed_images(&doc, &self.dir, &mut self.image_stamps);
        self.follow = None;
        self.flash.clear();
        self.flash_task = None;
        self.install(doc);
        self.scroll_to(0.);
        let title = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        window.set_window_title(&title);
        #[cfg(test)]
        {
            self.title = Some(title);
        }
        self.watch_doc(path, cx);
        cx.notify();
    }

    /// A reloaded document replaces the displayed one; unreadable, the displayed one stays
    /// (C14); identical, nothing changes. The selection and positions of
    /// the old one no longer hold (C49); the view holds to the heading it
    /// was showing (C15).
    pub(crate) fn reload_doc(&mut self, loaded: Result<Document, String>, cx: &mut Context<Self>) {
        if let Ok(doc) = &loaded {
            // What the status bar says about the file (C83).
            if let Some(path) = &self.path {
                self.file = status::file_info(path);
                cx.notify();
            }
            // First of all: even an identical document (`:w`) rereads its modified
            // images (C53).
            let changed = changed_images(doc, &self.dir, &mut self.image_stamps);
            if !changed.is_empty() {
                self.stale_images.extend(changed);
                cx.notify();
            }
        }
        match loaded {
            Ok(doc) if doc == self.doc => {}
            Ok(doc) => {
                // The modified zone, out of view: the view will jump to it (C110).
                self.follow = self.zone_to_follow(&doc);
                self.flash_edits(&doc, cx);
                // A mark already set holds as long as the user has not
                // scrolled: that of an intermediate state (truncated file, not
                // yet drawn) does not replace it.
                if self.restore.is_none() {
                    self.restore = Some(self.mark());
                    self.applied = None;
                }
                self.install(doc);
                cx.notify();
            }
            Err(e) => self.say(cx, maud_doc::tr!("{e} ; document affiché gardé", "{e}; current document kept")),
        }
    }

    /// Installs `doc`: everything that depends on the displayed document starts over from it,
    /// at once, before any frame (C112). The matches are recomputed:
    /// the old ranges no longer designate anything.
    fn install(&mut self, doc: Document) {
        self.doc = doc;
        self.doc_gen += 1;
        self.goal = None;
        self.pending_scroll = 0.;
        self.copied = None;
        self.selection = Selection::default();
        // The designated image may be gone: released (C143).
        self.designated = None;
        self.dragging = false;
        self.pressed_link = None;
        self.derive();
        self.find(false);
    }

    /// The tables drawn from the document: leaves of each block, block of
    /// each leaf, stable ids, empty layouts at its size (C112).
    fn derive(&mut self) {
        let n = self.doc.leaves.len();
        self.layouts = vec![None; n];
        self.splices = vec![Vec::new(); n];
        #[cfg(test)]
        {
            self.drawn = vec![None; n];
        }
        self.block_leaves = self.doc.block_leaves();
        self.leaf_block = vec![0; n];
        for (b, r) in self.block_leaves.iter().enumerate() {
            for leaf in r.clone() {
                self.leaf_block[leaf] = b;
            }
        }
        self.ids = page::stable_ids(&self.doc);
        self.derived_for = self.doc_gen;
    }

    /// The block to bring the view to after a reload towards `new`: the modified
    /// zone, if it is unique, shown and out of view (C110).
    fn zone_to_follow(&self, new: &Document) -> Option<usize> {
        if !self.config.layout.follow_edits {
            return None;
        }
        let zone = self.doc.changed_zone(new)?;
        let block = zone.start.min(new.blocks.len().checked_sub(1)?);
        let hidden = !self.front_matter && matches!(new.blocks[block], Block::FrontMatter(_));
        let in_view = self.built.painted.borrow().contains(&zone.start);
        (!hidden && !in_view).then_some(block)
    }

    /// The headings, at their position in the document: exact if they are
    /// drawn, that of their block otherwise (C15, C101).
    fn drawn_headings(&self) -> Vec<Heading<'_>> {
        self.doc
            .toc()
            .into_iter()
            .map(|maud_doc::find::Entry { leaf, anchor, .. }| Heading { anchor, y: self.leaf_y(leaf, None) })
            .collect()
    }

    fn mark(&self) -> Mark {
        let mut mark = scroll::mark(&self.drawn_headings(), f32::from(-self.scroll.offset().y));
        let top = self.scroll.list.logical_scroll_top();
        let height = self.scroll.block_height(top.item_ix);
        let part = if height > 0. { f32::from(top.offset_in_item) / height } else { 0. };
        // A heading in the measured margin holds the view to the pixel (C15); further
        // away, the top block (C113).
        if mark.far(page::OVERDRAW) {
            mark.block = self.doc.print(top.item_ix).map(|p| (p, part));
        }
        mark
    }

    /// The mark found again in the displayed document: its block and the part of
    /// its height above the view (C113).
    pub(super) fn locate_mark(&mut self) {
        self.restore_block = self
            .restore
            .as_ref()
            .and_then(|m| m.block.as_ref())
            .and_then(|(print, part)| Some((self.doc.locate(print)?, *part)));
    }

    /// Sets the view on the block of the mark, at the wanted part of its
    /// current height, measured or estimated; nothing if it is already there (C113).
    pub(super) fn apply_block(&mut self, ix: usize, part: f32) -> bool {
        let offset = part * self.scroll.block_height(ix);
        if self.applied.is_some_and(|(i, o)| i == ix && (o - offset).abs() <= 0.5) {
            return false;
        }
        self.applied = Some((ix, offset));
        self.scroll.list.scroll_to(gpui::ListOffset { item_ix: ix, offset_in_item: px(offset) });
        true
    }

    /// A frame has just been drawn: the view returns to its mark if it
    /// has strayed from it (new document, content that has taken its size).
    /// Clamped to the possible scrolling and set only when it changes,
    /// it converges: no loop of frames.
    fn restore_scroll(&mut self, cx: &mut Context<Self>) {
        let Some(mark) = &self.restore else { return };
        if let Some((ix, part)) = self.restore_block {
            if self.apply_block(ix, part) {
                cx.notify();
            }
            return;
        }
        let max = f32::from(self.scroll.max_offset().height);
        let top = scroll::restore(mark, &self.drawn_headings()).min(max);
        if self.applied.is_some_and(|(i, a)| i == usize::MAX && (a - top).abs() <= 0.5) {
            return;
        }
        self.applied = Some((usize::MAX, top));
        self.scroll.set_offset(Point { x: px(0.), y: px(-top) });
        cx.notify();
    }

    /// After a frame: the diagrams it no longer has leave the cache and
    /// the atlas, those it lacks are rendered off the interface thread (C51).
    fn sync_pictures(&mut self, used: &HashMap<u64, Job>, window: &mut Window, cx: &mut Context<Self>) {
        let (dropped, new) = self.pictures.sync(used);
        for image in dropped {
            window.drop_image(image).ok();
        }
        let (looks, scale) = (Looks::new(&self.look), window.scale_factor());
        for (key, job) in new {
            let looks = looks.clone();
            cx.spawn(async move |this, cx| {
                let rendered = cx.background_executor().spawn(async move { job.render(&looks, scale) }).await;
                this.update(cx, |r, cx| {
                    r.pictures.finish(key, rendered);
                    r.show_pictures(cx);
                })
                .ok();
            })
            .detach();
        }
    }

    /// A picture is ready: a render within `PICTURES_SETTLE`, shared with
    /// those that will be ready by then (C96).
    fn show_pictures(&mut self, cx: &mut Context<Self>) {
        if self.pictures_task.is_some() {
            return;
        }
        self.pictures_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PICTURES_SETTLE).await;
            this.update(cx, |r, cx| {
                r.pictures_task = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// The rectangles of the leaves, in reading order.
    /// During painting (the link cursor), the blocks built for the
    /// margin still have their layouts, without bounds: only those
    /// of painted blocks count (C99).
    fn rects(&self) -> Vec<Option<Rect>> {
        let painted = self.built.painted.borrow();
        self.layouts
            .iter()
            .enumerate()
            .map(|(leaf, l)| {
                let block = self.leaf_block.get(leaf)?;
                if !painted.contains(block) {
                    return None;
                }
                let b = l.as_ref()?.bounds();
                Some(Rect {
                    top: f32::from(b.top()),
                    bottom: f32::from(b.bottom()),
                    left: f32::from(b.left()),
                    right: f32::from(b.right()),
                })
            })
            .collect()
    }

    fn layout(&self, leaf: LeafId) -> &Laid {
        self.layouts[leaf].as_ref().expect("locate only returns drawn leaves")
    }

    /// The link of the character exactly under `point`, if there is one.
    fn link_at(&self, point: Point<Pixels>) -> Option<String> {
        let Hit::Inside(leaf) = locate(&self.rects(), f32::from(point.x), f32::from(point.y)) else {
            return None;
        };
        let offset = to_model(&self.splices[leaf], self.layout(leaf).index_for_position(point).ok()?);
        let text = self.doc.text(leaf);
        text.spans.iter().find(|s| s.range.contains(&offset)).and_then(|s| s.style.link.clone())
    }

    /// The document position under a point of the window.
    fn pos_at(&self, point: Point<Pixels>) -> Pos {
        match locate(&self.rects(), f32::from(point.x), f32::from(point.y)) {
            // Above everything drawn: the start of the document if
            // the page is at the top, otherwise the end of the leaf that precedes the
            // first drawn block (C104).
            Hit::Start => {
                let first = self.built.painted.borrow().iter().min().copied();
                match first.and_then(|b| self.block_leaves.get(b)).map(|r| r.start) {
                    Some(start) if start > 0 => Pos { leaf: start - 1, offset: self.doc.text(start - 1).content.len() },
                    _ => Pos::default(),
                }
            }
            Hit::Inside(leaf) => {
                let offset = self.layout(leaf).index_for_position(point).unwrap_or_else(|i| i);
                Pos { leaf, offset: to_model(&self.splices[leaf], offset) }
            }
            Hit::EndOf(leaf) => Pos { leaf, offset: self.doc.text(leaf).content.len() },
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        // A click elsewhere in the page releases the designated image (C143).
        self.designated = None;
        if self.layouts.is_empty() {
            return;
        }
        let at = self.pos_at(event.position);
        self.dragging = event.click_count == 1;
        self.pressed_link = if event.click_count == 1 { self.link_at(event.position) } else { None };
        self.selection = match event.click_count {
            1 => Selection::caret(at),
            2 => self.doc.word_at(at),
            _ => self.doc.leaf_at(at),
        };
        cx.notify();
    }

    // Listened to over the whole window, and beyond during a drag: a drag
    // that leaves the window continues (C33).
    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            self.selection.head = self.pos_at(event.position);
            cx.notify();
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button == MouseButton::Left {
            self.dragging = false;
            // A click on a link opens it; a drag started from a link selects.
            if let Some(url) = self.pressed_link.take()
                && self.selection.is_empty()
            {
                if is_external(&url) {
                    cx.open_url(&url);
                } else if let Some(target) = url.strip_prefix(maud_doc::WIKI)
                    && let Some(root) = self.vault()
                {
                    self.open_wiki(root, target, window, cx);
                } else if let Some((path, anchor)) = self.markdown_link(&url) {
                    // Another Markdown document takes the window (C76).
                    self.open_in(move || read_doc(&path).map(|doc| (path, doc)), Step::New(anchor), window, cx);
                } else if let Some(leaf) = url.strip_prefix('#').and_then(|f| self.doc.target(f)) {
                    // An internal link brings its heading or its note to the top; an
                    // unknown anchor does nothing (C66).
                    self.go_to(leaf, cx);
                }
            }
            self.share_primary(cx);
        }
    }

    /// The vault of the displayed document, if it is read in Obsidian's flavor.
    fn vault(&self) -> Option<PathBuf> {
        self.path.as_deref().and_then(crate::vault::root_of)
    }

    /// A `[[link]]`: the note of the vault by that name, at its heading (C155,
    /// C156, C157), looked for off the interface thread; none, and a message
    /// names it (C158); another file, and a message says Maud opens only notes
    /// (C161).
    fn open_wiki(&mut self, root: PathBuf, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (name, anchor) = target.split_once('#').map_or((target, None), |(n, a)| (n, Some(a.to_owned())));
        let name = name.to_owned();
        let load = move || {
            let Some(path) = crate::vault::find(&root, &name) else {
                return Err(Unread::from(maud_doc::tr!(
                    "« {} » : aucune note de ce nom dans le coffre",
                    "\"{}\": no note by that name in the vault",
                    name
                )));
            };
            if !is_markdown(&path) {
                return Err(Unread::from(maud_doc::tr!(
                    "« {} » : Maud n'ouvre que les notes",
                    "\"{}\": Maud opens only notes",
                    name
                )));
            }
            read_doc(&path).map(|doc| (path, doc))
        };
        self.open_in(load, Step::New(anchor), window, cx);
    }

    /// A click on this link would do something: open it, or go to its target.
    fn follows(&self, url: &str) -> bool {
        is_external(url)
            || url.starts_with(maud_doc::WIKI) && self.vault().is_some()
            || url.strip_prefix('#').is_some_and(|f| self.doc.target(f).is_some())
            || self.markdown_link(url).is_some()
    }

    /// The existing Markdown file this link points to, resolved from the
    /// document's folder, and its anchor (C76).
    fn markdown_link(&self, url: &str) -> Option<(PathBuf, Option<String>)> {
        if is_external(url) || url.starts_with('#') {
            return None;
        }
        let (file, anchor) = url.split_once('#').map_or((url, None), |(f, a)| (f, Some(a.to_owned())));
        let maud_doc::ImageSrc::Local(path) = resolve(file, &self.dir) else { return None };
        (is_markdown(&path) && path.is_file()).then_some((path, anchor))
    }

    /// Under Linux, the primary selection (middle click) follows the selection;
    /// an empty selection does not overwrite it.
    fn share_primary(&self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            cx.write_to_primary(ClipboardItem::new_string(self.doc.selected_text(&self.selection)));
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        // A designated image, rather than the text (C142).
        if let Some((key, src)) = self.designated.clone() {
            return self.copy_image(key, src, cx);
        }
        if !self.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.doc.selected_text(&self.selection)));
        }
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        // The text chosen now is what Ctrl+C copies (C143).
        self.designated = None;
        self.selection = self.doc.select_all();
        // Hidden, the front matter is not part of it (C80).
        if !self.front_matter && self.doc.front_matter > 0 && self.doc.front_matter < self.doc.leaves.len() {
            self.selection.anchor = Pos { leaf: self.doc.front_matter, offset: 0 };
        }
        self.share_primary(cx);
        cx.notify();
    }

    /// Ctrl+Q, Ctrl+W: the window closes; once the last one is closed, the application
    /// quits (C62).
    fn close(&mut self, _: &Close, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    /// Zooms by `steps` tenths, within the bounds (C71). A burst of steps
    /// applies only once, `ZOOM_SETTLE` after the last: each
    /// application lays out the whole document again (C85). `0`, the configured
    /// size, applies at once and cancels the burst.
    fn zoom_by(&mut self, steps: i32, cx: &mut Context<Self>) {
        if steps == 0 {
            // The task under way, when it wakes up, will find nothing to apply.
            self.pending_zoom = None;
            self.apply_zoom(10, cx);
            cx.notify();
            return;
        }
        let from = self.pending_zoom.unwrap_or(self.zoom);
        let zoom = (from + steps).clamp(ZOOM_MIN, ZOOM_MAX);
        if zoom == from {
            return;
        }
        self.pending_zoom = Some(zoom);
        // Replaced, the previous task drops: the delay restarts from the last step.
        self.zoom_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ZOOM_SETTLE).await;
            this.update(cx, |r, cx| {
                if let Some(zoom) = r.pending_zoom.take() {
                    r.apply_zoom(zoom, cx);
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Applies the zoom; the heading at the top of the view stays there, as after a
    /// reload (C71, C15).
    fn apply_zoom(&mut self, zoom: i32, cx: &mut Context<Self>) {
        if zoom == self.zoom {
            return;
        }
        // The view before this step, not that of a previous step: in the meantime,
        // the user may have moved it without the wheel (Home, End, table).
        self.restore = Some(self.mark());
        self.applied = None;
        self.zoom = zoom;
        self.look = self.base.zoomed(zoom as f32 / 10.);
        cx.notify();
    }

    fn zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(1, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(-1, cx);
    }

    /// Shows or hides the front matter (C80); a selection that touches it
    /// drops when it is hidden.
    fn toggle_front_matter(&mut self, _: &ToggleFrontMatter, _: &mut Window, cx: &mut Context<Self>) {
        self.front_matter = !self.front_matter;
        if !self.front_matter && self.selection.anchor.leaf.min(self.selection.head.leaf) < self.doc.front_matter {
            self.selection = Selection::default();
        }
        self.find(false);
        cx.notify();
    }

    /// The blocks `new` changes, highlighted until `FLASH_FOR` has passed (C129).
    fn flash_edits(&mut self, new: &Document, cx: &mut Context<Self>) {
        self.flash = if self.config.layout.flash_edits { self.doc.changed_blocks(new) } else { Vec::new() };
        self.flash_task = (!self.flash.is_empty()).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FLASH_FOR).await;
                this.update(cx, |r, cx| {
                    r.flash.clear();
                    cx.notify();
                })
                .ok();
            })
        });
    }

    /// The button of a code block: its source to the clipboard, and
    /// “Copied” for 1.5 s on the button (C89).
    fn copy_code(&mut self, leaf: LeafId, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.doc.text(leaf).content.clone()));
        self.copied_image = None;
        self.copied = Some(leaf);
        self.forget_copied(cx);
    }

    /// “Copied” goes away from the buttons after 1.5 s (C89, C137).
    fn forget_copied(&mut self, cx: &mut Context<Self>) {
        self.copied_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |r, cx| {
                r.copied = None;
                r.copied_image = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// A click on an image designates it, for Ctrl+C; it starts no selection
    /// and clears the one there was (C142).
    fn designate(&mut self, key: ImageKey, src: String, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        self.selection = Selection::default();
        self.dragging = false;
        self.pressed_link = None;
        self.designated = Some((key, src));
        cx.notify();
    }

    /// The button of an image, `src` being the displayed source: a local
    /// image's bytes to the clipboard with their type, read and handed over
    /// away from the window (C137); a remote one's address as text (C139).
    /// If the image cannot go, its path as text, and a message (C140).
    fn copy_image(&mut self, key: ImageKey, src: String, cx: &mut Context<Self>) {
        let local = match resolve(&src, &self.dir) {
            maud_doc::ImageSrc::Remote(url) => {
                cx.write_to_clipboard(ClipboardItem::new_string(url));
                self.copied = None;
                self.copied_image = Some(key);
                return self.forget_copied(cx);
            }
            local => local,
        };
        let maud_doc::ImageSrc::Local(path) = &local else { unreachable!() };
        let path = path.clone();
        // Gone since it was shown, or grown past C39's limit: it does not go.
        let readable = local.loadable().is_some();
        let clipboard = self.image_clipboard.clone();
        cx.spawn(async move |this, cx| {
            let read = path.clone();
            let put = if readable {
                cx.background_executor().spawn(async move { images::put(&read, &clipboard) }).await
            } else {
                Err(maud_doc::tr!("fichier illisible", "unreadable file").to_string())
            };
            this.update(cx, |r, cx| match put {
                Ok(()) => {
                    r.copied = None;
                    r.copied_image = Some(key);
                    r.forget_copied(cx);
                }
                Err(e) => {
                    let path = path.display().to_string();
                    cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                    r.say(
                        cx,
                        maud_doc::tr!(
                            "image non copiée ({e}) : son chemin l'est, {path}",
                            "image not copied ({e}): its path is, {path}"
                        ),
                    );
                }
            })
            .ok();
        })
        .detach();
    }

    fn toggle_help(&mut self, _: &ToggleHelp, _: &mut Window, cx: &mut Context<Self>) {
        self.help = !self.help;
        cx.notify();
    }

    fn toggle_status(&mut self, _: &ToggleStatus, _: &mut Window, cx: &mut Context<Self>) {
        self.set_status(!self.status, cx);
    }

    /// Shows or hides the status bar (C83); when shown, it redraws
    /// every 30 s so that “N min ago” stays right.
    fn set_status(&mut self, on: bool, cx: &mut Context<Self>) {
        self.status = on;
        self.status_tick = on.then(|| Self::status_ticker(cx));
        cx.notify();
    }

    fn status_ticker(cx: &mut Context<Self>) -> gpui::Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(status::STATUS_TICK).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
    }

    fn zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(0, cx);
    }

    /// Ctrl+wheel: one step per notch, or every 40 px of a touchpad;
    /// upwards, larger (C71).
    fn zoom_wheel(&mut self, e: &gpui::ScrollWheelEvent, cx: &mut Context<Self>) {
        let steps = match e.delta {
            gpui::ScrollDelta::Lines(l) => l.y.signum() as i32,
            gpui::ScrollDelta::Pixels(p) => {
                self.zoom_pixels += f32::from(p.y);
                let steps = (self.zoom_pixels / ZOOM_PIXELS).trunc();
                self.zoom_pixels -= steps * ZOOM_PIXELS;
                steps as i32
            }
        };
        if steps != 0 {
            self.zoom_by(steps, cx);
        }
    }

    /// Home: the top of the document; End: the bottom (C68).
    fn top(&mut self, _: &Top, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_to(0.);
        cx.notify();
    }

    fn bottom(&mut self, _: &Bottom, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_to(f32::MAX);
        cx.notify();
    }

    fn toggle_toc(&mut self, _: &ToggleToc, _: &mut Window, cx: &mut Context<Self>) {
        self.toc = !self.toc;
        cx.notify();
    }

    fn open_search(&mut self, _: &OpenSearch, _: &mut Window, cx: &mut Context<Self>) {
        self.search.get_or_insert_with(Search::default);
        cx.notify();
    }

    /// The open search takes the keys: typing, Backspace,
    /// Enter (Shift+Enter), Escape (C61). Closed, it takes none.
    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Escape first closes the gesture sheet, and only it (C86).
        if self.help && e.keystroke.key == "escape" {
            self.help = false;
            cx.notify();
            return;
        }
        // Space: one screen down (Shift: up), except in the
        // search, where it is a letter (C92). Not a bound shortcut: it
        // would come before typing.
        if self.search.is_none()
            && e.keystroke.key == "space"
            && !e.keystroke.modifiers.control
            && !e.keystroke.modifiers.alt
        {
            self.page(!e.keystroke.modifiers.shift, cx);
            return;
        }
        // Escape releases the designated image, once the sheet and the search
        // are closed (C143).
        if self.search.is_none() && self.designated.is_some() && e.keystroke.key == "escape" {
            self.designated = None;
            cx.notify();
            return;
        }
        let Some(search) = &mut self.search else { return };
        let k = &e.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        match k.key.as_str() {
            "escape" => self.search = None,
            "enter" => {
                let n = search.found.len();
                if n > 0 {
                    search.current =
                        if k.modifiers.shift { (search.current + n - 1) % n } else { (search.current + 1) % n };
                    self.reveal();
                }
            }
            "backspace" => {
                search.query.pop();
                self.find(true);
            }
            key => {
                let typed = match (&k.key_char, key) {
                    (Some(c), _) => c.clone(),
                    (None, "space") => " ".into(),
                    (None, key) if key.chars().count() == 1 => key.into(),
                    _ => return,
                };
                if typed.chars().any(char::is_control) {
                    return;
                }
                search.query.push_str(&typed);
                self.find(true);
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Recomputes the matches of the open search; `fresh`: the
    /// query has changed, the current one becomes the first again and comes into view.
    fn find(&mut self, fresh: bool) {
        let Some(search) = &mut self.search else { return };
        search.found = self.doc.search(&search.query);
        // Hidden, the front matter is not searched (C80).
        if !self.front_matter {
            search.found.retain(|f| f.leaf >= self.doc.front_matter);
        }
        search.current = if fresh { 0 } else { search.current.min(search.found.len().saturating_sub(1)) };
        if fresh {
            self.reveal();
        }
    }

    /// Brings the current match into the view, at a third of its height, if
    /// it is not there already (C61).
    fn reveal(&mut self) {
        let Some(f) = self.search.as_ref().and_then(|s| s.found.get(s.current)) else { return };
        let (leaf, start) = (f.leaf, f.range.start);
        // Drawn and in view: nothing to do. Otherwise, at a third, even if its
        // block has never been drawn (C101).
        if let Some(Some(layout)) = self.layouts.get(leaf)
            && let Some(p) = layout.position_for_index(to_display(&self.splices[leaf], start))
        {
            let view = self.scroll.bounds();
            if p.y >= view.top() && p.y + layout.line_height() <= view.bottom() {
                return;
            }
        }
        self.aim(leaf, Some(start), 1. / 3.);
    }

    /// Brings the heading of leaf `leaf` to the top of the view (C60).
    fn go_to(&mut self, leaf: LeafId, cx: &mut Context<Self>) {
        self.aim(leaf, None, 0.);
        cx.notify();
    }

    /// Scrolls to `top`, clamped to the document; the view then belongs to
    /// the user, the mark of a reload drops (C15).
    fn scroll_to(&mut self, top: f32) {
        // The view goes elsewhere: no mark, no jump, no step under way (C15,
        // C102); `aim` and `settle_goal` set theirs again afterwards.
        self.restore = None;
        self.goal = None;
        self.pending_scroll = 0.;
        // The bottom, whatever the estimate of the blocks never drawn (C100).
        if top >= f32::MAX {
            self.scroll.to_end();
            return;
        }
        let max = f32::from(self.scroll.max_offset().height);
        self.scroll.set_offset(Point { x: px(0.), y: px(-top.clamp(0., max)) });
    }

    /// The table of contents panel: the headings indented by their
    /// level, each clickable (C60).
    fn toc_panel(&self, look: &Look, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look.palette;
        div()
            .id("toc")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(px(TOC_WIDTH))
            .overflow_y_scroll()
            .track_scroll(&self.toc_scroll)
            .py(px(24.))
            // No background: the window's, rounded, must not be
            // covered by a square corner (C70).
            .border_r_1()
            .border_color(rgb(p.rule))
            // The configured size, not the zoomed one (C81).
            .text_size(px(self.base.toc_size))
            .line_height(relative(1.4))
            .children(self.doc.toc().into_iter().enumerate().map(|(i, e)| {
                let leaf = e.leaf;
                // The current section: a stroke, the ink, a background (C93).
                let current = self.toc_current == Some(i);
                div()
                    .id(ElementId::named_usize("toc", i))
                    .pl(px(16. + 14. * f32::from(e.level.saturating_sub(1))))
                    .pr(px(16.))
                    .py(px(3.))
                    .border_l_2()
                    .border_color(rgb(if current { p.link } else { p.background }))
                    .when(current, |d| d.bg(rgb(p.code_background)).debug_selector(|| "toc-current".into()))
                    .text_color(rgb(if current || e.level <= 2 { p.ink } else { p.muted }))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(p.code_background)))
                    .on_click(cx.listener(move |r, _, window, cx| {
                        // The click must not take focus away from the shortcuts.
                        window.focus(&r.focus);
                        r.go_to(leaf, cx);
                    }))
                    .child(
                        div().debug_selector(move || format!("toc-{i}")).child(SharedString::from(e.text.to_string())),
                    )
            }))
    }

    /// The search bar: the query and the count (C61).
    fn search_bar(search: &Search, look: &Look) -> impl IntoElement {
        let p = look.palette;
        let (query, ink) = if search.query.is_empty() {
            (tr("Rechercher", "Search").to_string(), p.muted)
        } else {
            (search.query.clone(), p.ink)
        };
        div()
            .occlude()
            .absolute()
            // Below the strip that moves the window (C63).
            .top(px(frame::EDGE + frame::STRIP + 4.))
            .right(px(20.))
            .min_w(px(220.))
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(rgb(p.header_background))
            .border_1()
            .border_color(rgb(p.rule))
            .text_size(px(look.body_size * 0.875))
            .child(div().flex_1().text_color(rgb(ink)).child(query))
            .child(div().debug_selector(|| "search-count".into()).text_color(rgb(p.muted)).child(search.label()))
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.renders += 1;
        }
        // Modified images leave gpui's cache and the atlas (C53).
        for path in std::mem::take(&mut self.stale_images) {
            self.natural.get_mut().remove(&path);
            let resource = gpui::Resource::Path(path.clone().into());
            if let Some(Ok(image)) = window.get_asset::<gpui::ImgResourceLoader>(&resource, cx) {
                window.drop_image(image).ok();
            }
            gpui::ImageSource::from(path).remove_asset(cx);
        }
        // Cloned (`SharedString`s): the blocks are built after this render.
        let look = &self.look.clone();
        // The column is counted in characters of the body font (C48).
        let text_system = window.text_system();
        let ch = text_system
            .ch_advance(text_system.resolve_font(&font(look.body.clone())), px(look.body_size))
            .unwrap_or(px(look.body_size * 0.5));
        // The width of a table: that of the text column, or of the page
        // if it is narrower (C90).
        let page = f32::from(window.viewport_size().width) - if self.toc { TOC_WIDTH } else { 0. };
        let available = f32::from(ch * look.max_width).min(page - 2. * SIDE).max(0.);
        // Before everything else: the end of the frame stores what it has built, and
        // the other after-drawing callbacks read safe layouts (C99).
        cx.defer_in(window, |r, window, cx| r.end_page(window, cx));
        self.begin_page(available);
        let scale = window.scale_factor();
        // The picture cache starts over when the document or the appearance changes
        // (C98).
        let appearance = crate::pictures::key(&look.body_size.to_bits(), &Looks::new(look).diagram, scale);
        if self.kept_for != Some((self.doc_gen, appearance)) {
            self.kept.clear();
            self.kept_for = Some((self.doc_gen, appearance));
        }
        self.found_map.clear();
        if let Some(s) = &self.search {
            for (i, f) in s.found.iter().enumerate() {
                self.found_map.entry(f.leaf).or_default().push((f.range.clone(), i == s.current));
            }
        }
        #[cfg(test)]
        {
            self.painted.borrow_mut().clear();
            self.marked.borrow_mut().clear();
        }
        self.sheet = Some(Sheet {
            look: look.clone(),
            available,
            scale,
            column: f32::from(ch * look.max_width) + 2. * SIDE,
            view: self.scroll.bounds(),
        });
        // The page has moved since the last frame: the position bar
        // shows, for one second (C94).
        self.note_movement(cx);
        // The current section, once the headings are placed: highlighted in the
        // table, which scrolls to show it (C93).
        if self.toc {
            cx.defer_in(window, |r, _, cx| {
                let current = r.current_heading();
                if current != r.toc_current {
                    r.toc_current = current;
                    if let Some(i) = current {
                        r.toc_scroll.scroll_to_item(i);
                    }
                    cx.notify();
                }
            });
        }
        // The tables measured, their fades are recomputed: the extent
        // to scroll is only known after drawing (C91).
        cx.defer_in(window, |r, _, cx| {
            let extent: f32 = r.table_scrolls.borrow().values().map(|h| f32::from(h.max_offset().width)).sum();
            if (extent - r.table_extent).abs() > 0.5 {
                r.table_extent = extent;
                cx.notify();
            }
        });
        // The positions of the new document are only known after this frame.
        if self.restore.is_some() {
            cx.defer_in(window, |r, _, cx| r.restore_scroll(cx));
        }
        if self.anchor.is_some() {
            cx.defer_in(window, |r, _, cx| r.go_to_anchor(cx));
        }
        // The text of the bar, once the headings are placed; when changed, it is
        // redrawn, and the next frame finds it identical (C83).
        if self.status {
            cx.defer_in(window, |r, _, cx| {
                let text = r.status_texts();
                if text != r.status_text {
                    r.status_text = text;
                    cx.notify();
                }
            });
        }
        let this = cx.entity();
        let window_mouse = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let reader = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        reader.update(cx, |r, cx| r.mouse_move(e, cx));
                    }
                });
                // Ctrl+wheel zooms, and the page does not scroll: caught before it.
                let zoom = this.clone();
                window.on_mouse_event(move |e: &gpui::ScrollWheelEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.modifiers.control {
                        zoom.update(cx, |r, cx| r.zoom_wheel(e, cx));
                        cx.stop_propagation();
                    }
                });
                let reader = this;
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        reader.update(cx, |r, cx| r.mouse_up(e, window, cx));
                    }
                });
            },
        );

        let handles = self.frame_handles(window, cx);
        let round = corners(self.decorations(window));
        let edges = borders(self.decorations(window));
        let reader = cx.entity();
        let page = div()
            .id("page")
            // The open table takes its place on the left; the column is
            // recentred in what remains, without being covered (C60).
            .when(self.toc, |d| d.pl(px(TOC_WIDTH)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            // The user scrolls: the view belongs to them, the mark and the jump
            // under way drop (C15, C101).
            .on_scroll_wheel(cx.listener(|r, _, _, _| {
                r.restore = None;
                r.goal = None;
            }))
            .size_full()
            .child(window_mouse)
            // Only the blocks in view are built (C99); without a document,
            // the welcome page (C108).
            .when(self.welcome, |d| d.child(self.welcome_page(window)))
            .when(!self.welcome, |d| {
                d.child(
                    gpui::list(self.scroll.list.clone(), move |ix, window, cx| {
                        reader.update(cx, |r, cx| r.render_block(ix, window, cx))
                    })
                    .size_full(),
                )
            });
        div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::toggle_toc))
            .on_action(cx.listener(Self::open_search))
            // The rounded corners of a floating window (C70).
            .rounded_tl(round.top_left)
            .rounded_tr(round.top_right)
            .rounded_bl(round.bottom_left)
            .rounded_br(round.bottom_right)
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::top))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(Self::toggle_reading))
            .on_action(cx.listener(Self::toggle_front_matter))
            .on_action(cx.listener(Self::toggle_status))
            .on_action(cx.listener(Self::toggle_help))
            .on_action(cx.listener(Self::invert_theme))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::table_left))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(Self::table_right))
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::forward))
            // The mouse “back” and “forward” buttons (C77).
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Back),
                cx.listener(|r, _, window, cx| r.step(Step::Back, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Forward),
                cx.listener(|r, _, window, cx| r.step(Step::Forward, window, cx)),
            )
            .on_action(cx.listener(Self::bottom))
            .on_key_down(cx.listener(Self::key_down))
            .on_drop(cx.listener(|r, paths: &gpui::ExternalPaths, window, cx| {
                r.drop_files(paths.paths().to_vec(), window, cx)
            }))
            .bg(rgb(look.palette.background))
            .font_family(look.body.clone())
            .text_size(px(look.body_size))
            .line_height(relative(look.line_height))
            .child(page)
            .child(link_cursor(
                cx.entity(),
                #[cfg(test)]
                self.cursor.clone(),
            ))
            .children(self.link_label(window))
            .when(self.toc, |d| d.child(self.toc_panel(look, cx)))
            .when_some(self.search.as_ref(), |d, s| d.child(Self::search_bar(s, look)))
            .when(self.status, |d| d.child(self.status_bar(round, cx)))
            .when(self.help, |d| d.child(self.help_panel(cx)))
            .children(self.position_bar())
            // Where a floating window ends (C88): a layer on top,
            // with no hold on the mouse, which shifts neither the page nor the edges.
            .child(
                div()
                    .debug_selector(|| "frame-border".into())
                    .absolute()
                    .inset_0()
                    .rounded_tl(round.top_left)
                    .rounded_tr(round.top_right)
                    .rounded_bl(round.bottom_left)
                    .rounded_br(round.bottom_right)
                    .border_color(rgb(look.palette.rule))
                    .when(edges.top, |d| d.border_t_1())
                    .when(edges.right, |d| d.border_r_1())
                    .when(edges.bottom, |d| d.border_b_1())
                    .when(edges.left, |d| d.border_l_1()),
            )
            .when_some(self.notice.clone(), |d, message| {
                let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
                d.child(notice(message, &self.base).bottom(px(bottom + 16.)))
            })
            .when_some(self.pending_zoom, |d, zoom| {
                // The page only: neither the table nor the bar.
                let left = if self.toc { TOC_WIDTH } else { 0. };
                let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
                d.child(zoom_veil(zoom, &self.base).left(px(left)).bottom(px(bottom)))
            })
            .when_some(self.place_shown, |d, (k, n)| {
                // Over the page, like the zoom, without its veil (C147).
                let left = if self.toc { TOC_WIDTH } else { 0. };
                let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
                d.child(
                    div()
                        .debug_selector(|| "position-veil".into())
                        .absolute()
                        .top_0()
                        .right_0()
                        .left(px(left))
                        .bottom(px(bottom))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(round_label(place_text(k, n), &self.base).debug_selector(|| "position-label".into())),
                )
            })
            .children(handles)
    }
}

/// The banner of a message, centred at the bottom of the page (C109).
fn notice(message: String, look: &Look) -> gpui::Div {
    let p = look.palette;
    div().absolute().left_0().right_0().flex().justify_center().child(
        div()
            .debug_selector(|| "notice".into())
            .max_w(px(720.))
            .px(px(16.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(rgb(p.code_background))
            .border_1()
            .border_color(rgb(p.rule))
            .text_color(rgb(p.ink))
            .text_size(px(look.status_size))
            .child(message),
    )
}

/// A block that only scrolls horizontally does not take the vertical
/// wheel: gpui would turn it into horizontal scrolling of the block; it
/// stays with the page (C72). Touchpad and Shift+wheel always scroll the block.
fn own_axis<E: gpui::Styled>(mut e: E) -> E {
    e.style().restrict_scroll_to_axis = Some(true);
    e
}

/// An id drawn from the content, so that the state of an element (its scrolling)
/// follows it from one reload to the next (C50); two identical contents
/// receive two distinct ids, in order.
fn stable_id<'s>(seen: &mut HashMap<u64, usize>, parts: impl IntoIterator<Item = &'s str>) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.into_iter().for_each(|p| p.hash(&mut h));
    let key = h.finish();
    let n = seen.entry(key).or_insert(0);
    *n += 1;
    (key as usize).wrapping_add(*n)
}

/// The wait after a change signal, which merges a burst (write
/// then rename) into one reread; counted within the 300 ms of C14.
pub(crate) const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(50);

/// The date and size of a file: if either changes, it is another
/// file, whatever the time (`cp -p`, `rsync -a`).
type Stamp = (std::time::SystemTime, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The original size of an image, as gpui draws it: an image
/// format known by its header, otherwise an SVG at its declared size (C74).
fn natural_size(path: &Path) -> Option<gpui::Size<f32>> {
    if let Ok((w, h)) = image::image_dimensions(path) {
        return Some(size(w as f32, h as f32));
    }
    let bytes = std::fs::read(path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    Some(size(tree.size().width(), tree.size().height()))
}

/// The local images of `doc`, at any nesting level.
fn image_paths(doc: &Document, dir: &Path) -> Vec<PathBuf> {
    doc.flat()
        .into_iter()
        .filter_map(|b| match b {
            // The dark source too: it is reread on reload (C53, C73).
            Block::Image { src, dark, .. } => Some(
                std::iter::once(src)
                    .chain(dark)
                    .filter_map(|s| resolve(s, dir).loadable().map(Path::to_path_buf))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The images of `doc` whose date or size has changed since `stamps`,
/// which records the new ones (C53).
fn changed_images(doc: &Document, dir: &Path, stamps: &mut HashMap<PathBuf, Stamp>) -> Vec<PathBuf> {
    image_paths(doc, dir)
        .into_iter()
        .filter(|path| {
            let Some(now) = stamp(path) else { return false };
            stamps.insert(path.clone(), now).is_some_and(|before| before != now)
        })
        .collect()
}

/// A Markdown file, by its extension (C75).
pub(crate) fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["md", "markdown", "mdown", "mkd"].iter().any(|m| e.eq_ignore_ascii_case(m)))
}

/// The first Markdown file of `paths` (by its extension), read and
/// parsed (C75); otherwise, why nothing is opened.
fn dropped(paths: &[PathBuf]) -> Result<(PathBuf, Document), String> {
    let Some(path) = paths.iter().find(|p| is_markdown(p)) else {
        return Err(maud_doc::tr!(
            "aucun fichier Markdown parmi les {} déposés ; document affiché gardé",
            "none of the {} dropped files is Markdown; current document kept",
            paths.len()
        ));
    };
    let doc =
        load_doc(path).map_err(|e| maud_doc::tr!("{e} ; document affiché gardé", "{e}; current document kept"))?;
    Ok((path.clone(), doc))
}

/// Sets the language the configuration asks for, otherwise that of the
/// environment (C115, C117). In tests, for the test's thread only (C119),
/// without looking at the machine's environment.
pub(crate) fn apply_language(config: &config::Config) {
    let lang = config.resolve(config::env_lang());
    #[cfg(not(test))]
    maud_doc::lang::set(lang);
    #[cfg(test)]
    maud_doc::lang::set_local(Some(lang));
}

/// What a failure to watch the configuration says: nothing for a
/// missing folder, nothing to follow; the rest (inotify limit, permissions) (C47).
fn config_watch_failure(path: &Path, e: &dyn std::fmt::Display) -> Option<String> {
    path.parent()
        .is_some_and(Path::is_dir)
        .then(|| maud_doc::tr!("surveillance de {} impossible : {e}", "cannot watch {}: {e}", path.display()))
}

/// Rereads `path`, and says which one (C114).
fn load_at(path: &Path) -> (PathBuf, Result<Document, String>) {
    (path.to_path_buf(), load_doc(path))
}

/// The document at `path`, read and parsed.
fn load_doc(path: &Path) -> Result<Document, String> {
    read_doc(path).map_err(|u| u.message)
}

/// Why a document did not open: what to say, and whether it is no text at
/// all, which no later attempt will change (C152).
struct Unread {
    message: String,
    not_text: bool,
}

impl From<String> for Unread {
    fn from(message: String) -> Self {
        Unread { message, not_text: false }
    }
}

fn read_doc(path: &Path) -> Result<Document, Unread> {
    std::fs::read_to_string(path).map(|s| crate::vault::parse_at(path, &s)).map_err(|e| Unread {
        not_text: e.kind() == std::io::ErrorKind::InvalidData,
        message: maud_doc::tr!("{} : {e}", "{}: {e}", path.display()),
    })
}

/// The projection of the block tree into elements; each drawn leaf
/// leaves its layout, stored at its number.
struct Paint<'a> {
    /// The text width of a table cell being painted: its lines
    /// only break there at spaces (C95).
    wrap_at: Option<f32>,
    /// The alignment of the text being built: that of its cell, or of its HTML
    /// (C184, C189).
    align: Align,
    doc: &'a Document,
    /// The width a table can take before scrolling (C90).
    available: f32,
    dir: &'a std::path::Path,
    /// The text zoom, which the images follow (C74).
    zoom: f32,
    natural: &'a std::cell::RefCell<HashMap<PathBuf, Option<gpui::Size<f32>>>>,
    /// The front matter is shown (C80).
    front_matter: bool,
    /// The view, which the button of a code block calls, and the block just
    /// copied (C89).
    reader: gpui::WeakEntity<Reader>,
    copied: Option<LeafId>,
    /// The image just copied (C137).
    copied_image: Option<ImageKey>,
    /// The image designated by a click (C142).
    designated: Option<ImageKey>,
    /// The top-level block being built, and the images met in it so far:
    /// together they tell an image's button from another's, same source
    /// included (C137).
    top: usize,
    images_met: usize,
    selection: &'a Selection,
    look: &'a Look,
    layouts: &'a mut Vec<Option<Laid>>,
    /// Per leaf, the ready formulas replaced on display (C57): mouse
    /// positions are mapped back to the model through them.
    splices: &'a mut Vec<Vec<Splice>>,
    /// Per leaf, the search matches, and whether each is the current one.
    found: &'a HashMap<LeafId, Vec<(std::ops::Range<usize>, bool)>>,
    #[cfg(test)]
    drawn: &'a mut Vec<Option<Vec<TextRun>>>,
    #[cfg(test)]
    fades: &'a mut Vec<(bool, bool)>,
    table_scrolls: &'a std::cell::RefCell<HashMap<usize, ScrollHandle>>,
    /// The stable ids of the stateful blocks (C50), computed per document.
    ids: &'a HashMap<(&'static str, LeafId), usize>,
    pictures: &'a Pictures,
    looks: Looks,
    /// The screen scale: the pictures are rasterised at it (C52).
    scale: f32,
    /// The computed pictures of this frame of the window, by key.
    used: &'a mut HashMap<u64, Job>,
    /// Measures the natural width of table cells (C54) and of the
    /// spaces reserved for formulas (C57).
    text_system: std::sync::Arc<gpui::WindowTextSystem>,
    /// The placeholder characters and their width, from widest to
    /// narrowest, measured once per frame.
    glyphs: HashMap<u32, Vec<(char, f32)>>,
    /// The text size of the current block and its relative line height: a
    /// heading or a footnote do not have those of the body (C57).
    size: f32,
    line: f32,
    /// Where the inline formulas were painted, so that the tests see it.
    #[cfg(test)]
    painted: std::rc::Rc<std::cell::RefCell<Vec<(LeafId, Bounds<Pixels>)>>>,
    #[cfg(test)]
    marked: Marked,
}

/// The marks painted by Maud, by leaf, one per row (C193).
#[cfg(test)]
type Marked = std::rc::Rc<std::cell::RefCell<Vec<(LeafId, laid::Kind, Bounds<Pixels>)>>>;

impl Paint<'_> {
    /// The stable id of a stateful block (C50); a block unknown to the per-document
    /// computation (there should be none) takes the one of its content.
    fn id(&self, kind: &'static str, leaf: LeafId) -> usize {
        self.ids
            .get(&(kind, leaf))
            .copied()
            .unwrap_or_else(|| stable_id(&mut HashMap::new(), [kind, self.doc.text(leaf).content.as_str()]))
    }

    /// A block rendered as a picture (diagram, formula): its source meanwhile,
    /// the source and the error if it fails, the picture at its size otherwise.
    fn picture(&mut self, leaf: LeafId, job: Job, kind: &'static str, failed: &str) -> AnyElement {
        let id = self.id(kind, leaf);
        let key = job.key(&self.looks, self.scale);
        self.used.insert(key, job);
        match self.pictures.get(key) {
            // At its size: wider than the column, it scrolls like
            // a wide table (C52); shrunk, its text would be unreadable.
            // Centred by automatic margins, which vanish when
            // it overflows (a `justify_center` would clip it on the left).
            Some(Entry::Ready { image, width, height, .. }) => own_axis(div())
                .id((kind, id))
                .overflow_x_scroll()
                .flex()
                .child(
                    div()
                        .debug_selector(move || kind.into())
                        .flex_none()
                        .mx_auto()
                        .w(px(*width))
                        .h(px(*height))
                        .child(img(image.clone()).size_full()),
                )
                .into_any_element(),
            // Invalid: the source, then what the engine says about it (C17, C20).
            Some(Entry::Failed(e)) => {
                let muted = self.look.palette.muted;
                let message = maud_doc::tr!("{failed} : {e}", "{failed}: {e}");
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(self.code_block(leaf, false))
                    .child(div().text_color(rgb(muted)).text_size(px(self.look.body_size * 0.875)).child(message))
                    .into_any_element()
            }
            // In progress: the source, replaced when the picture is ready (C51).
            _ => self.code_block(leaf, false),
        }
    }

    /// A code block: its source, numbers apart, without line wrapping.
    /// `copy`: the “Copy” button (C89), on code blocks only — not
    /// on the source of a pending diagram or formula.
    fn code_block(&mut self, leaf: LeafId, copy: bool) -> AnyElement {
        // The numbers live outside the leaf: the drawn text
        // stays the source, byte for byte (C10, C43).
        let look = self.look;
        let numbers = look.line_numbers.then(|| {
            div()
                .flex_none()
                .text_right()
                .text_color(rgb(look.palette.muted))
                .child(line_numbers(&self.doc.text(leaf).content))
        });
        // Never any line wrapping: the line scrolls (C42). In `flex`,
        // the text keeps its own width; shrunk to that of the block, it
        // would leave nothing to scroll.
        let code = own_axis(div())
            .id(("code", self.id("code", leaf)))
            .flex()
            .flex_1()
            .overflow_x_scroll()
            .whitespace_nowrap()
            .child(self.text_in(leaf, FontWeight::NORMAL, look.palette.ink, &look.code));
        // Top right, shown when the block is hovered (C89).
        let copy_button = copy;
        let reader = self.reader.clone();
        let copy = copy_chip(look, "code-block")
            .id(("copy", leaf))
            .debug_selector(move || format!("copy-{leaf}"))
            .on_click(move |_, _, cx| {
                reader.update(cx, |r, cx| r.copy_code(leaf, cx)).ok();
            })
            .child(if self.copied == Some(leaf) { tr("Copié", "Copied") } else { tr("Copier", "Copy") });
        div()
            .group("code-block")
            .relative()
            .flex()
            .gap(px(16.))
            .bg(rgb(look.palette.code_background))
            .rounded_md()
            .px(px(16.))
            .py(px(12.))
            .font_family(look.code.clone())
            .text_size(px(look.code_size))
            .line_height(relative(1.5))
            .children(numbers)
            .child(code)
            .when(copy_button, |d| d.child(copy))
            .into_any_element()
    }

    /// The width of `leaf` on a single line, in the body font.
    fn natural_width(&self, leaf: LeafId, weight: FontWeight, ink: u32) -> f32 {
        let text = self.doc.text(leaf);
        let size = px(self.look.body_size);
        if !text.spans.iter().any(|s| s.style.math) {
            let runs = runs(text, None, weight, ink, &self.look.body, self.look);
            return f32::from(self.text_system.layout_line(&text.content, size, &runs, None).width).ceil();
        }
        let mut plain = String::new();
        let mut runs = Vec::new();
        // A formula counts for what it displays: its ready picture, otherwise
        // its source in monospace (C54, C57).
        let mut formulas = 0.;
        for span in &text.spans {
            let piece = &text.content[span.range.clone()];
            if !span.style.math {
                plain.push_str(piece);
                runs.push(run(piece.len(), &span.style, weight, false, ink, &self.look.body, self.look));
                continue;
            }
            let look = maud_doc::math::Look { ink, size: self.look.body_size };
            let job = Job::Math { tex: maud_doc::math_source(piece).to_string(), display: false, look };
            formulas += match self.pictures.get(job.key(&self.looks, self.scale)) {
                Some(Entry::Ready { width, .. }) => *width,
                _ => {
                    let code = run(
                        piece.len(),
                        &Style { code: true, ..span.style.clone() },
                        weight,
                        false,
                        ink,
                        &self.look.body,
                        self.look,
                    );
                    f32::from(self.text_system.layout_line(piece, size, &[code], None).width)
                }
            };
        }
        let line = self.text_system.layout_line(&plain, size, &runs, None);
        (f32::from(line.width) + formulas).ceil()
    }

    /// The width of the longest word of `leaf`, each word in the font of
    /// its piece (code is wider); a formula does not break
    /// (C90).
    fn longest_word(&self, leaf: LeafId, weight: FontWeight, ink: u32) -> f32 {
        let text = self.doc.text(leaf);
        if text.spans.iter().any(|s| s.style.math) {
            return self.natural_width(leaf, weight, ink);
        }
        let size = px(self.look.body_size);
        let mut longest = 0f32;
        for span in &text.spans {
            for word in text.content[span.range.clone()].split_whitespace() {
                let r = run(word.len(), &span.style, weight, false, ink, &self.look.body, self.look);
                longest = longest.max(f32::from(self.text_system.layout_line(word, size, &[r], None).width));
            }
        }
        longest.ceil()
    }

    /// gpui also breaks before punctuation (`msg` | `)`): lines
    /// are broken here, at spaces only, turned into line breaks
    /// (same length: positions do not move). Measured with the same
    /// shaping as gpui; a word wider than everything is left to gpui
    /// (C95).
    fn wrap_at_spaces(&self, mut shown: String, runs: &[TextRun], width: f32) -> String {
        let line = self.text_system.layout_line(&shown, px(self.look.body_size), runs, None);
        let x = |i: usize| f32::from(line.x_for_index(i));
        let mut breaks = Vec::new();
        let (mut start, mut space) = (0, None);
        let mut i = 0;
        while i < shown.len() {
            if shown.as_bytes()[i] == b' ' {
                space = Some(i);
                i += 1;
                continue;
            }
            // A word: from i to the next space.
            let end = shown[i..].find(' ').map_or(shown.len(), |n| i + n);
            if let Some(s) = space.filter(|&s| s >= start && x(end) - x(start) > width) {
                breaks.push(s);
                start = s + 1;
            }
            i = end;
        }
        for b in breaks {
            shown.replace_range(b..b + 1, "\n");
        }
        shown
    }

    fn text(&mut self, leaf: LeafId, weight: FontWeight, ink: u32) -> AnyElement {
        let family = self.look.body.clone();
        self.text_in(leaf, weight, ink, &family)
    }

    /// The text of a leaf. A ready inline formula leaves a reserved space
    /// in it, on which its picture is painted; pending or failed, it
    /// shows its source, in monospace (C20, C57).
    fn text_in(&mut self, leaf: LeafId, weight: FontWeight, ink: u32, family: &SharedString) -> AnyElement {
        let text = self.doc.text(leaf);
        let selected = self.selection.range_in(leaf, text.content.len());
        let mut shown = String::new();
        let mut runs = Vec::new();
        let mut splices = Vec::new();
        let mut formulas = Vec::new();
        let pieces = highlight(text, selected);
        let mut i = 0;
        while i < pieces.len() {
            let (piece, on) = &pieces[i];
            if !piece.style.math {
                // The matches of a search, under the selection (C61).
                for (range, found) in cut(piece.range.clone(), self.found.get(&leaf).map_or(&[][..], Vec::as_slice)) {
                    shown.push_str(&text.content[range.clone()]);
                    let mut r = run(range.len(), &piece.style, weight, *on, ink, family, self.look);
                    if let (false, Some(current)) = (*on, found) {
                        let p = self.look.palette;
                        r.background_color = Some(rgb(if current { p.current } else { p.found }).into());
                        if self.look.reading {
                            r.color = rgb(p.ink).into();
                        }
                    }
                    runs.push(r);
                }
                i += 1;
                continue;
            }
            // A formula is a whole, even when cut by the selection.
            let span = text.spans.iter().find(|s| s.range.contains(&piece.range.start)).expect("range of the formula");
            let mut on = false;
            while i < pieces.len() && span.range.contains(&pieces[i].0.range.start) {
                on |= pieces[i].1;
                i += 1;
            }
            let source = &text.content[span.range.clone()];
            let look = maud_doc::math::Look { ink, size: self.size };
            let job = Job::Math { tex: maud_doc::math_source(source).to_string(), display: false, look };
            let key = job.key(&self.looks, self.scale);
            self.used.insert(key, job);
            match self.pictures.get(key) {
                Some(Entry::Ready { image, width, height, baseline }) => {
                    let (image, width, height, baseline) = (image.clone(), *width, *height, *baseline);
                    let (spacer, room, lead) = self.spacer(width);
                    let start = shown.len();
                    shown.push_str(&spacer);
                    splices.push(Splice { model: span.range.clone(), display: start..shown.len() });
                    runs.push(TextRun {
                        len: spacer.len(),
                        font: font(self.look.body.clone()),
                        color: gpui::transparent_black(),
                        background_color: on.then(|| rgb(self.look.palette.selection).into()),
                        underline: None,
                        strikethrough: None,
                    });
                    formulas.push(Formula { at: start, room, lead, image, width, height, baseline });
                }
                _ => {
                    shown.push_str(source);
                    let style = Style { code: true, ..span.style.clone() };
                    runs.push(run(source.len(), &style, weight, on, ink, family, self.look));
                }
            }
        }
        if let (Some(width), true) = (self.wrap_at, formulas.is_empty()) {
            shown = self.wrap_at_spaces(shown, &runs, width);
        }
        // gpui would paint them out of place (C193).
        let marks = if is_aligned(self.align) { take_marks(&mut runs) } else { Vec::new() };
        #[cfg(test)]
        {
            self.drawn[leaf] = Some(runs.clone());
        }
        self.splices[leaf] = splices;
        let styled = StyledText::new(shown).with_runs(runs);
        let layout = Laid::new(styled.layout().clone(), self.align);
        self.layouts[leaf] = Some(layout.clone());
        if formulas.is_empty() && marks.is_empty() {
            return styled.into_any_element();
        }
        let under = layout.clone();
        let line = self.line_for(&formulas);
        #[cfg(test)]
        let (painted, marked) = (self.painted.clone(), self.marked.clone());
        div()
            .relative()
            .when_some(line, |d, h| d.line_height(px(h)))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let _places = under.paint_marks(&marks, window);
                        #[cfg(test)]
                        marked.borrow_mut().extend(_places.into_iter().map(|(kind, b)| (leaf, kind, b)));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(styled)
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        for f in &formulas {
                            let Some(bounds) = formula_bounds(&layout, f) else { continue };
                            #[cfg(test)]
                            painted.borrow_mut().push((leaf, bounds));
                            window.paint_image(bounds, Default::default(), f.image.clone(), 0, false).ok();
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }

    /// `paint` with the size and line height of a block that are not those
    /// of the body (heading, footnote), then its own restored.
    fn sized<T>(&mut self, size: f32, line: f32, paint: impl FnOnce(&mut Self) -> T) -> T {
        let saved = (self.size, self.line);
        (self.size, self.line) = (size, line);
        let out = paint(self);
        (self.size, self.line) = saved;
        out
    }

    /// The line height the leaf needs so that its ready formulas do not
    /// spill onto the neighbouring lines (C57), if it exceeds its own.
    fn line_for(&self, formulas: &[Formula]) -> Option<f32> {
        let id = self.text_system.resolve_font(&font(self.look.body.clone()));
        let size = px(self.size);
        let (ascent, descent) =
            (f32::from(self.text_system.ascent(id, size)), f32::from(self.text_system.descent(id, size)));
        // gpui centres the text in its line: the baseline is
        // `(ascent - descent) / 2` below the middle.
        let k = (ascent - descent) / 2.;
        let need = formulas.iter().map(|f| 2. * (f.baseline - k).max(f.height - f.baseline + k)).fold(0., f32::max);
        (need > self.line * self.size).then_some(need.ceil())
    }

    /// A reserved space of about `width` px: word characters (gpui never
    /// breaks a line between two), rendered transparent. Also returns its
    /// measured width, and that of its first character.
    fn spacer(&mut self, width: f32) -> (String, f32, f32) {
        let size = px(self.size);
        let body = self.look.body.clone();
        let runs = |len| {
            vec![TextRun {
                len,
                font: font(body.clone()),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }]
        };
        let text_system = self.text_system.clone();
        let glyphs = self.glyphs.entry(self.size.to_bits()).or_insert_with(|| {
            let mut glyphs: Vec<(char, f32)> = "0mwMWnoaeilj.,'"
                .chars()
                .map(|c| (c, f32::from(text_system.layout_line(&c.to_string(), size, &runs(c.len_utf8()), None).width)))
                .filter(|(_, w)| *w > 0.)
                .collect();
            glyphs.sort_by(|a, b| b.1.total_cmp(&a.1));
            glyphs
        });
        let g = glyphs.clone();
        let Some(&(wide, wide_w)) = g.first() else { return (String::new(), 0., 0.) };
        // Wide ones until less than two wide ones from the goal, then the complement
        // of at most three characters that covers the rest as tightly as possible: never
        // narrower than the picture, which would spill onto the neighbouring text.
        let mut out = String::new();
        let mut left = width;
        while left >= 2. * wide_w {
            out.push(wide);
            left -= wide_w;
        }
        let mut best: Option<(f32, String)> = None;
        let mut offer = |excess: f32, chars: &[char]| {
            if excess >= -0.01 && best.as_ref().is_none_or(|(e, _)| excess < *e) {
                best = Some((excess, chars.iter().collect()));
            }
        };
        for a in 0..g.len() {
            offer(g[a].1 - left, &[g[a].0]);
            for b in a..g.len() {
                offer(g[a].1 + g[b].1 - left, &[g[a].0, g[b].0]);
                for c in b..g.len() {
                    offer(g[a].1 + g[b].1 + g[c].1 - left, &[g[a].0, g[b].0, g[c].0]);
                }
            }
        }
        // Two wide ones always cover the rest, which is shorter than two wide ones.
        out.push_str(&best.map_or_else(|| [wide, wide].iter().collect(), |(_, chars)| chars));
        let room = f32::from(self.text_system.layout_line(&out, size, &runs(out.len()), None).width);
        let first = out.chars().next().expect("at least one character");
        let lead = g.iter().find(|(c, _)| *c == first).map_or(0., |(_, w)| *w);
        (out, room, lead)
    }

    fn blocks(&mut self, blocks: &[Block], ink: u32) -> Vec<AnyElement> {
        // Hidden, the front matter does not even take its place (C80).
        let shown = |b: &&Block| self.front_matter || !matches!(b, Block::FrontMatter(_));
        blocks.iter().filter(shown).collect::<Vec<_>>().into_iter().map(|b| self.block(b, ink)).collect()
    }

    fn column(&mut self, blocks: &[Block], ink: u32, gap: f32) -> gpui::Div {
        div().flex().flex_col().gap(px(gap)).children(self.blocks(blocks, ink))
    }

    /// The text of a paragraph or a heading, centred if its HTML asks (C184).
    fn placed(&mut self, leaf: LeafId, text: impl FnOnce(&mut Self) -> AnyElement) -> gpui::Div {
        if !self.doc.leaves[leaf].center {
            return div().child(text(self));
        }
        self.align = Align::Center;
        let text = text(self);
        self.align = Align::None;
        div().text_center().child(text)
    }

    fn block(&mut self, b: &Block, ink: u32) -> AnyElement {
        match b {
            Block::Heading { level, leaf, .. } => {
                let scale = [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][usize::from(*level).clamp(1, 6) - 1];
                let size = self.look.body_size * scale;
                let (family, weight) = (self.look.heading.clone(), FontWeight(self.look.heading_weight));
                let text = self.placed(*leaf, |p| p.sized(size, 1.25, |p| p.text_in(*leaf, weight, ink, &family)));
                text.pt(px(size * 0.5)).text_size(px(size)).line_height(relative(1.25)).into_any_element()
            }
            Block::Paragraph(leaf) => self.placed(*leaf, |p| p.text(*leaf, FontWeight::NORMAL, ink)).into_any_element(),
            Block::Mermaid { leaf } => {
                let job = Job::Diagram(self.doc.text(*leaf).content.clone());
                self.picture(*leaf, job, "diagram", tr("Diagramme non rendu", "Diagram not rendered"))
            }
            // Like a diagram: at its size, centred, scrolling (C58).
            Block::Math { leaf } => {
                let tex = maud_doc::math_source(&self.doc.text(*leaf).content).to_string();
                let look = maud_doc::math::Look { ink, size: self.size };
                self.picture(
                    *leaf,
                    Job::Math { tex, display: true, look },
                    "math",
                    tr("Formule non rendue", "Formula not rendered"),
                )
            }
            Block::Code { leaf, .. } => self.code_block(*leaf, true),
            Block::Quote(body) => self
                .column(body, self.look.palette.muted, GAP)
                .border_l_4()
                .border_color(rgb(self.look.palette.rule))
                .pl(px(GAP))
                .into_any_element(),
            Block::Alert { kind, title, body } => {
                let (label, color) = (alert_label(*kind), self.look.palette.alert(*kind));
                let heading = div().text_color(rgb(color)).font_weight(FontWeight::SEMIBOLD);
                let heading = match title {
                    Some(leaf) => heading.child(self.text(*leaf, FontWeight::SEMIBOLD, color)),
                    None => heading.child(label),
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .border_l_4()
                    .border_color(rgb(color))
                    .pl(px(GAP))
                    .child(heading)
                    .children(self.blocks(body, ink))
                    .into_any_element()
            }
            Block::List { start, items } => {
                let mut rows = Vec::with_capacity(items.len());
                for (i, item) in items.iter().enumerate() {
                    let marker = marker(item.task, *start, i);
                    // Without a zero minimum, gpui takes the whole text as minimum (C55).
                    let body = self.column(&item.body, ink, 8.).flex_1().min_w(px(0.));
                    rows.push(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w(px(20.))
                                    .flex_none()
                                    .text_right()
                                    .text_color(rgb(self.look.palette.muted))
                                    .child(marker),
                            )
                            .child(body),
                    );
                }
                div().flex().flex_col().gap(px(4.)).children(rows).into_any_element()
            }
            Block::Table { align, rows } => {
                // Like an HTML table: each column at the natural width
                // of its longest cell, clamped (C54). Equal columns
                // folded the longest ones, and gpui then painted
                // the lines with a measure narrower than the retained height.
                let mut widths = Vec::<f32>::new();
                for row in rows {
                    let weight = if row.header { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                    for (c, leaf) in row.cells.iter().enumerate() {
                        let w = self.natural_width(*leaf, weight, ink) + 2. * 12. + 1.;
                        if c == widths.len() {
                            widths.push(0.);
                        }
                        widths[c] = widths[c].max(w.clamp(80., 360.));
                    }
                }
                // Too wide: like a browser, each column keeps its
                // longest word and the rest is shared (C90). Measured
                // only then: it goes word by word.
                // The 2 px of the outer border count in the room.
                let room = self.available - 2.;
                if widths.iter().sum::<f32>() > room {
                    let mut mins = vec![0f32; widths.len()];
                    for row in rows {
                        let weight = if row.header { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                        for (c, leaf) in row.cells.iter().enumerate() {
                            mins[c] = mins[c].max(self.longest_word(*leaf, weight, ink) + 2. * 12. + 1.);
                        }
                    }
                    widths = share(&mins, &widths, room);
                }
                // Narrow, the table stretches to the column: each column
                // receives its share of the surplus (equal flex_grow).
                let total: f32 = widths.iter().sum();
                let extra = ((room - total) / widths.len().max(1) as f32).max(0.);
                let mut lines = Vec::with_capacity(rows.len());
                for row in rows {
                    let weight = if row.header { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                    let mut cells = Vec::with_capacity(row.cells.len());
                    for (c, leaf) in row.cells.iter().enumerate() {
                        // The basis is the width; narrow, the table stretches
                        // to the column while keeping its proportions.
                        let cell = div()
                            .flex_basis(px(widths[c]))
                            .flex_grow()
                            .flex_shrink_0()
                            // Otherwise gpui takes the whole text as minimum.
                            .min_w(px(0.))
                            .px(px(12.))
                            .py(px(6.))
                            .when(c > 0, |d| d.border_l_1().border_color(rgb(self.look.palette.rule)));
                        // Its lines only break at spaces (C95).
                        self.wrap_at = Some(widths[c] + extra - 2. * 12. - if c > 0 { 1. } else { 0. } - 0.5);
                        self.align = align.get(c).copied().unwrap_or(Align::None);
                        let cell = match self.align {
                            Align::Center => cell.text_center(),
                            Align::Right => cell.text_right(),
                            Align::None | Align::Left => cell,
                        };
                        cells.push(cell.child(self.text(*leaf, weight, ink)));
                        (self.wrap_at, self.align) = (None, Align::None);
                    }
                    lines.push(
                        div()
                            .flex()
                            .border_b_1()
                            .border_color(rgb(self.look.palette.rule))
                            .when(row.header, |d| d.bg(rgb(self.look.palette.header_background)))
                            .children(cells),
                    );
                }
                let id = rows.iter().flat_map(|r| &r.cells).next().map_or(0, |&c| self.id("table", c));
                let scroll = self.table_scrolls.borrow_mut().entry(id).or_default().clone();
                // What remains to be seen on each side (C91).
                let (offset, max) = (-f32::from(scroll.offset().x), f32::from(scroll.max_offset().width));
                let (left, right) = (offset > 0.5, offset < max - 0.5);
                #[cfg(test)]
                self.fades.push((left, right));
                let background = self.look.palette.background;
                let fade = |to_right: bool| {
                    let solid: gpui::Hsla = rgb(background).into();
                    let clear = gpui::Hsla { a: 0., ..solid };
                    let (from, to) = if to_right { (clear, solid) } else { (solid, clear) };
                    div().absolute().top_0().bottom_0().w(px(32.)).bg(gpui::linear_gradient(
                        90.,
                        gpui::linear_color_stop(from, 0.),
                        gpui::linear_color_stop(to, 1.),
                    ))
                };
                let table = own_axis(div())
                    .id(("table", id))
                    // In `flex`, like the code block: otherwise nothing scrolls (C42).
                    .flex()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    // Narrow, it keeps the width of the column; wide, the sum
                    // of its columns, set: its natural width would count
                    // each cell on one line (C54).
                    .child(
                        div()
                            .flex_none()
                            .w(px(widths.iter().sum::<f32>() + 2.))
                            .min_w_full()
                            .flex()
                            .flex_col()
                            .border_1()
                            .border_b_0()
                            .border_color(rgb(self.look.palette.rule))
                            .children(lines),
                    );
                div()
                    .relative()
                    .child(table)
                    .when(left, |d| d.child(fade(false).left_0()))
                    .when(right, |d| d.child(fade(true).right_0()))
                    .into_any_element()
            }
            Block::Rule => div().h(px(1.)).my(px(8.)).bg(rgb(self.look.palette.rule)).into_any_element(),
            Block::Image { src, alt, dark, width, height, center } => {
                // In the dark theme, the dark source if the HTML gives one (C73).
                let src = match dark {
                    Some(d) if self.look.palette.dark => d,
                    _ => src,
                };
                let alt_box = {
                    let (alt, muted, italics) = (alt.clone(), self.look.palette.muted, !self.look.reading);
                    move || alt_text(&alt, muted, italics).into_any_element()
                };
                // Neither remote, nor device, nor huge file: C39.
                let resolved = resolve(src, self.dir);
                let loadable = resolved.loadable();
                let image = match loadable {
                    Some(path) => img(path.to_path_buf())
                        // The requested width, otherwise the height, otherwise the original
                        // one, at the text zoom (C74); the other follows the
                        // proportions.
                        .map(|i| {
                            let z = self.zoom;
                            match (width, height) {
                                (Some(w), _) => i.w(px(w * z)),
                                (None, Some(h)) => i.h(px(h * z)),
                                (None, None) => match *self
                                    .natural
                                    .borrow_mut()
                                    .entry(path.to_path_buf())
                                    .or_insert_with(|| natural_size(path))
                                {
                                    Some(n) => i.w(px(n.width * z)),
                                    None => i,
                                },
                            }
                        })
                        .debug_selector({
                            let src = src.clone();
                            move || format!("image:{src}")
                        })
                        .max_w_full()
                        .object_fit(ObjectFit::ScaleDown)
                        .with_fallback(alt_box)
                        .into_any_element(),
                    None => alt_box(),
                };
                // Top right, shown when the image is hovered: not on an image
                // C39 refuses without its being remote, which is not shown (C137).
                let key = (self.top, self.images_met);
                self.images_met += 1;
                let remote = matches!(resolved, maud_doc::ImageSrc::Remote(_));
                let copy = (remote || loadable.is_some()).then(|| {
                    let (reader, shown) = (self.reader.clone(), src.clone());
                    copy_chip(&self.look, "image-block")
                        .id(("copy-image", key.0 << 16 | key.1))
                        .debug_selector(move || format!("copy-image:{}.{}", key.0, key.1))
                        .on_click(move |_, _, cx| {
                            reader.update(cx, |r, cx| r.copy_image(key, shown.clone(), cx)).ok();
                        })
                        .child(copy_label(self.copied_image == Some(key), remote))
                });
                // A click designates the image, for Ctrl+C; a discreet outline
                // says so, a layer that does not move the page (C142).
                let designated = (self.designated == Some(key)).then(|| {
                    div()
                        .debug_selector(move || format!("designated:{}.{}", key.0, key.1))
                        .absolute()
                        .inset_0()
                        .rounded(px(4.))
                        .border_2()
                        .border_color(rgb(self.look.palette.link))
                });
                let designates = copy.is_some().then(|| {
                    let (reader, shown) = (self.reader.clone(), src.clone());
                    move |_: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                        cx.stop_propagation();
                        reader.update(cx, |r, cx| r.designate(key, shown.clone(), window, cx)).ok();
                    }
                });
                // The button sits on the image's corner: the frame takes the
                // image's width, not the column's.
                let framed = div()
                    .debug_selector(move || format!("image-frame:{}.{}", key.0, key.1))
                    .group("image-block")
                    .relative()
                    .max_w_full()
                    .when_some(designates, |d, f| d.on_mouse_down(MouseButton::Left, f))
                    .child(image)
                    .children(designated)
                    .children(copy);
                div().flex().when(*center, |d| d.justify_center()).child(framed).into_any_element()
            }
            // Small and grey, colour to be revisited (C80).
            Block::FrontMatter(inner) => {
                let (size, muted) = (self.look.body_size * 0.875, self.look.palette.muted);
                let inner = self.sized(size, self.line, |s| s.block(inner, muted));
                div().debug_selector(|| "front-matter".into()).text_size(px(size)).child(inner).into_any_element()
            }
            Block::Footnote { number, body, .. } => {
                let p = self.look.palette;
                div()
                    .flex()
                    .gap(px(8.))
                    .text_size(px(self.look.body_size * 0.875))
                    .when(*number == 1, |d| d.mt(px(GAP)).pt(px(GAP)).border_t_1().border_color(rgb(p.rule)))
                    .child(
                        div()
                            .min_w(px(20.))
                            .flex_none()
                            .text_right()
                            .text_color(rgb(p.muted))
                            .child(format!("{number}.")),
                    )
                    .child(
                        self.sized(self.look.body_size * 0.875, self.line, |s| s.column(body, p.muted, 8.))
                            .flex_1()
                            .min_w(px(0.)),
                    )
                    .into_any_element()
            }
        }
    }
}

/// During a zoom burst: a grey veil over the page, and the zoom aimed at
/// in the centre, in a round label (C85).
fn zoom_veil(zoom: i32, base: &Look) -> gpui::Div {
    let p = base.palette;
    div()
        .debug_selector(|| "zoom-veil".into())
        .absolute()
        .top_0()
        .right_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba((p.muted << 8) | 0x40))
        .child(round_label(maud_doc::tr!("{} %", "{}%", zoom * 10), base).debug_selector(|| "zoom-label".into()))
}

/// The displayed document's place in the history: “2/3” (C147).
fn place_text(k: usize, n: usize) -> String {
    format!("{k}/{n}")
}

/// A short text in the centre of the page, in a round label: the zoom (C85),
/// the position in the history (C147).
fn round_label(text: String, base: &Look) -> gpui::Div {
    let p = base.palette;
    div()
        .px(px(20.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(rgb(p.code_background))
        .border_1()
        .border_color(rgb(p.rule))
        .text_color(rgb(p.ink))
        .text_size(px(base.body_size * 1.5))
        .child(text)
}

/// The “Copy” chip of a block, top right, shown when the `group` block is
/// hovered (C89, C137). Its click copies; it does not start a selection in
/// the page (C141).
fn copy_chip(look: &Look, group: &'static str) -> gpui::Div {
    div()
        .absolute()
        .top(px(6.))
        .right(px(6.))
        .px(px(8.))
        .py(px(2.))
        .rounded(px(6.))
        .border_1()
        .border_color(rgb(look.palette.rule))
        .bg(rgb(look.palette.background))
        .text_color(rgb(look.palette.muted))
        .font_family(look.body.clone())
        .text_size(px(look.body_size * 0.75))
        .cursor_pointer()
        .opacity(0.)
        .group_hover(group, |s| s.opacity(1.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// An image, by its top-level block and its rank among that block's images
/// (C137).
type ImageKey = (usize, usize);

/// The label of an image's button: “Copy”, then “Copied”, or “Address
/// copied” for a remote image (C137, C139).
fn copy_label(copied: bool, remote: bool) -> &'static str {
    match (copied, remote) {
        (false, _) => tr("Copier", "Copy"),
        (true, false) => tr("Copié", "Copied"),
        (true, true) => tr("Adresse copiée", "Address copied"),
    }
}

/// What is displayed in place of a remote or missing image; in italics, except
/// in the reading mode (C169).
fn alt_text(alt: &str, muted: u32, italics: bool) -> gpui::Div {
    let label = alt_label(alt);
    let id = label.clone();
    div().debug_selector(move || format!("alt:{id}")).text_color(rgb(muted)).when(italics, |d| d.italic()).child(label)
}

/// The cursor is decided at painting, from the position of the mouse over
/// the leaves of this frame: a hand over a link a click would follow,
/// even just after a scroll or a jump (C67). Its area is that of the page,
/// panels aside: there, the mouse says which link it is on (C176, C180). In
/// tests, `seen` records the value passed to gpui.
fn link_cursor(
    reader: gpui::Entity<Reader>,
    #[cfg(test)] seen: std::rc::Rc<std::cell::Cell<CursorStyle>>,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_, hitbox, window, cx| {
            let r = reader.read(cx);
            let url = if r.dragging { None } else { r.link_at(window.mouse_position()) };
            let over = url.as_deref().is_some_and(|url| r.follows(url));
            if r.left_link(url.as_deref().filter(|_| hitbox.is_hovered(window))) {
                let reader = reader.clone();
                cx.defer(move |cx| reader.update(cx, |r, cx| r.leave_link(cx)));
            }
            let style = if over { CursorStyle::PointingHand } else { CursorStyle::Arrow };
            #[cfg(test)]
            seen.set(style);
            if over {
                window.set_cursor_style(style, &hitbox);
            }
            let moved = reader.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    moved.update(cx, |r, cx| match hitbox.is_hovered(window) {
                        true => r.point_at(e.position, window.viewport_size(), cx),
                        false => r.leave_link(cx),
                    });
                }
            });
            window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    reader.update(cx, |r, cx| r.leave_link(cx));
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The column widths of a table too wide for `available`, like
/// an HTML table (C90): each at least `mins`, at most `ideals`; what
/// remains beyond the minimums is shared in proportion to what each
/// column lacks. If the minimums already exceed it, they are the result (the table scrolls).
fn share(mins: &[f32], ideals: &[f32], available: f32) -> Vec<f32> {
    // A word longer than the clamped ideal does not break: the ideal rises.
    let ideals: Vec<f32> = ideals.iter().zip(mins).map(|(i, m)| i.max(*m)).collect();
    let floor: f32 = mins.iter().sum();
    let wanted: f32 = ideals.iter().zip(mins).map(|(i, m)| i - m).sum();
    if floor >= available || wanted <= 0. {
        return mins.to_vec();
    }
    let spare = (available - floor).min(wanted);
    mins.iter().zip(&ideals).map(|(m, i)| m + (i - m) / wanted * spare).collect()
}

/// The palette chosen by the mode and the appearance (C45), inverted by
/// Ctrl+I (C87); that of the reading mode when it is on (C170).
fn shown_palette(
    mode: config::Mode,
    appearance: WindowAppearance,
    inverted: bool,
    reading: bool,
) -> &'static crate::look::Palette {
    crate::look::themed(palette(mode, appearance).dark != inverted, reading)
}

/// The looks of a configuration, resolved together: a toggle of the reading
/// mode repeats no warning (C166).
struct ModeLooks {
    ordinary: Look,
    reading: Look,
}

impl ModeLooks {
    /// The looks of `config`, their warnings written to stderr.
    fn new(config: &Config, fonts: &mut FontPicker, appearance: WindowAppearance) -> Self {
        let (ordinary, mut warnings) = Look::new(config, fonts, appearance);
        let (reading, more) = ordinary.reading(config);
        warnings.extend(more);
        warnings.iter().for_each(|w| eprintln!("{}", maud_doc::tr!("maud : {w}", "maud: {w}")));
        ModeLooks { ordinary, reading }
    }

    fn of(&self, reading: bool) -> &Look {
        if reading { &self.reading } else { &self.ordinary }
    }
}

/// The column of numbers: one per line of the source, from 1 to n.
fn line_numbers(source: &str) -> String {
    let lines = source.split('\n').count();
    (1..=lines).map(|n| n.to_string()).collect::<Vec<_>>().join("\n")
}

fn alt_label(alt: &str) -> String {
    format!("[{}]", if alt.is_empty() { "image" } else { alt })
}

/// The marker of an item: task box, number (`start` + rank) or bullet.
fn marker(task: Option<bool>, start: Option<u64>, i: usize) -> String {
    match (task, start) {
        (Some(true), _) => "☑".to_owned(),
        (Some(false), _) => "☐".to_owned(),
        (None, Some(n)) => format!("{}.", n + i as u64),
        (None, None) => "•".to_owned(),
    }
}

/// What a click opens in the system: http(s) and mailto, scheme read
/// case-insensitively. Nothing else goes out (C38); an internal link is followed in the page.
fn is_external(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|p| url.starts_with(p))
}

/// The default title of an alert, as on GitHub.
fn alert_label(kind: AlertKind) -> &'static str {
    match kind {
        AlertKind::Note => tr("Remarque", "Note"),
        AlertKind::Tip => tr("Astuce", "Tip"),
        AlertKind::Important => tr("Important", "Important"),
        AlertKind::Warning => tr("Attention", "Warning"),
        AlertKind::Caution => tr("Prudence", "Caution"),
    }
}

/// A ready formula, replaced on display by a reserved space: its
/// source in the model, the space in the displayed text (C57).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Splice {
    pub model: std::ops::Range<usize>,
    pub display: std::ops::Range<usize>,
}

/// A position in the displayed text, mapped back to the model: in a reserved
/// space, to the nearest edge of its formula.
pub(crate) fn to_model(splices: &[Splice], at: usize) -> usize {
    let mut shift: isize = 0;
    for s in splices {
        if at < s.display.start {
            break;
        }
        if at < s.display.end {
            let mid = s.display.start + s.display.len() / 2;
            return if at <= mid { s.model.start } else { s.model.end };
        }
        shift = s.model.end as isize - s.display.end as isize;
    }
    (at as isize + shift) as usize
}

/// The inverse of `to_model`: the displayed position of a model byte; a
/// byte inside a replaced formula falls at the start of its reserved space.
fn to_display(splices: &[Splice], at: usize) -> usize {
    let mut shift: isize = 0;
    for s in splices {
        if at < s.model.start {
            break;
        }
        if at < s.model.end {
            return s.display.start;
        }
        shift = s.display.end as isize - s.model.end as isize;
    }
    (at as isize + shift) as usize
}

/// `range` cut at the bounds of the matches `marks` (sorted): each
/// piece says whether it is a match, and if so whether it is the current one.
fn cut(
    range: std::ops::Range<usize>,
    marks: &[(std::ops::Range<usize>, bool)],
) -> Vec<(std::ops::Range<usize>, Option<bool>)> {
    let mut out = Vec::new();
    let mut at = range.start;
    // The marks before `range` are skipped at once: a big code block
    // carries thousands of them, for as many pieces.
    let first = marks.partition_point(|(m, _)| m.end <= range.start);
    for (m, current) in &marks[first..] {
        if m.start >= range.end {
            break;
        }
        let (start, end) = (m.start.max(at), m.end.min(range.end));
        if start >= end {
            continue;
        }
        if at < start {
            out.push((at..start, None));
        }
        out.push((start..end, Some(*current)));
        at = end;
    }
    if at < range.end {
        out.push((at..range.end, None));
    }
    out
}

/// An inline formula to paint on its reserved space.
struct Formula {
    /// The start of the reserved space, in the displayed text.
    at: usize,
    /// The measured width of the reserved space, and that of its first character.
    room: f32,
    lead: f32,
    image: std::sync::Arc<gpui::RenderImage>,
    width: f32,
    height: f32,
    baseline: f32,
}

/// Where to paint `f`: centred on its reserved space, its baseline on that
/// of the text line, computed as gpui paints it (C57).
fn formula_bounds(layout: &Laid, f: &Formula) -> Option<Bounds<Pixels>> {
    // At the start of the space, gpui would return the end of the previous line when
    // the formula moves to the next one: the position is taken one character further.
    let after = layout.position_for_index(f.at + 1)?;
    let at = Point { x: after.x - px(f.lead), y: after.y };
    let line = layout.line_layout_for_index(f.at)?;
    let (ascent, descent) = (line.unwrapped_layout.ascent, line.unwrapped_layout.descent);
    let base = at.y + (layout.line_height() - ascent - descent) / 2. + ascent;
    let origin = Point { x: at.x + px((f.room - f.width) / 2.), y: base - px(f.baseline) };
    Some(Bounds { origin, size: size(px(f.width), px(f.height)) })
}

/// The projection of the ranges of a leaf into `TextRun`s (C46): one per range,
/// cut at the selection; `family` is the block's font (body or heading).
fn runs(
    text: &Text,
    selected: Option<std::ops::Range<usize>>,
    weight: FontWeight,
    ink: u32,
    family: &SharedString,
    look: &Look,
) -> Vec<TextRun> {
    highlight(text, selected)
        .iter()
        .map(|(s, on)| run(s.range.len(), &s.style, weight, *on, ink, family, look))
        .collect()
}

fn run(
    len: usize,
    style: &Style,
    weight: FontWeight,
    selected: bool,
    ink: u32,
    family: &SharedString,
    look: &Look,
) -> TextRun {
    let palette = look.palette;
    let mut f = font(if style.code { look.code.clone() } else { family.clone() });
    if style.code && !look.ligatures {
        f.features = FontFeatures::disable_ligatures();
    }
    // In the reading mode, emphasis is in bold, not in italics (C169).
    let bold = style.strong || (style.emphasis && look.reading);
    f.weight = if bold { FontWeight::BOLD } else { weight };
    if style.emphasis && !look.reading {
        f.style = FontStyle::Italic;
    }
    // In the reading mode, a highlighted text is in ink: the colours of links
    // and tokens only contrast enough with the page (C170).
    let highlighted = look.reading && (selected || style.highlight);
    let ink: Hsla = rgb(match (&style.link, style.token) {
        _ if highlighted => palette.ink,
        (Some(_), _) => palette.link,
        (None, Some(t)) => palette.token(t),
        (None, None) => ink,
    })
    .into();
    let background = if selected {
        Some(rgb(palette.selection).into())
    } else {
        match (style.code, style.highlight) {
            (true, _) => Some(rgb(palette.code_background).into()),
            (false, true) => Some(rgb(palette.mark).into()),
            (false, false) => None,
        }
    };
    TextRun {
        len,
        font: f,
        color: ink,
        background_color: background,
        underline: style.link.as_ref().map(|_| UnderlineStyle { thickness: px(1.), color: None, wavy: false }),
        strikethrough: style.strike.then(|| StrikethroughStyle { thickness: px(1.), color: None }),
    }
}
