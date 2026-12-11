//! La fenêtre : une colonne de texte centrée, rien autour.
//!
//! Polices, tailles et couleurs viennent de l'aspect résolu (`look`), lui-même
//! tiré de la configuration, relue à chaud (C47).

use gpui::{
    AnyElement, App, Application, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, ElementId, FocusHandle,
    FontFeatures, FontStyle, FontWeight, Hsla, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, Render, ScrollHandle, SharedString, StrikethroughStyle,
    StyledText, TextLayout, TextRun, TitlebarOptions, UnderlineStyle, Window, WindowAppearance, WindowBounds,
    WindowOptions, actions, canvas, div, font, img, prelude::*, px, relative, rgb, size,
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
mod nav;
mod page;
mod play;
mod status;
#[cfg(test)]
mod tests;
mod welcome;

#[cfg(test)]
use frame::Frame;
use frame::{borders, corners, opening_size, screen_size, window_decorations};
use page::{Built, Goal, Page, Sheet};

const GAP: f32 = 16.;
/// Marge horizontale de la colonne, de chaque côté.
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
        Up,
        Down,
        PageUp,
        PageDown,
        TableLeft,
        TableRight,
        OpenFile
    ]
);

/// Un document de l'historique, et où on le lisait (C77).
#[derive(Debug, Clone)]
struct Place {
    path: PathBuf,
    mark: Mark,
}

/// Ce qu'on fait d'un document chargé : un nouveau, ouvert sur une ancre, ou
/// un pas dans l'historique (C77).
enum Step {
    New(Option<String>),
    Back,
    Forward,
}

/// Le zoom, en dixièmes de la taille configurée : de 50 % à 300 % (C71).
const ZOOM_MIN: i32 = 5;
/// Le délai qui regroupe les images prêtes en un seul rendu (C96).
const PICTURES_SETTLE: std::time::Duration = std::time::Duration::from_millis(80);
/// Le temps où le bouton d'un bloc de code dit « Copié » (C89).
const COPIED_FOR: std::time::Duration = std::time::Duration::from_millis(1500);
/// Le temps où le bandeau d'un message reste après le dernier (C109).
const NOTICE_FOR: std::time::Duration = std::time::Duration::from_secs(4);
/// Le silence après le dernier pas d'une rafale de zoom (C85).
const ZOOM_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);
const ZOOM_MAX: i32 = 30;
/// Sur un pavé tactile, la molette arrive en pixels : un pas tous les 40 px.
const ZOOM_PIXELS: f32 = 40.;

/// La largeur du panneau de la table des matières.
const TOC_WIDTH: f32 = 280.;

/// Une recherche ouverte : sa requête, ses occurrences, la courante (C61).
#[derive(Default)]
struct Search {
    query: String,
    found: Vec<Found>,
    current: usize,
}

impl Search {
    /// « 2/5 » ; rien tant que la requête est vide.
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
    /// Le texte de chaque feuille tel que dessiné à la dernière image, par
    /// numéro de feuille ; `None` si elle n'a pas été dessinée.
    layouts: Vec<Option<TextLayout>>,
    /// Par feuille, les formules prêtes remplacées à l'affichage (C57) : les
    /// positions de la souris se ramènent au modèle par elles.
    splices: Vec<Vec<Splice>>,
    /// Où les formules inline ont été peintes à la dernière image.
    #[cfg(test)]
    pub(crate) painted: std::rc::Rc<std::cell::RefCell<Vec<(LeafId, Bounds<Pixels>)>>>,
    /// Un glisser parti d'un simple clic est en cours : lui seul déplace la tête.
    dragging: bool,
    /// Le lien sous le dernier appui, ouvert si le clic s'achève sans sélection.
    pressed_link: Option<String>,
    /// Le dossier du document : les images relatives s'y résolvent.
    dir: PathBuf,
    config: Config,
    fonts: FontPicker,
    appearance: WindowAppearance,
    /// L'aspect affiché : celui de la configuration (`base`), agrandi du zoom.
    look: Look,
    base: Look,
    /// Le zoom en dixièmes (10 : la taille configurée), et ce que la molette
    /// en pixels a accumulé vers le pas suivant (C71).
    zoom: i32,
    zoom_pixels: f32,
    /// Les surveillances (configuration, document), tant que la fenêtre vit.
    /// La surveillance du document, puis de la configuration (C14, C47) :
    /// tombée, sa relecture s'arrête.
    doc_watch: Option<Watch>,
    /// Le front matter est montré (C80) : la configuration le décide à
    /// l'ouverture, Ctrl+M ensuite.
    front_matter: bool,
    /// La barre de statut est montrée, ce qu'elle dit du fichier, et ce qui
    /// la redessine pour que la date reste juste (C83).
    status: bool,
    file: Option<status::FileInfo>,
    status_tick: Option<gpui::Task<()>>,
    /// Le zoom visé par une rafale en cours, et ce qui l'appliquera (C85).
    pending_zoom: Option<i32>,
    /// La fiche des gestes est montrée (C86).
    help: bool,
    /// Le bloc de code tout juste copié par son bouton, et ce qui l'oubliera
    /// (C89).
    copied: Option<LeafId>,
    copied_task: Option<gpui::Task<()>>,
    /// Le dernier message dit, le temps de son bandeau (C109).
    notice: Option<String>,
    notice_task: Option<gpui::Task<()>>,
    /// Le thème affiché est l'inverse du thème retenu (C87).
    inverted: bool,
    zoom_task: Option<gpui::Task<()>>,
    /// Son texte, calculé après le dessin : les positions des titres ne sont
    /// connues qu'alors.
    status_text: (String, String),
    /// Le fichier affiché, s'il y en a un, et l'historique (C77).
    path: Option<PathBuf>,
    /// Lancé sans fichier : la page d'accueil, jusqu'au premier ouvert
    /// (C108).
    welcome: bool,
    /// Le logo de l'accueil, rastérisé pour un fond et une échelle (C108).
    logo: Option<(u32, f32, std::sync::Arc<gpui::RenderImage>)>,
    /// Les sélecteurs de fichiers demandés, pour les tests (C108).
    #[cfg(test)]
    prompted: usize,
    back: Vec<Place>,
    forward: Vec<Place>,
    /// L'ancre où ouvrir le document qu'un lien vient de charger (C76).
    anchor: Option<String>,
    config_watch: Option<Watch>,
    /// Le défilement de la page virtualisée.
    scroll: Page,
    /// Ce que l'image en cours partage entre ses blocs, et ce qu'elle a bâti.
    sheet: Option<Sheet>,
    built: Built,
    /// Le numéro du document affiché : changé, la table des hauteurs et le
    /// cache des images repartent (C98, C100).
    doc_gen: usize,
    /// Par bloc de premier niveau, ses feuilles ; par feuille, son bloc (C97).
    block_leaves: Vec<std::ops::Range<LeafId>>,
    leaf_block: Vec<usize>,
    /// Les id stables des blocs à état (C50), calculés par document.
    ids: HashMap<(&'static str, LeafId), usize>,
    /// Les occurrences de la recherche, par feuille, et si c'est la courante.
    found_map: HashMap<LeafId, Vec<(std::ops::Range<usize>, bool)>>,
    /// Les images servies à l'image en cours, et celles gardées depuis le
    /// dernier changement de document ou d'apparence (C98).
    used: HashMap<u64, Job>,
    kept: HashMap<u64, Job>,
    kept_for: Option<(usize, u64)>,
    /// Un saut vers une feuille, réglé après chaque image (C101).
    goal: Option<Goal>,
    /// Ce qu'un grand pas au clavier doit encore parcourir (C102).
    pending_scroll: f32,
    /// Le bloc modifié qu'un rechargement doit montrer (C110).
    follow: Option<usize>,
    /// Le dernier chargement demandé ; un retour plus ancien se perd (C114).
    load_gen: u64,
    /// La génération du document dont les tables dérivées sont tirées (C112).
    derived_for: usize,
    /// Le bloc en haut de la liste à chaque image, pour les tests (C103).
    #[cfg(test)]
    tops: Vec<usize>,
    /// À chaque image d'un saut : la position de la vue si la cible était
    /// peinte, rien sinon, pour les tests (C106).
    #[cfg(test)]
    jump_trace: Vec<Option<f32>>,
    /// Depuis un rechargement, où tenir la vue : réappliqué à chaque image
    /// jusqu'à ce que l'utilisateur fasse défiler (C15).
    restore: Option<Mark>,
    /// La dernière position posée pour la marque, un bloc et son décalage ou
    /// `usize::MAX` et des pixels du document (C113) : la vue ne se repose que
    /// si la cible change, jamais en boucle contre gpui qui la borne.
    applied: Option<(usize, f32)>,
    /// Le bloc de la marque, retrouvé dans le document affiché, et la part
    /// de sa hauteur au-dessus de la vue (C113).
    restore_block: Option<(usize, f32)>,
    /// Les images calculées, rendues ou en cours (C51, C58).
    pictures: Pictures,
    /// La date et la taille de chaque image locale au dernier chargement : une
    /// image qui en change est relue (C53).
    image_stamps: HashMap<PathBuf, Stamp>,
    /// Les images à relire, évincées à la prochaine image, où la fenêtre
    /// permet aussi de libérer l'atlas.
    stale_images: Vec<PathBuf>,
    /// La taille d'origine des images locales, en px, mesurée une fois (C74) ;
    /// `None` : illisible.
    natural: std::cell::RefCell<HashMap<PathBuf, Option<gpui::Size<f32>>>>,
    /// Les messages dits sur stderr, pour que les tests les voient (C14).
    #[cfg(test)]
    said: Vec<String>,
    focus: FocusHandle,
    /// La table des matières est affichée (C60).
    toc: bool,
    /// La recherche ouverte, s'il y en a une (C61).
    search: Option<Search>,
    /// La souris est sur un lien suivi au dernier mouvement : quand cela
    /// change, la fenêtre se redessine et le curseur se décide (C67).
    over_link: bool,
    /// En test : les décorations imposées (la fenêtre de test n'en a pas), les
    /// demandes faites au système de fenêtrage, le curseur demandé.
    #[cfg(test)]
    pub(crate) decorations: Option<gpui::Decorations>,
    /// Le dernier titre donné à la fenêtre : celle de test ne le rend pas.
    #[cfg(test)]
    pub(crate) title: Option<String>,
    #[cfg(test)]
    frames: Vec<Frame>,
    #[cfg(test)]
    cursor: std::rc::Rc<std::cell::Cell<CursorStyle>>,
    /// Les `TextRun` de chaque feuille à la dernière image, pour que les tests
    /// voient ce qui est vraiment peint (C45, C46).
    #[cfg(test)]
    drawn: Vec<Option<Vec<TextRun>>>,
    /// Par tableau dessiné, ses dégradés gauche et droit (C91).
    #[cfg(test)]
    fades: Vec<(bool, bool)>,
    /// Le défilement de chaque tableau, d'une image à l'autre, et l'étendue
    /// qu'ils avaient à la dernière : changée, les dégradés se redessinent
    /// (C91).
    table_scrolls: std::cell::RefCell<HashMap<usize, ScrollHandle>>,
    table_extent: f32,
    /// L'entrée marquée de la table des matières, et le défilement de la
    /// table, qui la garde en vue (C93).
    toc_current: Option<usize>,
    toc_scroll: ScrollHandle,
    /// La barre de position passagère (C94) : le défilement vu à la
    /// dernière image, si elle est montrée, et ce qui la cachera.
    last_offset: Option<Pixels>,
    position: bool,
    position_task: Option<gpui::Task<()>>,
    /// Le rendu qui montrera les images prêtes depuis le dernier (C96).
    pictures_task: Option<gpui::Task<()>>,
    #[cfg(test)]
    renders: usize,
}

/// `doc` rend le document : appelé une fois l'application prête, il laisse
/// l'analyse se faire pendant l'initialisation. `doc_path` est surveillé et
/// rechargé à chaque changement (C14) ; `config_path`, s'il y en a un, aussi.
pub fn open(
    title: String,
    doc: impl FnOnce() -> Document + 'static,
    doc_path: Option<PathBuf>,
    dir: PathBuf,
    config: Config,
    config_path: Option<PathBuf>,
    demo: Option<Vec<crate::demo::Step>>,
) {
    Application::new().run(move |cx: &mut App| {
        bind_keys(cx);
        let fonts = FontPicker::from_system(cx.text_system().all_font_names());
        let doc = doc();
        // Sous Wayland, gpui n'a pas d'écran principal : les écrans connus (C64).
        let primary = cx.primary_display().map(|d| d.bounds().size);
        let screens: Vec<_> = cx.displays().iter().map(|d| d.bounds().size).collect();
        let bounds = Bounds::centered(None, opening_size(screen_size(primary, &screens)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            app_id: Some("maud".into()),
            // GNOME ne dessine pas de décorations : la fenêtre s'en charge (C63).
            window_decorations: Some(window_decorations(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref())),
            ..Default::default()
        };
        let window = cx
            .open_window(options, |window, cx| cx.new(|cx| Reader::new(doc, dir, config, fonts, window, cx)))
            .expect("ouverture de la fenêtre");
        window
            .update(cx, |reader, _, cx| match doc_path {
                Some(path) => reader.watch_doc(path, cx),
                None => reader.welcome = true,
            })
            .ok();
        // La démo, dans la fenêtre à sa taille (C111).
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
        // `auto` suit l'apparence du système (C45).
        cx.observe_window_appearance(window, |r, window, cx| r.appearance_changed(window.appearance(), cx)).detach();
        let appearance = window.appearance();
        let look = resolve_look(&config, &mut fonts, appearance);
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
            dragging: false,
            pressed_link: None,
            dir,
            config,
            fonts,
            appearance,
            base: look.clone(),
            look,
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
            over_link: false,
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

    /// L'apparence du système a changé : en `auto`, la palette suit (C45).
    pub(crate) fn appearance_changed(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        self.appearance = appearance;
        // Seule la palette dépend de l'apparence : ni polices ni nombres à
        // revoir, ni avertissements à répéter (Wayland l'annonce en plusieurs fois).
        self.base.palette = self.shown_palette();
        self.look.palette = self.base.palette;
        cx.notify();
    }

    fn shown_palette(&self) -> &'static crate::look::Palette {
        shown_palette(self.config.theme.mode, self.appearance, self.inverted)
    }

    fn invert_theme(&mut self, _: &InvertTheme, _: &mut Window, cx: &mut Context<Self>) {
        self.inverted = !self.inverted;
        self.base.palette = self.shown_palette();
        self.look.palette = self.base.palette;
        cx.notify();
    }

    /// Une configuration relue : appliquée si elle est valide, sinon l'aspect
    /// en cours reste et l'erreur est dite (C47).
    pub(crate) fn reload(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        match loaded {
            Ok((config, ignored)) => {
                apply_language(&config);
                ignored.iter().for_each(|m| self.say(cx, m.clone()));
                // Le zoom en cours survit à une configuration relue (C71).
                self.base = resolve_look(&config, &mut self.fonts, self.appearance);
                // L'inversion tient à la palette que la configuration retient (C87).
                self.base.palette = shown_palette(config.theme.mode, self.appearance, self.inverted);
                self.look = self.base.zoomed(self.zoom as f32 / 10.);
                // La clé changée s'applique ; inchangée, la bascule tient (C80).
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

    /// Dit `message` sur stderr, et dans un bandeau 4 s après le dernier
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

    /// Surveille le document et le recharge à chaque changement (C14).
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

    /// Surveille la configuration et la relit à chaque changement (C47).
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

    /// Relit `path` par `load`, hors du fil de l'interface, à chaque changement
    /// signalé par `w`, et rend le résultat à `apply` ; une rafale
    /// d'événements (écriture puis renommage) ne relit qu'une fois. Rend la
    /// surveillance, à garder tant qu'on suit.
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

    /// Des fichiers déposés sur la fenêtre (C75) : le premier Markdown, lu
    /// hors du fil de l'interface, remplace le document ; aucun, ou
    /// illisible, et rien ne change.
    pub(crate) fn drop_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_in(move || dropped(&paths), Step::New(None), window, cx);
    }

    /// Le document précédent (C77), à l'endroit où on le lisait.
    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        self.step(Step::Back, window, cx);
    }

    fn forward(&mut self, _: &Forward, window: &mut Window, cx: &mut Context<Self>) {
        self.step(Step::Forward, window, cx);
    }

    /// Une relecture de `path` : appliquée seulement s'il est toujours le
    /// fichier affiché ; celle d'un fichier quitté se perd (C114).
    fn reload_at(&mut self, (path, loaded): (PathBuf, Result<Document, String>), cx: &mut Context<Self>) {
        if self.path.as_ref() == Some(&path) {
            self.reload_doc(loaded, cx);
        }
    }

    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let list = if matches!(step, Step::Back) { &self.back } else { &self.forward };
        let Some(Place { path, .. }) = list.last().cloned() else { return };
        self.open_in(move || load_doc(&path).map(|doc| (path, doc)), step, window, cx);
    }

    /// Lit un document par `load`, hors du fil de l'interface, et l'ouvre à
    /// la place de l'affiché, sur `anchor` s'il y en a une ; une erreur se dit.
    fn open_in(
        &mut self,
        load: impl FnOnce() -> Result<(PathBuf, Document), String> + Send + 'static,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Seul le dernier chargement demandé s'applique (C114).
        self.load_gen += 1;
        let token = self.load_gen;
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx.background_executor().spawn(async move { load() }).await;
            this.update_in(cx, |r, window, cx| match loaded {
                _ if r.load_gen != token => {}
                Ok((path, doc)) => {
                    // Le document quitté, et où on le lisait.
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
                    r.anchor = anchor;
                    // Revenu dans l'historique : là où on lisait (C15, C77).
                    if mark.is_some() {
                        r.restore = mark;
                        r.applied = None;
                    }
                }
                Err(e) => r.say(cx, e),
            })
            .ok();
        })
        .detach();
    }

    /// Une fois le nouveau document dessiné, la vue va à l'ancre demandée
    /// (C76) ; une ancre inconnue la laisse en haut.
    fn go_to_anchor(&mut self, cx: &mut Context<Self>) {
        let Some(anchor) = self.anchor.take() else { return };
        if let Some(leaf) = self.doc.target(&anchor) {
            self.go_to(leaf, cx);
        }
    }

    /// Un autre document prend la fenêtre : montré depuis son début, ses
    /// images relatives à son dossier, et c'est lui qu'on surveille (C75).
    fn replace_doc(&mut self, path: PathBuf, doc: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.welcome = false;
        self.dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        self.image_stamps.clear();
        changed_images(&doc, &self.dir, &mut self.image_stamps);
        self.follow = None;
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

    /// Un document rechargé remplace l'affiché ; illisible, l'affiché reste
    /// (C14) ; identique, rien ne change. La sélection et les positions de
    /// l'ancien ne valent plus (C49) ; la vue se tient au titre qu'elle
    /// montrait (C15).
    pub(crate) fn reload_doc(&mut self, loaded: Result<Document, String>, cx: &mut Context<Self>) {
        if let Ok(doc) = &loaded {
            // Ce que la barre de statut dit du fichier (C83).
            if let Some(path) = &self.path {
                self.file = status::file_info(path);
                cx.notify();
            }
            // Avant tout : même un document identique (`:w`) relit ses images
            // modifiées (C53).
            let changed = changed_images(doc, &self.dir, &mut self.image_stamps);
            if !changed.is_empty() {
                self.stale_images.extend(changed);
                cx.notify();
            }
        }
        match loaded {
            Ok(doc) if doc == self.doc => {}
            Ok(doc) => {
                // La zone modifiée, hors de vue : la vue y sautera (C110).
                self.follow = self.zone_to_follow(&doc);
                // Une marque déjà posée vaut tant que l'utilisateur n'a pas
                // défilé : celle d'un état intermédiaire (fichier tronqué, pas
                // encore dessiné) ne la remplace pas.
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

    /// Installe `doc` : tout ce qui dépend du document affiché repart de lui,
    /// d'un coup, avant toute image (C112). Les occurrences se recalculent :
    /// les anciennes plages ne désignent plus rien.
    fn install(&mut self, doc: Document) {
        self.doc = doc;
        self.doc_gen += 1;
        self.goal = None;
        self.pending_scroll = 0.;
        self.copied = None;
        self.selection = Selection::default();
        self.dragging = false;
        self.pressed_link = None;
        self.derive();
        self.find(false);
    }

    /// Les tables tirées du document : feuilles de chaque bloc, bloc de
    /// chaque feuille, id stables, mises en page vides à sa taille (C112).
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

    /// Le bloc où amener la vue après un rechargement vers `new` : la zone
    /// modifiée, si elle est unique, montrée et hors de vue (C110).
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

    /// Les titres, à leur position dans le document : exacte s'ils sont
    /// dessinés, celle de leur bloc sinon (C15, C101).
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
        // Un titre dans la marge mesurée tient la vue au pixel (C15) ; plus
        // loin, le bloc du haut (C113).
        if mark.far(page::OVERDRAW) {
            mark.block = self.doc.print(top.item_ix).map(|p| (p, part));
        }
        mark
    }

    /// La marque retrouvée dans le document affiché : son bloc et la part de
    /// sa hauteur au-dessus de la vue (C113).
    pub(super) fn locate_mark(&mut self) {
        self.restore_block = self
            .restore
            .as_ref()
            .and_then(|m| m.block.as_ref())
            .and_then(|(print, part)| Some((self.doc.locate(print)?, *part)));
    }

    /// Pose la vue sur le bloc de la marque, à la part voulue de sa hauteur
    /// actuelle, mesurée ou estimée ; rien si elle y est déjà (C113).
    pub(super) fn apply_block(&mut self, ix: usize, part: f32) -> bool {
        let offset = part * self.scroll.block_height(ix);
        if self.applied.is_some_and(|(i, o)| i == ix && (o - offset).abs() <= 0.5) {
            return false;
        }
        self.applied = Some((ix, offset));
        self.scroll.list.scroll_to(gpui::ListOffset { item_ix: ix, offset_in_item: px(offset) });
        true
    }

    /// Une image vient d'être dessinée : la vue revient à sa marque si elle
    /// s'en est écartée (nouveau document, contenu qui a pris sa taille).
    /// Bornée au défilement possible et posée seulement quand elle change,
    /// elle converge : pas de boucle d'images.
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

    /// Après une image : les diagrammes qu'elle n'a plus quittent le cache et
    /// l'atlas, ceux qui lui manquent se rendent hors du fil de l'interface (C51).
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

    /// Une image prête : un rendu dans `PICTURES_SETTLE`, partagé avec
    /// celles qui le seront d'ici là (C96).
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

    /// Les rectangles des feuilles, dans l'ordre de lecture.
    /// Pendant la peinture (le curseur des liens), les blocs bâtis pour la
    /// marge ont encore leurs mises en page, sans bornes : seuls comptent
    /// ceux des blocs peints (C99).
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

    fn layout(&self, leaf: LeafId) -> &TextLayout {
        self.layouts[leaf].as_ref().expect("locate ne rend que des feuilles dessinées")
    }

    /// Le lien du caractère exactement sous `point`, s'il y en a un.
    fn link_at(&self, point: Point<Pixels>) -> Option<String> {
        let Hit::Inside(leaf) = locate(&self.rects(), f32::from(point.x), f32::from(point.y)) else {
            return None;
        };
        let offset = to_model(&self.splices[leaf], self.layout(leaf).index_for_position(point).ok()?);
        let text = self.doc.text(leaf);
        text.spans.iter().find(|s| s.range.contains(&offset)).and_then(|s| s.style.link.clone())
    }

    /// La position du document sous un point de la fenêtre.
    fn pos_at(&self, point: Point<Pixels>) -> Pos {
        match locate(&self.rects(), f32::from(point.x), f32::from(point.y)) {
            // Au-dessus de tout ce qui est dessiné : le début du document si
            // la page est en haut, sinon la fin de la feuille qui précède le
            // premier bloc dessiné (C104).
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

    // Écoutés sur toute la fenêtre, et au-delà pendant un glisser : un glisser
    // qui sort de la fenêtre continue (C33).
    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            self.selection.head = self.pos_at(event.position);
            cx.notify();
        }
        // Une main sur un lien (C67) ; pendant un glisser, rien ne change.
        if !self.dragging && !self.layouts.is_empty() {
            let over = self.link_at(event.position).is_some_and(|url| self.follows(&url));
            if over != self.over_link {
                self.over_link = over;
                cx.notify();
            }
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button == MouseButton::Left {
            self.dragging = false;
            // Un clic sur un lien l'ouvre ; un glisser parti d'un lien sélectionne.
            if let Some(url) = self.pressed_link.take()
                && self.selection.is_empty()
            {
                if is_external(&url) {
                    cx.open_url(&url);
                } else if let Some((path, anchor)) = self.markdown_link(&url) {
                    // Un autre document Markdown prend la fenêtre (C76).
                    self.open_in(move || load_doc(&path).map(|doc| (path, doc)), Step::New(anchor), window, cx);
                } else if let Some(leaf) = url.strip_prefix('#').and_then(|f| self.doc.target(f)) {
                    // Un lien interne amène son titre ou sa note en haut ; une
                    // ancre inconnue ne fait rien (C66).
                    self.go_to(leaf, cx);
                }
            }
            self.share_primary(cx);
        }
    }

    /// Un clic sur ce lien ferait quelque chose : l'ouvrir, ou aller à sa cible.
    fn follows(&self, url: &str) -> bool {
        is_external(url)
            || url.strip_prefix('#').is_some_and(|f| self.doc.target(f).is_some())
            || self.markdown_link(url).is_some()
    }

    /// Le fichier Markdown existant que vise ce lien, résolu depuis le dossier
    /// du document, et son ancre (C76).
    fn markdown_link(&self, url: &str) -> Option<(PathBuf, Option<String>)> {
        if is_external(url) || url.starts_with('#') {
            return None;
        }
        let (file, anchor) = url.split_once('#').map_or((url, None), |(f, a)| (f, Some(a.to_owned())));
        let maud_doc::ImageSrc::Local(path) = resolve(file, &self.dir) else { return None };
        (is_markdown(&path) && path.is_file()).then_some((path, anchor))
    }

    /// Sous Linux, la sélection primaire (clic du milieu) suit la sélection ;
    /// une sélection vide ne l'écrase pas.
    fn share_primary(&self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            cx.write_to_primary(ClipboardItem::new_string(self.doc.selected_text(&self.selection)));
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.doc.selected_text(&self.selection)));
        }
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selection = self.doc.select_all();
        // Caché, le front matter n'en est pas (C80).
        if !self.front_matter && self.doc.front_matter > 0 && self.doc.front_matter < self.doc.leaves.len() {
            self.selection.anchor = Pos { leaf: self.doc.front_matter, offset: 0 };
        }
        self.share_primary(cx);
        cx.notify();
    }

    /// Ctrl+Q, Ctrl+W : la fenêtre se ferme ; la dernière fermée, l'application
    /// quitte (C62).
    fn close(&mut self, _: &Close, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    /// Zoome de `steps` dixièmes, dans les bornes (C71). Une rafale de pas
    /// ne s'applique qu'une fois, `ZOOM_SETTLE` après le dernier : chaque
    /// application remet en page tout le document (C85). `0`, la taille
    /// configurée, s'applique aussitôt et annule la rafale.
    fn zoom_by(&mut self, steps: i32, cx: &mut Context<Self>) {
        if steps == 0 {
            // La tâche en cours, à son réveil, ne trouvera rien à appliquer.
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
        // Remplacée, la tâche précédente tombe : le délai repart du dernier pas.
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

    /// Applique le zoom ; le titre du haut de la vue y reste, comme après un
    /// rechargement (C71, C15).
    fn apply_zoom(&mut self, zoom: i32, cx: &mut Context<Self>) {
        if zoom == self.zoom {
            return;
        }
        // La vue d'avant ce pas, pas celle d'un pas précédent : entre-temps,
        // l'utilisateur a pu la déplacer sans molette (Home, End, table).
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

    /// Montre ou cache le front matter (C80) ; une sélection qui le touche
    /// tombe quand il se cache.
    fn toggle_front_matter(&mut self, _: &ToggleFrontMatter, _: &mut Window, cx: &mut Context<Self>) {
        self.front_matter = !self.front_matter;
        if !self.front_matter && self.selection.anchor.leaf.min(self.selection.head.leaf) < self.doc.front_matter {
            self.selection = Selection::default();
        }
        self.find(false);
        cx.notify();
    }

    /// Le bouton d'un bloc de code : sa source dans le presse-papiers, et
    /// « Copié » 1,5 s sur le bouton (C89).
    fn copy_code(&mut self, leaf: LeafId, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.doc.text(leaf).content.clone()));
        self.copied = Some(leaf);
        self.copied_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |r, cx| {
                r.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn toggle_help(&mut self, _: &ToggleHelp, _: &mut Window, cx: &mut Context<Self>) {
        self.help = !self.help;
        cx.notify();
    }

    fn toggle_status(&mut self, _: &ToggleStatus, _: &mut Window, cx: &mut Context<Self>) {
        self.set_status(!self.status, cx);
    }

    /// Montre ou cache la barre de statut (C83) ; montrée, elle se redessine
    /// toutes les 30 s pour que « il y a N min » reste juste.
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

    /// Ctrl+molette : un pas par cran, ou tous les 40 px d'un pavé tactile ;
    /// vers le haut, plus grand (C71).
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

    /// Home : le haut du document ; End : le bas (C68).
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

    /// La recherche ouverte prend les touches : la saisie, Retour arrière,
    /// Entrée (Maj+Entrée), Échap (C61). Fermée, elle n'en prend aucune.
    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Échap ferme d'abord la fiche des gestes, et elle seule (C86).
        if self.help && e.keystroke.key == "escape" {
            self.help = false;
            cx.notify();
            return;
        }
        // Espace : un écran plus bas (Maj : plus haut), sauf dans la
        // recherche, où c'est une lettre (C92). Pas un raccourci lié : il
        // passerait avant la saisie.
        if self.search.is_none()
            && e.keystroke.key == "space"
            && !e.keystroke.modifiers.control
            && !e.keystroke.modifiers.alt
        {
            self.page(!e.keystroke.modifiers.shift, cx);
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

    /// Recalcule les occurrences de la recherche ouverte ; `fresh` : la
    /// requête a changé, la courante redevient la première et vient en vue.
    fn find(&mut self, fresh: bool) {
        let Some(search) = &mut self.search else { return };
        search.found = self.doc.search(&search.query);
        // Caché, le front matter ne se cherche pas (C80).
        if !self.front_matter {
            search.found.retain(|f| f.leaf >= self.doc.front_matter);
        }
        search.current = if fresh { 0 } else { search.current.min(search.found.len().saturating_sub(1)) };
        if fresh {
            self.reveal();
        }
    }

    /// Amène l'occurrence courante dans la vue, au tiers de sa hauteur, si
    /// elle n'y est pas déjà (C61).
    fn reveal(&mut self) {
        let Some(f) = self.search.as_ref().and_then(|s| s.found.get(s.current)) else { return };
        let (leaf, start) = (f.leaf, f.range.start);
        // Dessinée et en vue : rien à faire. Sinon, au tiers, même si son
        // bloc n'a jamais été dessiné (C101).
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

    /// Amène le titre de la feuille `leaf` en haut de la vue (C60).
    fn go_to(&mut self, leaf: LeafId, cx: &mut Context<Self>) {
        self.aim(leaf, None, 0.);
        cx.notify();
    }

    /// Défile jusqu'à `top`, borné au document ; la vue est alors à
    /// l'utilisateur, la marque d'un rechargement tombe (C15).
    fn scroll_to(&mut self, top: f32) {
        // La vue va ailleurs : ni marque, ni saut, ni pas en cours (C15,
        // C102) ; `aim` et `settle_goal` reposent le leur après.
        self.restore = None;
        self.goal = None;
        self.pending_scroll = 0.;
        // Le bas, quelle que soit l'estimation des blocs jamais dessinés (C100).
        if top >= f32::MAX {
            self.scroll.to_end();
            return;
        }
        let max = f32::from(self.scroll.max_offset().height);
        self.scroll.set_offset(Point { x: px(0.), y: px(-top.clamp(0., max)) });
    }

    /// Le panneau de la table des matières : les titres indentés selon leur
    /// niveau, chacun cliquable (C60).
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
            // Sans fond : celui de la fenêtre, arrondi, ne doit pas être
            // recouvert d'un coin carré (C70).
            .border_r_1()
            .border_color(rgb(p.rule))
            // La taille configurée, pas celle du zoom (C81).
            .text_size(px(self.base.toc_size))
            .line_height(relative(1.4))
            .children(self.doc.toc().into_iter().enumerate().map(|(i, e)| {
                let leaf = e.leaf;
                // La section courante : un trait, l'encre, un fond (C93).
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
                        // Le clic ne doit pas ôter le focus aux raccourcis.
                        window.focus(&r.focus);
                        r.go_to(leaf, cx);
                    }))
                    .child(
                        div().debug_selector(move || format!("toc-{i}")).child(SharedString::from(e.text.to_string())),
                    )
            }))
    }

    /// La barre de recherche : la requête et le compte (C61).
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
            // Sous la bande qui déplace la fenêtre (C63).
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
        // Les images modifiées quittent le cache de gpui et l'atlas (C53).
        for path in std::mem::take(&mut self.stale_images) {
            self.natural.get_mut().remove(&path);
            let resource = gpui::Resource::Path(path.clone().into());
            if let Some(Ok(image)) = window.get_asset::<gpui::ImgResourceLoader>(&resource, cx) {
                window.drop_image(image).ok();
            }
            gpui::ImageSource::from(path).remove_asset(cx);
        }
        // Cloné (des `SharedString`) : les blocs se bâtissent après ce rendu.
        let look = &self.look.clone();
        // La colonne se compte en caractères de la police du corps (C48).
        let text_system = window.text_system();
        let ch = text_system
            .ch_advance(text_system.resolve_font(&font(look.body.clone())), px(look.body_size))
            .unwrap_or(px(look.body_size * 0.5));
        // La largeur d'un tableau : celle de la colonne de texte, ou de la page
        // si elle est plus étroite (C90).
        let page = f32::from(window.viewport_size().width) - if self.toc { TOC_WIDTH } else { 0. };
        let available = f32::from(ch * look.max_width).min(page - 2. * SIDE).max(0.);
        // Avant tout le reste : la fin de l'image range ce qu'elle a bâti, et
        // les autres retours après dessin lisent des mises en page sûres (C99).
        cx.defer_in(window, |r, window, cx| r.end_page(window, cx));
        self.begin_page(available);
        let scale = window.scale_factor();
        // Le cache des images repart quand le document ou l'apparence change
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
        self.painted.borrow_mut().clear();
        self.sheet = Some(Sheet {
            look: look.clone(),
            available,
            scale,
            column: f32::from(ch * look.max_width) + 2. * SIDE,
            view: self.scroll.bounds(),
        });
        // La page a bougé depuis la dernière image : la barre de position
        // se montre, une seconde (C94).
        self.note_movement(cx);
        // La section courante, une fois les titres placés : marquée dans la
        // table, qui défile pour la montrer (C93).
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
        // Les tableaux mesurés, leurs dégradés se recalculent : l'étendue
        // à défiler n'est connue qu'après le dessin (C91).
        cx.defer_in(window, |r, _, cx| {
            let extent: f32 = r.table_scrolls.borrow().values().map(|h| f32::from(h.max_offset().width)).sum();
            if (extent - r.table_extent).abs() > 0.5 {
                r.table_extent = extent;
                cx.notify();
            }
        });
        // Les positions du nouveau document ne sont connues qu'après cette image.
        if self.restore.is_some() {
            cx.defer_in(window, |r, _, cx| r.restore_scroll(cx));
        }
        if self.anchor.is_some() {
            cx.defer_in(window, |r, _, cx| r.go_to_anchor(cx));
        }
        // Le texte de la barre, une fois les titres placés ; changé, il se
        // redessine, et l'image suivante le trouve identique (C83).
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
                // Ctrl+molette zoome, et la page ne défile pas : pris avant elle.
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
            // La table ouverte prend sa place à gauche ; la colonne se
            // recentre dans ce qui reste, sans être recouverte (C60).
            .when(self.toc, |d| d.pl(px(TOC_WIDTH)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            // L'utilisateur défile : la vue est à lui, la marque et le saut
            // en cours tombent (C15, C101).
            .on_scroll_wheel(cx.listener(|r, _, _, _| {
                r.restore = None;
                r.goal = None;
            }))
            .size_full()
            .child(window_mouse)
            // Seuls les blocs en vue se bâtissent (C99) ; sans document,
            // l'accueil (C108).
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
            // Les coins arrondis d'une fenêtre flottante (C70).
            .rounded_tl(round.top_left)
            .rounded_tr(round.top_right)
            .rounded_bl(round.bottom_left)
            .rounded_br(round.bottom_right)
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::top))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_reset))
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
            // Les boutons « précédent » et « suivant » de la souris (C77).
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
            .when(self.toc, |d| d.child(self.toc_panel(look, cx)))
            .when_some(self.search.as_ref(), |d, s| d.child(Self::search_bar(s, look)))
            .when(self.status, |d| d.child(self.status_bar(round, cx)))
            .when(self.help, |d| d.child(self.help_panel(cx)))
            .children(self.position_bar())
            // Où s'arrête une fenêtre flottante (C88) : un calque par-dessus,
            // sans prise sur la souris, qui ne décale ni la page ni les bords.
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
                // La page seule : ni la table, ni la barre.
                let left = if self.toc { TOC_WIDTH } else { 0. };
                let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
                d.child(zoom_veil(zoom, &self.base).left(px(left)).bottom(px(bottom)))
            })
            .children(handles)
    }
}

/// Le bandeau d'un message, centré en bas de la page (C109).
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

/// Un bloc qui ne défile qu'horizontalement ne prend pas la molette
/// verticale : gpui la convertirait en défilement horizontal du bloc ; elle
/// reste à la page (C72). Pavé et Maj+molette défilent toujours le bloc.
fn own_axis<E: gpui::Styled>(mut e: E) -> E {
    e.style().restrict_scroll_to_axis = Some(true);
    e
}

/// Un id tiré du contenu, pour que l'état d'un élément (son défilement) le
/// suive d'un rechargement à l'autre (C50) ; deux contenus identiques
/// reçoivent deux id distincts, dans l'ordre.
fn stable_id<'s>(seen: &mut HashMap<u64, usize>, parts: impl IntoIterator<Item = &'s str>) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.into_iter().for_each(|p| p.hash(&mut h));
    let key = h.finish();
    let n = seen.entry(key).or_insert(0);
    *n += 1;
    (key as usize).wrapping_add(*n)
}

/// L'attente après un signal de changement, qui fond une rafale (écriture
/// puis renommage) en une relecture ; comptée dans les 300 ms de C14.
pub(crate) const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(50);

/// La date et la taille d'un fichier : l'une ou l'autre qui change, c'est un
/// autre fichier, quelle que soit l'heure (`cp -p`, `rsync -a`).
type Stamp = (std::time::SystemTime, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// La taille d'origine d'une image, comme gpui la dessine : un format
/// d'image connu par son en-tête, sinon un SVG à sa taille déclarée (C74).
fn natural_size(path: &Path) -> Option<gpui::Size<f32>> {
    if let Ok((w, h)) = image::image_dimensions(path) {
        return Some(size(w as f32, h as f32));
    }
    let bytes = std::fs::read(path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    Some(size(tree.size().width(), tree.size().height()))
}

/// Les images locales de `doc`, à tout niveau d'imbrication.
fn image_paths(doc: &Document, dir: &Path) -> Vec<PathBuf> {
    doc.flat()
        .into_iter()
        .filter_map(|b| match b {
            // La source sombre aussi : elle est relue au rechargement (C53, C73).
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

/// Les images de `doc` dont la date ou la taille a changé depuis `stamps`,
/// qui retient les nouvelles (C53).
fn changed_images(doc: &Document, dir: &Path, stamps: &mut HashMap<PathBuf, Stamp>) -> Vec<PathBuf> {
    image_paths(doc, dir)
        .into_iter()
        .filter(|path| {
            let Some(now) = stamp(path) else { return false };
            stamps.insert(path.clone(), now).is_some_and(|before| before != now)
        })
        .collect()
}

/// Un fichier Markdown, par son extension (C75).
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["md", "markdown", "mdown", "mkd"].iter().any(|m| e.eq_ignore_ascii_case(m)))
}

/// Le premier fichier Markdown de `paths` (par son extension), lu et
/// analysé (C75) ; sinon, pourquoi rien n'est ouvert.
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

/// Pose la langue que la configuration demande, sinon celle de
/// l'environnement (C115, C117). En test, pour le seul fil du test (C119),
/// sans regarder l'environnement du poste.
pub(crate) fn apply_language(config: &config::Config) {
    let lang = config.resolve(config::env_lang());
    #[cfg(not(test))]
    maud_doc::lang::set(lang);
    #[cfg(test)]
    maud_doc::lang::set_local(Some(lang));
}

/// Ce qu'un échec de surveillance de la configuration dit : rien pour un
/// dossier absent, rien à suivre ; le reste (limite inotify, droits) (C47).
fn config_watch_failure(path: &Path, e: &dyn std::fmt::Display) -> Option<String> {
    path.parent()
        .is_some_and(Path::is_dir)
        .then(|| maud_doc::tr!("surveillance de {} impossible : {e}", "cannot watch {}: {e}", path.display()))
}

/// Relit `path`, et dit lequel (C114).
fn load_at(path: &Path) -> (PathBuf, Result<Document, String>) {
    (path.to_path_buf(), load_doc(path))
}

/// Le document à `path`, lu et analysé.
fn load_doc(path: &Path) -> Result<Document, String> {
    std::fs::read_to_string(path)
        .map(|s| maud_doc::parse(&s))
        .map_err(|e| maud_doc::tr!("{} : {e}", "{}: {e}", path.display()))
}

/// La projection de l'arbre de blocs en éléments ; chaque feuille dessinée
/// laisse son layout, rangé à son numéro.
struct Paint<'a> {
    /// La largeur du texte d'une cellule de tableau en cours : ses lignes
    /// ne s'y coupent qu'aux espaces (C95).
    wrap_at: Option<f32>,
    doc: &'a Document,
    /// La largeur que peut prendre un tableau avant de défiler (C90).
    available: f32,
    dir: &'a std::path::Path,
    /// Le zoom du texte, que suivent les images (C74).
    zoom: f32,
    natural: &'a std::cell::RefCell<HashMap<PathBuf, Option<gpui::Size<f32>>>>,
    /// Le front matter est montré (C80).
    front_matter: bool,
    /// La vue, que le bouton d'un bloc de code appelle, et le bloc tout juste
    /// copié (C89).
    reader: gpui::WeakEntity<Reader>,
    copied: Option<LeafId>,
    selection: &'a Selection,
    look: &'a Look,
    layouts: &'a mut Vec<Option<TextLayout>>,
    /// Par feuille, les formules prêtes remplacées à l'affichage (C57) : les
    /// positions de la souris se ramènent au modèle par elles.
    splices: &'a mut Vec<Vec<Splice>>,
    /// Par feuille, les occurrences de la recherche, et si c'est la courante.
    found: &'a HashMap<LeafId, Vec<(std::ops::Range<usize>, bool)>>,
    #[cfg(test)]
    drawn: &'a mut Vec<Option<Vec<TextRun>>>,
    #[cfg(test)]
    fades: &'a mut Vec<(bool, bool)>,
    table_scrolls: &'a std::cell::RefCell<HashMap<usize, ScrollHandle>>,
    /// Les id stables des blocs à état (C50), calculés par document.
    ids: &'a HashMap<(&'static str, LeafId), usize>,
    pictures: &'a Pictures,
    looks: Looks,
    /// L'échelle de l'écran : les images y sont rastérisées (C52).
    scale: f32,
    /// Les images calculées de cette image de la fenêtre, par clé.
    used: &'a mut HashMap<u64, Job>,
    /// Mesure la largeur naturelle des cellules de tableau (C54) et des
    /// espaces réservés aux formules (C57).
    text_system: std::sync::Arc<gpui::WindowTextSystem>,
    /// Les caractères d'espace réservé et leur largeur, du plus large au plus
    /// étroit, mesurés une fois par image.
    glyphs: HashMap<u32, Vec<(char, f32)>>,
    /// La taille du texte du bloc en cours et son interligne relatif : un
    /// titre ou une note de bas de page n'ont pas ceux du corps (C57).
    size: f32,
    line: f32,
    /// Où les formules inline ont été peintes, pour que les tests le voient.
    #[cfg(test)]
    painted: std::rc::Rc<std::cell::RefCell<Vec<(LeafId, Bounds<Pixels>)>>>,
}

impl Paint<'_> {
    /// L'id stable d'un bloc à état (C50) ; un bloc inconnu du calcul par
    /// document (il ne devrait pas y en avoir) prend celui de son contenu.
    fn id(&self, kind: &'static str, leaf: LeafId) -> usize {
        self.ids
            .get(&(kind, leaf))
            .copied()
            .unwrap_or_else(|| stable_id(&mut HashMap::new(), [kind, self.doc.text(leaf).content.as_str()]))
    }

    /// Un bloc rendu en image (diagramme, formule) : sa source en attendant,
    /// la source et l'erreur s'il échoue, l'image à sa taille sinon.
    fn picture(&mut self, leaf: LeafId, job: Job, kind: &'static str, failed: &str) -> AnyElement {
        let id = self.id(kind, leaf);
        let key = job.key(&self.looks, self.scale);
        self.used.insert(key, job);
        match self.pictures.get(key) {
            // À sa taille : plus large que la colonne, elle défile comme
            // un tableau large (C52) ; réduite, son texte serait illisible.
            // Centrée par des marges automatiques, qui s'effacent quand
            // elle déborde (un `justify_center` la rognerait à gauche).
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
            // Invalide : la source, puis ce que le moteur en dit (C17, C20).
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
            // En cours : la source, remplacée quand l'image est prête (C51).
            _ => self.code_block(leaf, false),
        }
    }

    /// Un bloc de code : sa source, numéros à part, sans retour à la ligne.
    /// `copy` : le bouton « Copier » (C89), aux seuls blocs de code — pas
    /// à la source d'un diagramme ou d'une formule en attente.
    fn code_block(&mut self, leaf: LeafId, copy: bool) -> AnyElement {
        // Les numéros vivent hors de la feuille : le texte dessiné
        // reste la source, octet pour octet (C10, C43).
        let look = self.look;
        let numbers = look.line_numbers.then(|| {
            div()
                .flex_none()
                .text_right()
                .text_color(rgb(look.palette.muted))
                .child(line_numbers(&self.doc.text(leaf).content))
        });
        // Jamais de retour à la ligne : la ligne défile (C42). En `flex`,
        // le texte garde sa largeur propre ; réduit à celle du bloc, il
        // ne laisserait rien à faire défiler.
        let code = own_axis(div())
            .id(("code", self.id("code", leaf)))
            .flex()
            .flex_1()
            .overflow_x_scroll()
            .whitespace_nowrap()
            .child(self.text_in(leaf, FontWeight::NORMAL, look.palette.ink, &look.code));
        // En haut à droite, montré au survol du bloc (C89).
        let copy_button = copy;
        let reader = self.reader.clone();
        let copy = div()
            .id(("copy", leaf))
            .debug_selector(move || format!("copy-{leaf}"))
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
            .group_hover("code-block", |s| s.opacity(1.))
            // Le clic copie ; il ne commence pas de sélection dans la page.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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

    /// La largeur de `leaf` sur une seule ligne, dans la police du corps.
    fn natural_width(&self, leaf: LeafId, weight: FontWeight, ink: u32) -> f32 {
        let text = self.doc.text(leaf);
        let size = px(self.look.body_size);
        if !text.spans.iter().any(|s| s.style.math) {
            let runs = runs(text, None, weight, ink, &self.look.body, self.look);
            return f32::from(self.text_system.layout_line(&text.content, size, &runs, None).width).ceil();
        }
        let mut plain = String::new();
        let mut runs = Vec::new();
        // Une formule compte pour ce qu'elle affiche : son image prête, sinon
        // sa source en monospace (C54, C57).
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

    /// La largeur du plus long mot de `leaf`, chaque mot dans la police de
    /// son morceau (le code est plus large) ; une formule ne se coupe pas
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

    /// gpui coupe aussi avant une ponctuation (`msg` | `)`) : les lignes
    /// se coupent ici, aux seules espaces, changées en retours à la ligne
    /// (même longueur : les positions ne bougent pas). Mesuré sur la même
    /// mise en forme que gpui ; un mot plus large que tout reste à gpui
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
            // Un mot : de i à la prochaine espace.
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

    /// Le texte d'une feuille. Une formule inline prête y laisse un espace
    /// réservé, sur lequel son image est peinte ; en attente ou en échec, elle
    /// montre sa source, en monospace (C20, C57).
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
                // Les occurrences d'une recherche, sous la sélection (C61).
                for (range, found) in cut(piece.range.clone(), self.found.get(&leaf).map_or(&[][..], Vec::as_slice)) {
                    shown.push_str(&text.content[range.clone()]);
                    let mut r = run(range.len(), &piece.style, weight, *on, ink, family, self.look);
                    if let (false, Some(current)) = (*on, found) {
                        let p = self.look.palette;
                        r.background_color = Some(rgb(if current { p.current } else { p.found }).into());
                    }
                    runs.push(r);
                }
                i += 1;
                continue;
            }
            // Une formule est un tout, même coupée par la sélection.
            let span = text.spans.iter().find(|s| s.range.contains(&piece.range.start)).expect("plage de la formule");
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
        #[cfg(test)]
        {
            self.drawn[leaf] = Some(runs.clone());
        }
        self.splices[leaf] = splices;
        let styled = StyledText::new(shown).with_runs(runs);
        let layout = styled.layout().clone();
        self.layouts[leaf] = Some(layout.clone());
        if formulas.is_empty() {
            return styled.into_any_element();
        }
        let line = self.line_for(&formulas);
        #[cfg(test)]
        let painted = self.painted.clone();
        div()
            .relative()
            .when_some(line, |d, h| d.line_height(px(h)))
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

    /// `paint` avec la taille et l'interligne d'un bloc qui ne sont pas ceux
    /// du corps (titre, note de bas de page), puis les siens rétablis.
    fn sized<T>(&mut self, size: f32, line: f32, paint: impl FnOnce(&mut Self) -> T) -> T {
        let saved = (self.size, self.line);
        (self.size, self.line) = (size, line);
        let out = paint(self);
        (self.size, self.line) = saved;
        out
    }

    /// L'interligne qu'il faut à la feuille pour que ses formules prêtes ne
    /// débordent pas sur les lignes voisines (C57), s'il dépasse le sien.
    fn line_for(&self, formulas: &[Formula]) -> Option<f32> {
        let id = self.text_system.resolve_font(&font(self.look.body.clone()));
        let size = px(self.size);
        let (ascent, descent) =
            (f32::from(self.text_system.ascent(id, size)), f32::from(self.text_system.descent(id, size)));
        // gpui centre le texte dans sa ligne : la ligne de base est à
        // `(ascent - descent) / 2` sous le milieu.
        let k = (ascent - descent) / 2.;
        let need = formulas.iter().map(|f| 2. * (f.baseline - k).max(f.height - f.baseline + k)).fold(0., f32::max);
        (need > self.line * self.size).then_some(need.ceil())
    }

    /// Un espace réservé d'environ `width` px : des caractères de mot (gpui ne
    /// coupe jamais une ligne entre deux), rendus transparents. Rend aussi sa
    /// largeur mesurée, et celle de son premier caractère.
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
        // Des larges jusqu'à moins de deux larges du but, puis le complément
        // d'au plus trois caractères qui couvre le reste au plus juste : jamais
        // plus étroit que l'image, qui déborderait sur le texte voisin.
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
        // Deux larges couvrent toujours le reste, plus court que deux larges.
        out.push_str(&best.map_or_else(|| [wide, wide].iter().collect(), |(_, chars)| chars));
        let room = f32::from(self.text_system.layout_line(&out, size, &runs(out.len()), None).width);
        let first = out.chars().next().expect("un caractère au moins");
        let lead = g.iter().find(|(c, _)| *c == first).map_or(0., |(_, w)| *w);
        (out, room, lead)
    }

    fn blocks(&mut self, blocks: &[Block], ink: u32) -> Vec<AnyElement> {
        // Caché, le front matter ne prend pas même sa place (C80).
        let shown = |b: &&Block| self.front_matter || !matches!(b, Block::FrontMatter(_));
        blocks.iter().filter(shown).collect::<Vec<_>>().into_iter().map(|b| self.block(b, ink)).collect()
    }

    fn column(&mut self, blocks: &[Block], ink: u32, gap: f32) -> gpui::Div {
        div().flex().flex_col().gap(px(gap)).children(self.blocks(blocks, ink))
    }

    fn block(&mut self, b: &Block, ink: u32) -> AnyElement {
        match b {
            Block::Heading { level, leaf, .. } => {
                let scale = [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][usize::from(*level).clamp(1, 6) - 1];
                let size = self.look.body_size * scale;
                let (family, weight) = (self.look.heading.clone(), FontWeight(self.look.heading_weight));
                div()
                    .pt(px(size * 0.5))
                    .text_size(px(size))
                    .line_height(relative(1.25))
                    .child(self.sized(size, 1.25, |p| p.text_in(*leaf, weight, ink, &family)))
                    .into_any_element()
            }
            Block::Paragraph(leaf) => div().child(self.text(*leaf, FontWeight::NORMAL, ink)).into_any_element(),
            Block::Mermaid { leaf } => {
                let job = Job::Diagram(self.doc.text(*leaf).content.clone());
                self.picture(*leaf, job, "diagram", tr("Diagramme non rendu", "Diagram not rendered"))
            }
            // Comme un diagramme : à sa taille, centrée, défilante (C58).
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
                    // Sans minimum nul, gpui prend pour minimum le texte entier (C55).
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
                // Comme un tableau HTML : chaque colonne à la largeur naturelle
                // de sa cellule la plus longue, bornée (C54). Des colonnes
                // égales repliaient les plus longues, et gpui peignait alors
                // les lignes d'une mesure plus étroite que la hauteur retenue.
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
                // Trop large : comme un navigateur, chaque colonne garde son
                // mot le plus long et le reste se partage (C90). Mesuré
                // seulement alors : c'est mot à mot.
                // Les 2 px de la bordure extérieure comptent dans la place.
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
                // Étroit, le tableau s'étire à la colonne : chaque colonne
                // reçoit sa part du surplus (flex_grow égaux).
                let total: f32 = widths.iter().sum();
                let extra = ((room - total) / widths.len().max(1) as f32).max(0.);
                let mut lines = Vec::with_capacity(rows.len());
                for row in rows {
                    let weight = if row.header { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                    let mut cells = Vec::with_capacity(row.cells.len());
                    for (c, leaf) in row.cells.iter().enumerate() {
                        // La base est la largeur ; étroit, le tableau s'étire
                        // à la colonne en gardant ses proportions.
                        let cell = div()
                            .flex_basis(px(widths[c]))
                            .flex_grow()
                            .flex_shrink_0()
                            // Sans quoi gpui prend pour minimum le texte entier.
                            .min_w(px(0.))
                            .px(px(12.))
                            .py(px(6.))
                            .when(c > 0, |d| d.border_l_1().border_color(rgb(self.look.palette.rule)));
                        // Ses lignes ne se coupent qu'aux espaces (C95).
                        self.wrap_at = Some(widths[c] + extra - 2. * 12. - if c > 0 { 1. } else { 0. } - 0.5);
                        let cell = cell.child(self.text(*leaf, weight, ink));
                        self.wrap_at = None;
                        cells.push(match align.get(c) {
                            Some(Align::Center) => cell.text_center(),
                            Some(Align::Right) => cell.text_right(),
                            _ => cell,
                        });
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
                // Ce qui reste à voir de chaque côté (C91).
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
                    // En `flex`, comme le bloc de code : sinon rien ne défile (C42).
                    .flex()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    // Étroit, il garde la largeur de la colonne ; large, la somme
                    // de ses colonnes, posée : sa largeur naturelle compterait
                    // chaque cellule sur une ligne (C54).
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
                // En thème sombre, la source sombre si le HTML en donne une (C73).
                let src = match dark {
                    Some(d) if *self.look.palette == crate::look::DARK => d,
                    _ => src,
                };
                let alt_box = {
                    let (alt, muted) = (alt.clone(), self.look.palette.muted);
                    move || alt_text(&alt, muted).into_any_element()
                };
                // Ni distante, ni périphérique, ni fichier énorme : C39.
                let image = match resolve(src, self.dir).loadable() {
                    Some(path) => img(path.to_path_buf())
                        // La largeur demandée, sinon la hauteur, sinon celle
                        // d'origine, au zoom du texte (C74) ; l'autre suit les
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
                if *center { div().flex().justify_center().child(image).into_any_element() } else { image }
            }
            // En petit et en gris, sur la couleur on reviendra (C80).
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

/// Pendant une rafale de zoom : un voile gris sur la page, et le zoom visé
/// au centre, dans une étiquette ronde (C85).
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
        .child(
            div()
                .debug_selector(|| "zoom-label".into())
                .px(px(20.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(rgb(p.code_background))
                .border_1()
                .border_color(rgb(p.rule))
                .text_color(rgb(p.ink))
                .text_size(px(base.body_size * 1.5))
                .child(maud_doc::tr!("{} %", "{}%", zoom * 10)),
        )
}

/// Ce qui s'affiche à la place d'une image distante ou introuvable.
fn alt_text(alt: &str, muted: u32) -> gpui::Div {
    let label = alt_label(alt);
    let id = label.clone();
    div().debug_selector(move || format!("alt:{id}")).text_color(rgb(muted)).italic().child(label)
}

/// Le curseur se décide à la peinture, depuis la position de la souris sur
/// les feuilles de cette image : une main sur un lien qu'un clic suivrait,
/// même juste après un défilement ou un saut (C67). En test, `seen` retient
/// la valeur passée à gpui.
fn link_cursor(
    reader: gpui::Entity<Reader>,
    #[cfg(test)] seen: std::rc::Rc<std::cell::Cell<CursorStyle>>,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_, hitbox, window, cx| {
            let r = reader.read(cx);
            let over = !r.dragging && r.link_at(window.mouse_position()).is_some_and(|url| r.follows(&url));
            let style = if over { CursorStyle::PointingHand } else { CursorStyle::Arrow };
            #[cfg(test)]
            seen.set(style);
            if over {
                window.set_cursor_style(style, &hitbox);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// L'aspect de `config`, ses avertissements de police écrits sur stderr.
/// Les largeurs des colonnes d'un tableau trop large pour `available`, comme
/// un tableau HTML (C90) : chacune au moins `mins`, au plus `ideals` ; ce qui
/// reste au-delà des minimums se partage au prorata de ce qui manque à chaque
/// colonne. Si les minimums dépassent déjà, ce sont eux (le tableau défile).
fn share(mins: &[f32], ideals: &[f32], available: f32) -> Vec<f32> {
    // Un mot plus long que l'idéal borné ne se coupe pas : l'idéal monte.
    let ideals: Vec<f32> = ideals.iter().zip(mins).map(|(i, m)| i.max(*m)).collect();
    let floor: f32 = mins.iter().sum();
    let wanted: f32 = ideals.iter().zip(mins).map(|(i, m)| i - m).sum();
    if floor >= available || wanted <= 0. {
        return mins.to_vec();
    }
    let spare = (available - floor).min(wanted);
    mins.iter().zip(&ideals).map(|(m, i)| m + (i - m) / wanted * spare).collect()
}

/// La palette retenue par le mode et l'apparence (C45), inversée par
/// Ctrl+I (C87).
fn shown_palette(mode: config::Mode, appearance: WindowAppearance, inverted: bool) -> &'static crate::look::Palette {
    let kept = palette(mode, appearance);
    match (inverted, *kept == crate::look::DARK) {
        (false, _) => kept,
        (true, true) => &crate::look::LIGHT,
        (true, false) => &crate::look::DARK,
    }
}

fn resolve_look(config: &Config, fonts: &mut FontPicker, appearance: WindowAppearance) -> Look {
    let (look, warnings) = Look::new(config, fonts, appearance);
    warnings.iter().for_each(|w| eprintln!("{}", maud_doc::tr!("maud : {w}", "maud: {w}")));
    look
}

/// La colonne des numéros : un par ligne de la source, de 1 à n.
fn line_numbers(source: &str) -> String {
    let lines = source.split('\n').count();
    (1..=lines).map(|n| n.to_string()).collect::<Vec<_>>().join("\n")
}

fn alt_label(alt: &str) -> String {
    format!("[{}]", if alt.is_empty() { "image" } else { alt })
}

/// Le marqueur d'un item : case de tâche, numéro (`start` + rang) ou puce.
fn marker(task: Option<bool>, start: Option<u64>, i: usize) -> String {
    match (task, start) {
        (Some(true), _) => "☑".to_owned(),
        (Some(false), _) => "☐".to_owned(),
        (None, Some(n)) => format!("{}.", n + i as u64),
        (None, None) => "•".to_owned(),
    }
}

/// Ce qu'un clic ouvre dans le système : http(s) et mailto, schéma lu sans
/// casse. Tout le reste ne sort pas (C38) ; un lien interne se suit dans la page.
fn is_external(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|p| url.starts_with(p))
}

/// Le titre par défaut d'une alerte, comme sur GitHub.
fn alert_label(kind: AlertKind) -> &'static str {
    match kind {
        AlertKind::Note => tr("Remarque", "Note"),
        AlertKind::Tip => tr("Astuce", "Tip"),
        AlertKind::Important => tr("Important", "Important"),
        AlertKind::Warning => tr("Attention", "Warning"),
        AlertKind::Caution => tr("Prudence", "Caution"),
    }
}

/// Une formule prête, remplacée à l'affichage par un espace réservé : sa
/// source dans le modèle, l'espace dans le texte affiché (C57).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Splice {
    pub model: std::ops::Range<usize>,
    pub display: std::ops::Range<usize>,
}

/// Une position du texte affiché, ramenée au modèle : dans un espace
/// réservé, au bord le plus proche de sa formule.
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

/// L'inverse de `to_model` : la position affichée d'un octet du modèle ; un
/// octet dans une formule remplacée tombe au début de son espace réservé.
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

/// `range` découpée aux bornes des occurrences `marks` (triées) : chaque
/// morceau dit s'il est une occurrence, et alors si c'est la courante.
fn cut(
    range: std::ops::Range<usize>,
    marks: &[(std::ops::Range<usize>, bool)],
) -> Vec<(std::ops::Range<usize>, Option<bool>)> {
    let mut out = Vec::new();
    let mut at = range.start;
    // Les marques avant `range` sont sautées d'un coup : un gros bloc de code
    // en porte des milliers, pour autant de morceaux.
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

/// Une formule inline à peindre sur son espace réservé.
struct Formula {
    /// Le début de l'espace réservé, dans le texte affiché.
    at: usize,
    /// La largeur mesurée de l'espace réservé, et celle de son premier caractère.
    room: f32,
    lead: f32,
    image: std::sync::Arc<gpui::RenderImage>,
    width: f32,
    height: f32,
    baseline: f32,
}

/// Où peindre `f` : centrée sur son espace réservé, sa ligne de base sur celle
/// de la ligne de texte, calculée comme gpui la peint (C57).
fn formula_bounds(layout: &TextLayout, f: &Formula) -> Option<Bounds<Pixels>> {
    // Au début de l'espace, gpui rendrait la fin de la ligne précédente quand
    // la formule passe à la suivante : la position se prend un caractère plus loin.
    let after = layout.position_for_index(f.at + 1)?;
    let at = Point { x: after.x - px(f.lead), y: after.y };
    let line = layout.line_layout_for_index(f.at)?;
    let (ascent, descent) = (line.unwrapped_layout.ascent, line.unwrapped_layout.descent);
    let base = at.y + (layout.line_height() - ascent - descent) / 2. + ascent;
    let origin = Point { x: at.x + px((f.room - f.width) / 2.), y: base - px(f.baseline) };
    Some(Bounds { origin, size: size(px(f.width), px(f.height)) })
}

/// La projection des plages d'une feuille en `TextRun` (C46) : une par plage,
/// coupée à la sélection ; `family` est la police du bloc (corps ou titre).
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
    f.weight = if style.strong { FontWeight::BOLD } else { weight };
    if style.emphasis {
        f.style = FontStyle::Italic;
    }
    let ink: Hsla = rgb(match (&style.link, style.token) {
        (Some(_), _) => palette.link,
        (None, Some(t)) => palette.token(t),
        (None, None) => ink,
    })
    .into();
    let background = if selected {
        Some(rgb(palette.selection).into())
    } else {
        style.code.then(|| rgb(palette.code_background).into())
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
