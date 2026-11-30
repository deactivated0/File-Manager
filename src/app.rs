use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use iced::{
    Event, Point, Size, Subscription, Task, Theme, clipboard, event,
    keyboard::{self, Key, Modifiers},
    mouse,
    widget::{Id, image::Handle, operation},
    window,
};

use crate::{
    actions::{self, Action},
    archive::Format,
    jobs::{self, Listing, Location, Operation, Outcome},
    preview::{self, Preview},
    session::PreferenceWriter,
    storage::{self, Appearance, Entry, Layout, Preferences, Sort},
    viewport::Viewport,
};

pub const PROFILE: &str = "https://github.com/deactivated0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Side,
    Below,
}

#[derive(Debug)]
pub struct Pane {
    pub id: u64,
    history: Vec<Location>,
    cursor: usize,
    pub listing: Listing,
    pub layout: Layout,
    pub selected: BTreeSet<PathBuf>,
    anchor: Option<PathBuf>,
    focus_index: Cell<Option<usize>>,
    cancel: Arc<AtomicBool>,
    pub viewports: [Viewport; 4],
    filtered: Option<Vec<usize>>,
    pub search: String,
    pub filter: String,
    pub loading: bool,
    pub error: Option<String>,
    serial: u64,
    dirty: bool,
    reveal: Option<PathBuf>,
}

impl Pane {
    fn new(id: u64, location: Location, layout: Layout) -> Self {
        Self {
            id,
            history: vec![location],
            cursor: 0,
            listing: Listing::default(),
            layout,
            selected: BTreeSet::new(),
            anchor: None,
            focus_index: Cell::new(None),
            cancel: Arc::default(),
            viewports: [Viewport::default(); 4],
            filtered: None,
            search: String::new(),
            filter: String::new(),
            loading: true,
            error: None,
            serial: 0,
            dirty: false,
            reveal: None,
        }
    }

    pub fn location(&self) -> &Location {
        &self.history[self.cursor]
    }

    pub fn can_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_forward(&self) -> bool {
        self.cursor + 1 < self.history.len()
    }

    fn reset(&mut self) {
        self.listing = Listing::default();
        self.selected.clear();
        self.anchor = None;
        self.reset_scroll();
        self.filtered = None;
        self.filter.clear();
        self.reveal = None;
        self.search = match self.location() {
            Location::Search(_, query) => query.clone(),
            _ => String::new(),
        };
    }

    fn navigate(&mut self, location: Location) {
        if *self.location() != location {
            self.history.truncate(self.cursor + 1);
            self.history.push(location);
            self.cursor += 1;
            self.reset();
        }
    }

    fn step(&mut self, back: bool) -> bool {
        if back && self.can_back() {
            self.cursor -= 1;
        } else if !back && self.can_forward() {
            self.cursor += 1;
        } else {
            return false;
        }
        self.reset();
        true
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.listing.entries.iter().chain(
            self.listing
                .ancestors
                .iter()
                .flat_map(|(_, entries)| entries),
        )
    }

    pub fn get(&self, path: &Path) -> Option<&Entry> {
        self.entries().find(|entry| entry.path == path)
    }

    pub fn focus_entry(&self) -> Option<&Entry> {
        let path = self
            .anchor
            .as_ref()
            .filter(|p| self.selected.contains(*p))
            .or_else(|| self.selected.first())?;
        if let Some(entry) = self
            .focus_index
            .get()
            .and_then(|ix| self.listing.entries.get(ix))
            && &entry.path == path
        {
            return Some(entry);
        }
        if let Some((ix, entry)) = self
            .listing
            .entries
            .iter()
            .enumerate()
            .find(|(_, entry)| &entry.path == path)
        {
            self.focus_index.set(Some(ix));
            return Some(entry);
        }
        self.listing
            .ancestors
            .iter()
            .flat_map(|(_, entries)| entries)
            .find(|entry| &entry.path == path)
    }

    pub fn selection_bytes(&self) -> u64 {
        if self.selected.len() == 1 {
            return self
                .focus_entry()
                .filter(|entry| !entry.directory)
                .map_or(0, |entry| entry.len);
        }
        self.entries()
            .filter(|entry| !entry.directory && self.selected.contains(&entry.path))
            .fold(0u64, |total, entry| total.saturating_add(entry.len))
    }

    pub fn effective_layout(&self) -> Layout {
        if *self.location() == Location::Gallery {
            Layout::Grid
        } else {
            self.layout
        }
    }

    pub fn visible(&self) -> impl ExactSizeIterator<Item = &Entry> {
        (0..self.visible_len()).map(move |index| self.entry_at(index))
    }

    pub fn visible_len(&self) -> usize {
        self.filtered
            .as_ref()
            .map_or(self.listing.entries.len(), Vec::len)
    }

    pub fn entry_at(&self, index: usize) -> &Entry {
        &self.listing.entries[self
            .filtered
            .as_ref()
            .map_or(index, |indices| indices[index])]
    }

    fn filter_entries(&mut self) {
        let filter = self.filter.trim().to_lowercase();
        self.filtered = (!filter.is_empty()).then(|| {
            self.listing
                .entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| {
                    entry.name.to_lowercase().contains(&filter).then_some(index)
                })
                .collect()
        });
    }

    fn reset_scroll(&mut self) {
        for viewport in &mut self.viewports {
            viewport.offset = 0.0;
        }
    }
}

#[derive(Debug)]
pub struct Tab {
    pub first: Pane,
    pub second: Option<Pane>,
    pub split: Split,
    pub right_active: bool,
}

impl Tab {
    pub fn active(&self) -> &Pane {
        if self.right_active {
            self.second.as_ref().unwrap_or(&self.first)
        } else {
            &self.first
        }
    }

    fn active_mut(&mut self) -> &mut Pane {
        if self.right_active {
            self.second.as_mut().unwrap_or(&mut self.first)
        } else {
            &mut self.first
        }
    }

    fn other(&self) -> Option<&Pane> {
        if self.right_active {
            Some(&self.first)
        } else {
            self.second.as_ref()
        }
    }

    fn panes(&self) -> impl Iterator<Item = &Pane> {
        std::iter::once(&self.first).chain(self.second.iter())
    }

    fn panes_mut(&mut self) -> impl Iterator<Item = &mut Pane> {
        std::iter::once(&mut self.first).chain(self.second.iter_mut())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    New,
    Menu,
    Context,
    Palette,
    Settings,
    About,
    Form,
    Confirm,
    Tags,
    Properties,
    Errors,
}

#[derive(Debug, Clone)]
pub enum Form {
    Create {
        parent: PathBuf,
        directory: bool,
    },
    Rename(PathBuf),
    Archive {
        paths: Vec<PathBuf>,
        parent: PathBuf,
        format: Format,
    },
    Extract(PathBuf, PathBuf),
    ArchivePreview(PathBuf),
    Tag,
}

impl Form {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Create {
                directory: true, ..
            } => "New folder",
            Self::Create {
                directory: false, ..
            } => "New empty file",
            Self::Rename(_) => "Rename item",
            Self::Archive {
                format: Format::SevenZip,
                ..
            } => "Create 7z archive",
            Self::Archive {
                format: Format::Zip,
                ..
            } => "Create ZIP archive",
            Self::Extract(..) => "Extract archive",
            Self::ArchivePreview(_) => "Open encrypted archive preview",
            Self::Tag => "New tag",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Extract(..) => "New folder name",
            Self::Archive { .. } => "Archive name",
            Self::Tag => "Tag name",
            _ => "Name",
        }
    }

    pub fn button(&self) -> &'static str {
        match self {
            Self::Rename(_) => "Rename",
            Self::Extract(..) => "Extract",
            Self::ArchivePreview(_) => "Open preview",
            _ => "Create",
        }
    }

    pub fn password(&self) -> bool {
        matches!(
            self,
            Self::Extract(..)
                | Self::ArchivePreview(_)
                | Self::Archive {
                    format: Format::SevenZip,
                    ..
                }
        )
    }
}

#[derive(Debug)]
struct Pointer {
    pane: u64,
    path: PathBuf,
    origin: Point,
}

#[derive(Debug, Clone)]
struct Clipboard {
    paths: Vec<PathBuf>,
    moving: bool,
    text: String,
}

#[derive(Debug, Clone)]
pub enum Message {
    Action(Action),
    SwitchTab(usize),
    CloseTab(usize),
    Activate(u64),
    CloseSplit,
    SetLayout(Layout),
    Go(u64, Location),
    ViewSize(u64, usize, Size),
    ViewOffset(u64, usize, f32),
    Context(u64, PathBuf),
    PressItem(u64, PathBuf, Point),
    ReleaseItem(u64, Option<PathBuf>),
    StartDrag,
    CancelPointer,
    AddressChanged(String),
    AddressSubmit,
    QueryChanged(String),
    QuerySubmit,
    FilterChanged(String),
    Show(Panel),
    ClosePanel,
    FormValue(String),
    Secret(String),
    SubmitForm,
    ConfirmDelete,
    Theme(Appearance),
    Sort(Sort),
    ReverseSort,
    FoldersFirst,
    ToggleThumbnails,
    SetPreview(bool),
    Tag(String),
    NewTag,
    RemoveTag(String),
    PaletteInput(String),
    Remap(Action),
    ResetShortcuts,
    BackgroundInput(String),
    ApplyBackground,
    ClearBackground,
    GitHub,
    ArchivePassword,
    PreviewLink(String),
    Keyboard(Key, Modifiers, event::Status),
    Modifiers(Modifiers),
    CloseWindow(window::Id),
    WindowReady(window::Id),
    DragWindow,
    MinimizeWindow,
    MaximizeWindow,
    CloseCurrentWindow,
    ResizeWindow(window::Direction),
    Watched(PathBuf),
    Drop(PathBuf),
    ClearNotice,
    Listed(u64, u64, Result<Listing, String>),
    Previewed(PathBuf, Preview),
    Thumbnails(u64, u64, Vec<(PathBuf, Option<SystemTime>, Option<Handle>)>),
    Background(Result<Handle, String>),
    Done(Result<Outcome, String>),
    Paste(PathBuf, Option<String>),
}

pub struct App {
    pub prefs: Preferences,
    shell_appearance: Option<Appearance>,
    pref_writer: PreferenceWriter,
    pub tabs: Vec<Tab>,
    pub current: usize,
    closed: Vec<Tab>,
    next_id: u64,
    pub panel: Option<Panel>,
    pub form: Option<Form>,
    pub form_value: String,
    pub secret: String,
    pub form_error: String,
    pub palette: String,
    pub remap: Option<Action>,
    pub address: Option<String>,
    pub preview_mode: bool,
    pub preview: Option<(PathBuf, Preview)>,
    loading_preview: Option<PathBuf>,
    pub places: Vec<(&'static str, PathBuf)>,
    pub background: Option<Handle>,
    pub background_input: String,
    pub notice: String,
    pub failures: Vec<String>,
    pub busy: bool,
    pub cut: BTreeSet<PathBuf>,
    thumbs: HashMap<PathBuf, (Option<SystemTime>, Option<Handle>)>,
    thumb_work: HashMap<u64, u64>,
    clipboard: Option<Clipboard>,
    modifiers: Modifiers,
    last_click: Option<(u64, PathBuf, Instant)>,
    pub dragging: bool,
    window: Option<window::Id>,
    pointer: Option<Pointer>,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let loaded = Preferences::load();
        let notice = loaded
            .as_ref()
            .err()
            .map(|err| format!("Preferences could not be read. {err}"))
            .unwrap_or_default();
        let mut prefs = loaded.unwrap_or_default();
        let inputs: Vec<_> = std::env::args_os()
            .skip(1)
            .filter_map(|arg| {
                if arg == "--" {
                    return None;
                }
                let path =
                    if let Some(uri) = arg.to_str().and_then(|arg| arg.strip_prefix("file://")) {
                        storage::key_path(uri)?
                    } else {
                        PathBuf::from(arg)
                    };
                let path = path.canonicalize().ok()?;
                (path.is_dir()).then_some(Location::Directory(path))
            })
            .collect();
        let locations = if inputs.is_empty() {
            prefs
                .tabs
                .iter()
                .take(20)
                .map(|key| {
                    storage::key_path(key)
                        .filter(|path| path.is_dir())
                        .map_or(Location::Home, Location::Directory)
                })
                .collect::<Vec<_>>()
        } else {
            prefs.active_tab = 0;
            inputs
        };
        let locations = if locations.is_empty() {
            vec![Location::Home]
        } else {
            locations
        };
        let tabs: Vec<_> = locations
            .into_iter()
            .enumerate()
            .map(|(index, location)| Tab {
                first: Pane::new(index as u64 + 1, location, prefs.layout),
                second: None,
                split: Split::Side,
                right_active: false,
            })
            .collect();
        let next_id = tabs.len() as u64 + 1;
        let current = prefs.active_tab.min(tabs.len() - 1);
        let background_input = prefs.background.clone();
        let mut app = Self {
            prefs,
            shell_appearance: match std::env::var("FILE_MANAGER_APPEARANCE").as_deref() {
                Ok("light") => Some(Appearance::Light),
                Ok("dark") => Some(Appearance::Dark),
                _ => None,
            },
            pref_writer: PreferenceWriter::default(),
            tabs,
            current,
            closed: Vec::new(),
            next_id,
            panel: None,
            form: None,
            form_value: String::new(),
            secret: String::new(),
            form_error: String::new(),
            palette: String::new(),
            remap: None,
            address: None,
            preview_mode: false,
            preview: None,
            loading_preview: None,
            places: storage::places(),
            background: None,
            background_input,
            notice,
            failures: Vec::new(),
            busy: false,
            cut: BTreeSet::new(),
            thumbs: HashMap::new(),
            thumb_work: HashMap::new(),
            clipboard: None,
            modifiers: Modifiers::empty(),
            last_click: None,
            dragging: false,
            window: None,
            pointer: None,
        };
        let window = window::oldest().and_then(|id| Task::done(Message::WindowReady(id)));
        let mut task = Task::batch([window, app.load(app.pane().id)]);
        if !app.background_input.is_empty() {
            task = Task::batch([task, app.load_background()]);
        }
        (app, task)
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }
    pub fn pane(&self) -> &Pane {
        self.tab().active()
    }
    fn pane_mut(&mut self) -> &mut Pane {
        self.tab_mut().active_mut()
    }
    fn by_id(&self, id: u64) -> Option<&Pane> {
        self.tabs
            .iter()
            .flat_map(Tab::panes)
            .find(|pane| pane.id == id)
    }
    fn by_id_mut(&mut self, id: u64) -> Option<&mut Pane> {
        self.tabs
            .iter_mut()
            .flat_map(Tab::panes_mut)
            .find(|pane| pane.id == id)
    }

    pub fn theme(&self) -> Option<Theme> {
        let appearance = match self.prefs.appearance {
            Appearance::System => self.shell_appearance.unwrap_or(Appearance::System),
            preference => preference,
        };
        match appearance {
            Appearance::System => None,
            Appearance::Light => Some(Theme::Light),
            Appearance::Dark => Some(Theme::Dark),
        }
    }

    pub fn title(&self) -> String {
        format!("{} · File Manager", self.pane().location().title())
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let paths = self
            .tab()
            .panes()
            .filter_map(|pane| pane.location().directory().cloned())
            .collect();
        let drag = self
            .pointer
            .as_ref()
            .filter(|_| !self.dragging)
            .map(|press| {
                let origin = (press.origin.x.to_bits(), press.origin.y.to_bits());
                event::listen_with(movement)
                    .with(origin)
                    .filter_map(|((x, y), position)| {
                        let origin = Point::new(f32::from_bits(x), f32::from_bits(y));
                        (origin.distance(position) > 8.0).then_some(Message::StartDrag)
                    })
            });
        Subscription::batch([
            event::listen_with(listen),
            jobs::watch(paths).map(Message::Watched),
            drag.unwrap_or_else(Subscription::none),
        ])
    }

    pub fn shortcut(&self, action: Action) -> &str {
        self.prefs
            .shortcuts
            .get(action.label())
            .map(String::as_str)
            .unwrap_or_else(|| action.default_key())
    }

    pub fn thumb(&self, entry: &Entry) -> Option<&Handle> {
        self.thumbs
            .get(&entry.path)
            .filter(|(stamp, _)| *stamp == entry.modified)
            .and_then(|(_, handle)| handle.as_ref())
    }

    pub fn tags(&self, path: &Path) -> impl Iterator<Item = &str> {
        (!self.prefs.tags.is_empty())
            .then(|| self.prefs.tags.get(&storage::path_key(path)))
            .flatten()
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    fn save(&mut self) {
        self.prefs.tabs = self
            .tabs
            .iter()
            .map(|tab| {
                tab.first
                    .location()
                    .directory()
                    .map(|path| storage::path_key(path))
                    .unwrap_or_default()
            })
            .collect();
        self.prefs.active_tab = self.current;
        let error = self
            .pref_writer
            .queue(self.prefs.clone())
            .unwrap_or_else(|error| Some(error.to_string()));
        if let Some(error) = error {
            self.notice = format!("Could not save preferences. {error}");
        }
    }

    fn next_pane(&mut self, location: Location, layout: Layout) -> Pane {
        let pane = Pane::new(self.next_id, location, layout);
        self.next_id += 1;
        pane
    }

    fn activate(&mut self, id: u64) {
        let tab = self.tab_mut();
        let right = tab.second.as_ref().is_some_and(|pane| pane.id == id);
        if tab.right_active != right {
            tab.right_active = right;
            self.address = None;
        }
    }

    fn load(&mut self, id: u64) -> Task<Message> {
        let Some(pane) = self.by_id_mut(id) else {
            return Task::none();
        };
        pane.cancel.store(true, Ordering::Relaxed);
        pane.cancel = Arc::default();
        let cancel = pane.cancel.clone();
        pane.serial += 1;
        pane.loading = true;
        pane.dirty = false;
        let serial = pane.serial;
        let location = pane.location().clone();
        let columns = pane.layout == Layout::Columns;
        let hidden = self.prefs.hidden;
        let sort = (
            self.prefs.sort,
            self.prefs.descending,
            self.prefs.directories_first,
        );
        let tags = if matches!(location, Location::Tag(_)) {
            self.prefs.tags.clone()
        } else {
            Default::default()
        };
        let recent = if matches!(location, Location::Recent | Location::Home) {
            self.prefs.recent.clone()
        } else {
            Vec::new()
        };
        jobs::worker(
            move || {
                let mut listing = jobs::listing(location, hidden, columns, tags, recent, &cancel)?;
                if !cancel.load(Ordering::Relaxed) {
                    storage::order(&mut listing.entries, sort.0, sort.1, sort.2);
                    for (_, entries) in &mut listing.ancestors {
                        storage::order(entries, sort.0, sort.1, sort.2);
                    }
                }
                Ok::<_, std::io::Error>(listing)
            },
            move |result| {
                Message::Listed(
                    id,
                    serial,
                    result.and_then(|value| value.map_err(|error| error.to_string())),
                )
            },
        )
    }

    fn load_visible(&mut self) -> Task<Message> {
        let ids: Vec<_> = self.tab().panes().map(|pane| pane.id).collect();
        Task::batch(ids.into_iter().map(|id| self.load(id)))
    }

    fn navigate(&mut self, id: u64, location: Location) -> Task<Message> {
        self.activate(id);
        let Some(pane) = self.by_id_mut(id) else {
            return Task::none();
        };
        pane.navigate(location);
        self.address = None;
        self.panel = None;
        self.preview = None;
        self.loading_preview = None;
        self.save();
        self.load(id)
    }

    fn refresh_preview(&mut self) -> Task<Message> {
        let entry = self.pane().focus_entry();
        let path = (self.prefs.inspector && self.preview_mode)
            .then_some(entry)
            .flatten()
            .filter(|entry| !entry.directory && !entry.symlink)
            .map(|entry| entry.path.clone());
        if let Some(path) = path {
            if self.preview.as_ref().is_some_and(|(key, _)| key == &path)
                || self.loading_preview.as_ref() == Some(&path)
            {
                return Task::none();
            }
            self.request_preview(path, String::new())
        } else {
            self.preview = None;
            self.loading_preview = None;
            Task::none()
        }
    }

    fn request_preview(&mut self, path: PathBuf, password: String) -> Task<Message> {
        self.preview = None;
        self.loading_preview = Some(path.clone());
        let output = path.clone();
        jobs::worker(
            move || preview::load(&path, &password),
            move |result| Message::Previewed(output, result.unwrap_or_else(Preview::None)),
        )
    }

    fn load_thumbnails(&mut self, id: u64) -> Task<Message> {
        let Some(pane) = self.by_id(id) else {
            return Task::none();
        };
        if !self.prefs.thumbnails
            || pane.effective_layout() != Layout::Grid
            || self.thumb_work.contains_key(&id)
        {
            return Task::none();
        }
        let visible = pane.viewports[0].items(Layout::Grid, pane.visible_len());
        let mut items = Vec::new();
        for index in visible {
            let entry = pane.entry_at(index);
            if !entry.directory
                && !entry.symlink
                && preview::is_image(&entry.path)
                && self
                    .thumbs
                    .get(&entry.path)
                    .is_none_or(|(stamp, _)| *stamp != entry.modified)
            {
                items.push((entry.path.clone(), entry.modified));
                if items.len() == 32 {
                    break;
                }
            }
        }
        if items.is_empty() {
            return Task::none();
        }
        let serial = pane.serial;
        let cancel = pane.cancel.clone();
        self.thumb_work.insert(id, serial);
        jobs::worker(
            move || {
                items
                    .into_iter()
                    .take_while(|_| !cancel.load(Ordering::Relaxed))
                    .map(|(path, time)| {
                        let image = preview::picture(&path, 128).ok();
                        (path, time, image)
                    })
                    .collect()
            },
            move |result| Message::Thumbnails(id, serial, result.unwrap_or_default()),
        )
    }

    fn load_background(&self) -> Task<Message> {
        let input = self.background_input.trim().to_owned();
        let path = if let Some(rest) = input.strip_prefix("~/") {
            storage::home().join(rest)
        } else {
            PathBuf::from(input)
        };
        jobs::worker(
            move || preview::picture(&path, 1920),
            |result| {
                Message::Background(result.and_then(|value| value.map_err(|err| err.to_string())))
            },
        )
    }

    fn show_form(&mut self, form: Form, value: String) -> Task<Message> {
        let id = if matches!(form, Form::ArchivePreview(_)) {
            "secret"
        } else {
            "form"
        };
        self.form = Some(form);
        self.form_value = value;
        self.secret.clear();
        self.form_error.clear();
        self.panel = Some(Panel::Form);
        operation::focus(Id::new(id))
    }

    fn new_tab(&mut self, location: Location) -> Task<Message> {
        let pane = self.next_pane(location, self.prefs.layout);
        let id = pane.id;
        self.tabs.insert(
            self.current + 1,
            Tab {
                first: pane,
                second: None,
                split: Split::Side,
                right_active: false,
            },
        );
        self.current += 1;
        self.address = None;
        self.save();
        self.load(id)
    }

    fn select_tab(&mut self, index: usize) -> Task<Message> {
        if index >= self.tabs.len() {
            return Task::none();
        }
        if index != self.current {
            for pane in self.tab_mut().panes_mut() {
                pane.cancel.store(true, Ordering::Relaxed);
                pane.serial += 1;
                pane.loading = false;
            }
        }
        self.current = index;
        self.address = None;
        self.panel = None;
        self.preview = None;
        self.loading_preview = None;
        self.save();
        self.load_visible()
    }

    fn close_tab(&mut self, index: usize) -> Task<Message> {
        if index >= self.tabs.len() {
            return Task::none();
        }
        let tab = self.tabs.remove(index);
        for pane in tab.panes() {
            pane.cancel.store(true, Ordering::Relaxed);
        }
        self.closed.push(tab);
        if self.closed.len() > 15 {
            self.closed.remove(0);
        }
        if self.tabs.is_empty() {
            let pane = self.next_pane(Location::Home, self.prefs.layout);
            self.tabs.push(Tab {
                first: pane,
                second: None,
                split: Split::Side,
                right_active: false,
            });
        }
        let current = if index < self.current {
            self.current - 1
        } else {
            self.current
        };
        self.select_tab(current.min(self.tabs.len() - 1))
    }

    fn split(&mut self, split: Split) -> Task<Message> {
        if self.tab().second.is_some() {
            if self.tab().split != split {
                self.tab_mut().split = split;
                return Task::none();
            }
            return self.close_split();
        }
        let pane = self.next_pane(self.pane().location().clone(), self.prefs.layout);
        let id = pane.id;
        let tab = self.tab_mut();
        tab.split = split;
        tab.second = Some(pane);
        self.load(id)
    }

    fn close_split(&mut self) -> Task<Message> {
        let tab = self.tab_mut();
        tab.right_active = false;
        if let Some(pane) = tab.second.take() {
            pane.cancel.store(true, Ordering::Relaxed);
        }
        self.refresh_preview()
    }

    fn click(&mut self, id: u64, path: PathBuf, context: bool) -> Task<Message> {
        self.activate(id);
        let now = Instant::now();
        let control = self.modifiers.control();
        let shift = self.modifiers.shift();
        let twice = !context
            && !control
            && !shift
            && self
                .last_click
                .as_ref()
                .is_some_and(|(old_id, old_path, old_time)| {
                    *old_id == id
                        && old_path == &path
                        && now.duration_since(*old_time) <= Duration::from_millis(420)
                });
        self.last_click = (!context && !twice).then_some((id, path.clone(), now));
        let pane = self.pane_mut();
        if shift {
            let match_index = |path: &Path| pane.visible().position(|entry| entry.path == path);
            if let Some((start, end)) = pane
                .anchor
                .as_deref()
                .and_then(match_index)
                .zip(match_index(&path))
            {
                let range: Vec<_> = (start.min(end)..=start.max(end))
                    .map(|index| pane.entry_at(index).path.clone())
                    .collect();
                if !control {
                    pane.selected.clear();
                }
                pane.selected.extend(range);
            } else {
                pane.selected.insert(path.clone());
                pane.anchor = Some(path.clone());
            }
        } else if control && !context {
            if !pane.selected.remove(&path) {
                pane.selected.insert(path.clone());
            }
            pane.anchor = Some(path.clone());
        } else if !context || !pane.selected.contains(&path) {
            pane.selected = BTreeSet::from([path.clone()]);
            pane.anchor = Some(path.clone());
        } else {
            pane.anchor = Some(path.clone());
        }
        if context {
            self.panel = Some(Panel::Context);
        } else if twice
            || (pane.layout == Layout::Columns
                && !control
                && !shift
                && pane.location().directory().is_some()
                && pane.get(&path).is_some_and(|entry| entry.directory)
                && pane.location().directory() != Some(&path))
        {
            return self.open_entry();
        }
        self.refresh_preview()
    }

    fn open_entry(&mut self) -> Task<Message> {
        let Some(entry) = self.pane().focus_entry().cloned() else {
            return Task::none();
        };
        if *self.pane().location() == Location::Trash {
            return self.show(Panel::Properties);
        }
        if entry.directory {
            return self.navigate(self.pane().id, Location::Directory(entry.path));
        }
        if Format::of(&entry.path).is_some() && !entry.symlink {
            self.prefs.inspector = true;
            self.preview_mode = true;
            self.save();
            return self.refresh_preview();
        }
        match jobs::open(&entry.path) {
            Ok(()) => {
                self.prefs.remember(&entry.path);
                self.save();
            }
            Err(error) => self.notice = format!("Could not open {}. {error}", entry.name),
        }
        Task::none()
    }

    fn perform(&mut self, operation: Operation) -> Task<Message> {
        if self.busy {
            self.notice = "A file operation is already running.".into();
            return Task::none();
        }
        self.busy = true;
        self.notice = "Working…".into();
        self.failures.clear();
        self.close_panel();
        jobs::worker(move || jobs::apply(operation), Message::Done)
    }

    fn release_item(&mut self, id: u64, path: Option<PathBuf>) -> Task<Message> {
        let Some(press) = self.pointer.take() else {
            return Task::none();
        };
        let dragging = std::mem::take(&mut self.dragging);
        if !dragging {
            if id == press.pane && path.as_ref() == Some(&press.path) {
                return self.click(id, press.path, false);
            }
            return Task::none();
        }
        let (Some(source), Some(target)) = (self.by_id(press.pane), self.by_id(id)) else {
            return Task::none();
        };
        if *source.location() == Location::Trash || *target.location() == Location::Trash {
            return Task::none();
        }
        let parent = if let Some(entry) = path
            .as_ref()
            .and_then(|path| target.get(path))
            .filter(|entry| entry.directory)
        {
            entry.path.clone()
        } else if id != press.pane {
            let Some(folder) = target.location().directory() else {
                return Task::none();
            };
            folder.clone()
        } else {
            return Task::none();
        };
        let paths = if source.selected.contains(&press.path) {
            source.selected.iter().cloned().collect()
        } else {
            vec![press.path]
        };
        let moving = self.modifiers.shift();
        self.activate(id);
        self.last_click = None;
        self.perform(Operation::Transfer {
            paths,
            parent,
            moving,
        })
    }

    fn start_clipboard(&mut self, moving: bool) -> Task<Message> {
        let paths: Vec<_> = self.pane().selected.iter().cloned().collect();
        if paths.is_empty() || *self.pane().location() == Location::Trash {
            return Task::none();
        }
        let text = paths
            .iter()
            .map(|path| format!("file://{}", storage::path_key(path)))
            .collect::<Vec<_>>()
            .join("\n");
        let count = paths.len();
        self.cut = if moving {
            paths.iter().cloned().collect()
        } else {
            BTreeSet::new()
        };
        self.clipboard = Some(Clipboard {
            paths,
            moving,
            text: text.clone(),
        });
        self.notice = if moving {
            format!("{count} ready to move")
        } else {
            format!("{count} copied")
        };
        clipboard::write(text)
    }

    pub fn can(&self, action: Action) -> bool {
        let pane = self.pane();
        let count = pane.selected.len();
        let entry = pane.focus_entry();
        let dir = pane.location().directory().is_some();
        let trash = *pane.location() == Location::Trash;
        let other = self
            .tab()
            .other()
            .and_then(|pane| pane.location().directory())
            .is_some();
        match action {
            Action::Open => count > 0,
            Action::Copy | Action::Cut | Action::Trash => count > 0 && !trash && !self.busy,
            Action::Delete => count > 0 && !self.busy,
            Action::CopyPath | Action::Properties => count > 0,
            Action::Rename => count == 1 && !trash && !self.busy,
            Action::Extract => {
                count == 1
                    && !trash
                    && !self.busy
                    && entry.is_some_and(|entry| {
                        !entry.directory && !entry.symlink && Format::of(&entry.path).is_some()
                    })
            }
            Action::Compress | Action::CompressZip => count > 0 && !trash && !self.busy,
            Action::NewFolder | Action::NewFile | Action::Paste => dir && !self.busy,
            Action::Restore => {
                trash
                    && !self.busy
                    && pane
                        .selected
                        .iter()
                        .any(|path| pane.get(path).is_some_and(|entry| entry.original.is_some()))
            }
            Action::Back => pane.can_back(),
            Action::Forward => pane.can_forward(),
            Action::Up => {
                pane.location()
                    .directory()
                    .and_then(|dir| dir.parent())
                    .is_some()
                    || matches!(pane.location(), Location::Search(..))
            }
            Action::Pin => {
                dir || (!trash && count == 1 && entry.is_some_and(|entry| entry.directory))
            }
            Action::SwitchPane => self.tab().second.is_some(),
            Action::OpenOther | Action::OpenTab => {
                !trash && count == 1 && entry.is_some_and(|entry| entry.directory)
            }
            Action::CopyOther | Action::MoveOther => other && count > 0 && !trash && !self.busy,
            Action::ReopenTab => !self.closed.is_empty(),
            _ => true,
        }
    }

    fn show(&mut self, panel: Panel) -> Task<Message> {
        self.close_panel();
        self.panel = Some(panel);
        if panel == Panel::Palette {
            self.palette.clear();
            operation::focus(Id::new("palette"))
        } else {
            Task::none()
        }
    }

    fn close_panel(&mut self) {
        self.panel = None;
        self.form = None;
        self.secret.clear();
        self.remap = None;
    }

    fn toggle_tag(&mut self, tag: String) -> Task<Message> {
        if *self.pane().location() == Location::Trash {
            return Task::none();
        }
        let keys: Vec<_> = self
            .pane()
            .selected
            .iter()
            .map(|path| storage::path_key(path))
            .collect();
        let removing = keys.iter().all(|key| {
            self.prefs
                .tags
                .get(key)
                .is_some_and(|tags| tags.contains(&tag))
        });
        for key in keys {
            let tags = self.prefs.tags.entry(key.clone()).or_default();
            if removing {
                tags.remove(&tag);
            } else {
                tags.insert(tag.clone());
            }
            if tags.is_empty() {
                self.prefs.tags.remove(&key);
            }
        }
        self.save();
        if matches!(self.pane().location(), Location::Tag(_)) {
            self.load(self.pane().id)
        } else {
            Task::none()
        }
    }

    fn run_action(&mut self, action: Action) -> Task<Message> {
        if !self.can(action) {
            return Task::none();
        }
        if matches!(
            self.panel,
            Some(Panel::New | Panel::Menu | Panel::Context | Panel::Palette)
        ) {
            self.close_panel();
        }
        match action {
            Action::Open => return self.open_entry(),
            Action::NewTab => return self.new_tab(self.pane().location().clone()),
            Action::CloseTab => return self.close_tab(self.current),
            Action::ReopenTab => {
                if let Some(tab) = self.closed.pop() {
                    self.tabs.insert(self.current + 1, tab);
                    return self.select_tab(self.current + 1);
                }
            }
            Action::NextTab => return self.select_tab((self.current + 1) % self.tabs.len()),
            Action::PreviousTab => {
                return self.select_tab((self.current + self.tabs.len() - 1) % self.tabs.len());
            }
            Action::Back | Action::Forward => {
                let pane = self.pane_mut();
                if pane.step(action == Action::Back) {
                    let id = pane.id;
                    self.address = None;
                    self.preview = None;
                    self.loading_preview = None;
                    self.save();
                    return self.load(id);
                }
            }
            Action::Up => {
                let pane = self.pane();
                let up = match pane.location() {
                    Location::Directory(path) => path.parent().map(Path::to_path_buf),
                    Location::Search(path, _) => Some(path.clone()),
                    _ => None,
                };
                if let Some(parent) = up {
                    return self.navigate(pane.id, Location::Directory(parent));
                }
            }
            Action::Refresh => {
                self.preview = None;
                self.loading_preview = None;
                self.thumbs.clear();
                self.places = storage::places();
                return self.load_visible();
            }
            Action::Address => {
                self.address = Some(
                    self.pane()
                        .location()
                        .recursive_root()
                        .to_string_lossy()
                        .into_owned(),
                );
                return operation::focus(Id::new("address"));
            }
            Action::Search => return operation::focus(Id::new("search")),
            Action::Palette => return self.show(Panel::Palette),
            Action::Settings => return self.show(Panel::Settings),
            Action::About => return self.show(Panel::About),
            Action::Properties => return self.show(Panel::Properties),
            Action::Inspector => {
                self.prefs.inspector = !self.prefs.inspector;
                self.save();
                return self.refresh_preview();
            }
            Action::Split => return self.split(Split::Side),
            Action::SplitBelow => return self.split(Split::Below),
            Action::SwitchPane => {
                if let Some(other) = self.tab().other() {
                    self.activate(other.id);
                }
                return self.refresh_preview();
            }
            Action::OpenOther | Action::OpenTab => {
                let Some(entry) = self.pane().focus_entry() else {
                    return Task::none();
                };
                let location = Location::Directory(entry.path.clone());
                if action == Action::OpenTab {
                    return self.new_tab(location);
                }
                if let Some(other) = self.tab().other() {
                    return self.navigate(other.id, location);
                }
                let pane = self.next_pane(location, self.prefs.layout);
                let id = pane.id;
                self.tab_mut().second = Some(pane);
                self.activate(id);
                return self.load(id);
            }
            Action::NewFolder | Action::NewFile => {
                if let Some(parent) = self.pane().location().directory().cloned() {
                    let directory = action == Action::NewFolder;
                    let name = if directory {
                        "New folder"
                    } else {
                        "New file.txt"
                    };
                    return self.show_form(Form::Create { parent, directory }, name.into());
                }
            }
            Action::Rename => {
                if let Some(entry) = self.pane().focus_entry() {
                    return self.show_form(Form::Rename(entry.path.clone()), entry.name.clone());
                }
            }
            Action::Copy | Action::Cut => return self.start_clipboard(action == Action::Cut),
            Action::Paste => {
                if let Some(parent) = self.pane().location().directory().cloned() {
                    return clipboard::read().map(move |text| Message::Paste(parent.clone(), text));
                }
            }
            Action::CopyOther | Action::MoveOther => {
                if let Some(parent) = self
                    .tab()
                    .other()
                    .and_then(|pane| pane.location().directory())
                    .cloned()
                {
                    return self.perform(Operation::Transfer {
                        paths: self.pane().selected.iter().cloned().collect(),
                        parent,
                        moving: action == Action::MoveOther,
                    });
                }
            }
            Action::Trash => {
                return self.perform(Operation::Trash(
                    self.pane().selected.iter().cloned().collect(),
                ));
            }
            Action::Delete => return self.show(Panel::Confirm),
            Action::Restore => {
                let entries: Vec<_> = self
                    .pane()
                    .selected
                    .iter()
                    .filter_map(|path| self.pane().get(path))
                    .filter_map(|entry| Some((entry.path.clone(), entry.original.clone()?)))
                    .collect();
                return self.perform(Operation::Restore(entries));
            }
            Action::SelectAll => {
                let pane = self.pane_mut();
                pane.selected = pane.visible().map(|entry| entry.path.clone()).collect();
                return self.refresh_preview();
            }
            Action::Hidden => {
                self.prefs.hidden = !self.prefs.hidden;
                self.save();
                return self.load_visible();
            }
            Action::Compress | Action::CompressZip => {
                let Some(entry) = self.pane().focus_entry() else {
                    return Task::none();
                };
                let Some(parent) = self
                    .pane()
                    .location()
                    .directory()
                    .map(PathBuf::as_path)
                    .or_else(|| entry.path.parent())
                else {
                    return Task::none();
                };
                let parent = parent.to_path_buf();
                let format = if action == Action::Compress {
                    Format::SevenZip
                } else {
                    Format::Zip
                };
                let name = if self.pane().selected.len() == 1 {
                    entry
                        .path
                        .file_stem()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Archive".into())
                } else {
                    "Archive".into()
                };
                let suggestion = unique(&parent, &name, format.extension());
                return self.show_form(
                    Form::Archive {
                        paths: self.pane().selected.iter().cloned().collect(),
                        parent,
                        format,
                    },
                    suggestion,
                );
            }
            Action::Extract => {
                if let Some(entry) = self.pane().focus_entry()
                    && let Some(parent) = entry.path.parent()
                {
                    let name = entry
                        .path
                        .file_stem()
                        .map(|name| name.to_string_lossy())
                        .unwrap_or_else(|| "Extracted".into());
                    return self.show_form(
                        Form::Extract(entry.path.clone(), parent.to_path_buf()),
                        unique(parent, &name, ""),
                    );
                }
            }
            Action::CopyPath => {
                let text = self
                    .pane()
                    .selected
                    .iter()
                    .map(|path| path.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.notice = "Paths copied".into();
                return clipboard::write(text);
            }
            Action::Pin => {
                let path = self
                    .pane()
                    .focus_entry()
                    .filter(|entry| entry.directory)
                    .map(|entry| &entry.path)
                    .or_else(|| self.pane().location().directory());
                if let Some(path) = path {
                    let key = storage::path_key(path);
                    if self.prefs.pins.contains(&key) {
                        self.prefs.pins.retain(|pin| pin != &key);
                        self.notice = "Folder unpinned".into();
                    } else {
                        self.prefs.pins.push(key);
                        self.notice = "Folder pinned".into();
                    }
                    self.save();
                }
            }
        }
        Task::none()
    }

    fn submit_form(&mut self) -> Task<Message> {
        let Some(form) = self.form.clone() else {
            return Task::none();
        };
        let name = self.form_value.clone();
        let password = self.secret.clone();
        if let Form::ArchivePreview(path) = form {
            self.close_panel();
            self.prefs.inspector = true;
            self.preview_mode = true;
            return self.request_preview(path, password);
        }
        if matches!(form, Form::Tag) {
            let tag = name.trim();
            if tag.is_empty() || tag.chars().count() > 30 || tag.chars().any(char::is_control) {
                self.form_error = "Use 1 to 30 printable characters.".into();
            } else if self
                .prefs
                .tag_names
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(tag))
            {
                self.form_error = "That tag already exists.".into();
            } else {
                self.prefs.tag_names.push(tag.to_owned());
                self.save();
                return self.show(Panel::Tags);
            }
            return Task::none();
        }
        if let Err(error) = storage::leaf(&name) {
            self.form_error = error.to_string();
            return Task::none();
        }
        let operation = match form {
            Form::Create { parent, directory } => Operation::Create {
                parent,
                name,
                directory,
            },
            Form::Rename(source) => {
                let Some(parent) = source.parent() else {
                    return Task::none();
                };
                if source.file_name().is_some_and(|leaf| leaf == name.as_str()) {
                    self.close_panel();
                    return Task::none();
                }
                let destination = parent.join(name);
                Operation::Rename {
                    source,
                    destination,
                }
            }
            Form::Archive {
                paths,
                parent,
                format,
            } => {
                let filename = if name.to_ascii_lowercase().ends_with(format.extension()) {
                    name
                } else {
                    format!("{name}{}", format.extension())
                };
                Operation::Compress {
                    paths,
                    destination: parent.join(filename),
                    format,
                    password,
                }
            }
            Form::Extract(source, parent) => Operation::Extract {
                source,
                destination: parent.join(name),
                password,
            },
            Form::ArchivePreview(_) | Form::Tag => return Task::none(),
        };
        self.perform(operation)
    }

    fn keyboard(&mut self, key: Key, modifiers: Modifiers, status: event::Status) -> Task<Message> {
        let Some(chord) = actions::chord(key.clone(), modifiers) else {
            return Task::none();
        };
        if let Some(action) = self.remap.take() {
            if chord == "Escape" {
                return Task::none();
            }
            if chord == "Backspace" {
                self.prefs
                    .shortcuts
                    .insert(action.label().into(), String::new());
            } else if let Some(other) = Action::ALL
                .into_iter()
                .find(|other| *other != action && self.shortcut(*other) == chord)
            {
                self.notice = format!("{chord} is already assigned to {}.", other.label());
                return Task::none();
            } else if matches!(key, Key::Character(_))
                && !modifiers.control()
                && !modifiers.alt()
                && !modifiers.logo()
            {
                self.notice = "Use Ctrl, Alt, Super, or a named key for this shortcut.".into();
                return Task::none();
            } else {
                self.prefs.shortcuts.insert(action.label().into(), chord);
            }
            self.save();
            return Task::none();
        }
        if chord == "Escape" {
            if self.panel.is_some() {
                self.close_panel();
            } else if self.address.take().is_none() {
                self.pane_mut().selected.clear();
                self.cut.clear();
                if self.clipboard.as_ref().is_some_and(|clip| clip.moving) {
                    self.clipboard = None;
                }
                return self.refresh_preview();
            }
            return Task::none();
        }
        if self.panel.is_some() || (status == event::Status::Captured && !modifiers.alt()) {
            return Task::none();
        }
        if let Some(action) = Action::ALL
            .into_iter()
            .find(|action| self.shortcut(*action) == chord)
        {
            return self.run_action(action);
        }
        if matches!(
            chord.as_str(),
            "Up" | "Down" | "Shift+Up" | "Shift+Down" | "Home" | "End"
        ) {
            let pane = self.pane();
            let count = pane.visible_len();
            if count == 0 {
                return Task::none();
            }
            let current = pane
                .focus_entry()
                .and_then(|target| pane.visible().position(|entry| entry.path == target.path));
            let stride = pane.viewports[0].columns(pane.effective_layout());
            let next = match chord.as_str() {
                "Home" => 0,
                "End" => count - 1,
                "Up" | "Shift+Up" => current.map_or(0, |index| index.saturating_sub(stride)),
                _ => current.map_or(0, |index| (index + stride).min(count - 1)),
            };
            let id = pane.id;
            let path = pane.entry_at(next).path.clone();
            let scroll = pane.viewports[0].reveal(pane.effective_layout(), next);
            self.last_click = None;
            let action = self.click(id, path, false);
            return Task::batch([action, scroll.map_or_else(Task::none, |y| scroll_to(id, y))]);
        }
        Task::none()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Action(action) => return self.run_action(action),
            Message::SwitchTab(index) => return self.select_tab(index),
            Message::CloseTab(index) => return self.close_tab(index),
            Message::Activate(id) => {
                self.activate(id);
                return self.refresh_preview();
            }
            Message::CloseSplit => return self.close_split(),
            Message::SetLayout(layout) => {
                let pane = self.pane_mut();
                if pane.layout == layout {
                    return Task::none();
                }
                let load_columns = pane.location().directory().is_some()
                    && (pane.layout == Layout::Columns || layout == Layout::Columns);
                let id = pane.id;
                pane.layout = layout;
                pane.reset_scroll();
                self.prefs.layout = layout;
                self.save();
                let work = if load_columns {
                    self.load(id)
                } else {
                    self.load_thumbnails(id)
                };
                return Task::batch([work, scroll_to(id, 0.0)]);
            }
            Message::Go(id, location) => return self.navigate(id, location),
            Message::ViewSize(id, slot, size) => {
                if let Some(pane) = self.by_id_mut(id) {
                    pane.viewports[slot].size = size;
                    if slot == 0 {
                        return self.load_thumbnails(id);
                    }
                }
            }
            Message::ViewOffset(id, slot, y) => {
                if let Some(pane) = self.by_id_mut(id) {
                    let layout = if slot == 0 {
                        pane.effective_layout()
                    } else {
                        Layout::Columns
                    };
                    let view = &mut pane.viewports[slot];
                    let previous = (view.offset / crate::viewport::row_height(layout)) as usize;
                    view.offset = y;
                    if slot == 0 && (y / crate::viewport::row_height(layout)) as usize != previous {
                        return self.load_thumbnails(id);
                    }
                }
            }
            Message::PressItem(pane, path, origin) => {
                self.pointer = Some(Pointer { pane, path, origin });
                self.dragging = false;
            }
            Message::ReleaseItem(id, target) => return self.release_item(id, target),
            Message::StartDrag => {
                if self.pointer.is_some() {
                    self.dragging = true;
                }
            }
            Message::CancelPointer => {
                self.pointer = None;
                self.dragging = false;
            }
            Message::Context(id, path) => return self.click(id, path, true),
            Message::AddressChanged(value) => self.address = Some(value),
            Message::AddressSubmit => {
                if let Some(address) = self.address.clone() {
                    match jobs::valid_directory(&address, &self.pane().location().recursive_root())
                    {
                        Ok(path) => {
                            return self.navigate(self.pane().id, Location::Directory(path));
                        }
                        Err(error) => self.notice = format!("Could not open location. {error}"),
                    }
                }
            }
            Message::QueryChanged(value) => self.pane_mut().search = value,
            Message::QuerySubmit => {
                let pane = self.pane();
                let query = pane.search.trim();
                if let Some(tag) = query.strip_prefix("tag:")
                    && let Some(tag) = self
                        .prefs
                        .tag_names
                        .iter()
                        .find(|name| name.eq_ignore_ascii_case(tag.trim()))
                {
                    return self.navigate(pane.id, Location::Tag(tag.clone()));
                }
                if !query.is_empty() {
                    return self.navigate(
                        pane.id,
                        Location::Search(pane.location().recursive_root(), query.into()),
                    );
                } else if let Location::Search(root, _) = pane.location() {
                    return self.navigate(pane.id, Location::Directory(root.clone()));
                }
            }
            Message::FilterChanged(value) => {
                let pane = self.pane_mut();
                pane.filter = value;
                pane.filter_entries();
                pane.reset_scroll();
                pane.selected.clear();
                pane.anchor = None;
                let id = pane.id;
                return Task::batch([
                    self.load_thumbnails(id),
                    self.refresh_preview(),
                    scroll_to(id, 0.0),
                ]);
            }
            Message::Show(panel) => return self.show(panel),
            Message::ClosePanel => self.close_panel(),
            Message::FormValue(value) => {
                self.form_value = value;
                self.form_error.clear();
            }
            Message::Secret(value) => self.secret = value,
            Message::SubmitForm => return self.submit_form(),
            Message::ConfirmDelete => {
                if self.panel == Some(Panel::Confirm) {
                    return self.perform(Operation::Delete {
                        paths: self.pane().selected.iter().cloned().collect(),
                        in_trash: *self.pane().location() == Location::Trash,
                    });
                }
            }
            Message::Theme(appearance) => {
                self.prefs.appearance = appearance;
                self.save();
            }
            Message::Sort(value) => {
                self.prefs.sort = value;
                return self.resort();
            }
            Message::ReverseSort => {
                self.prefs.descending = !self.prefs.descending;
                return self.resort();
            }
            Message::FoldersFirst => {
                self.prefs.directories_first = !self.prefs.directories_first;
                return self.resort();
            }
            Message::ToggleThumbnails => {
                self.prefs.thumbnails = !self.prefs.thumbnails;
                self.save();
                return self.load_thumbnails(self.pane().id);
            }
            Message::SetPreview(value) => {
                self.preview_mode = value;
                return self.refresh_preview();
            }
            Message::Tag(tag) => return self.toggle_tag(tag),
            Message::NewTag => return self.show_form(Form::Tag, String::new()),
            Message::RemoveTag(tag) => {
                self.prefs.tag_names.retain(|item| *item != tag);
                for tags in self.prefs.tags.values_mut() {
                    tags.remove(&tag);
                }
                self.prefs.tags.retain(|_, tags| !tags.is_empty());
                self.save();
                return self.load_visible();
            }
            Message::PaletteInput(value) => self.palette = value,
            Message::Remap(action) => self.remap = Some(action),
            Message::ResetShortcuts => {
                self.prefs.shortcuts.clear();
                self.remap = None;
                self.save();
            }
            Message::BackgroundInput(input) => self.background_input = input,
            Message::ApplyBackground => {
                if !self.background_input.trim().is_empty() {
                    return self.load_background();
                }
            }
            Message::ClearBackground => {
                self.background = None;
                self.background_input.clear();
                self.prefs.background.clear();
                self.save();
            }
            Message::ArchivePassword => return self.archive_password(),
            Message::PreviewLink(link) => {
                if (link.starts_with("https://") || link.starts_with("http://"))
                    && let Err(error) = jobs::open(&link)
                {
                    self.notice = format!("Could not open link. {error}");
                }
            }
            Message::GitHub => {
                if let Err(error) = jobs::open(PROFILE) {
                    self.notice = error.to_string();
                }
            }
            Message::Keyboard(key, modifiers, status) => {
                return self.keyboard(key, modifiers, status);
            }
            Message::Modifiers(modifiers) => self.modifiers = modifiers,
            Message::WindowReady(id) => self.window = Some(id),
            Message::DragWindow => {
                if let Some(id) = self.window {
                    return window::drag(id);
                }
            }
            Message::MinimizeWindow => {
                if let Some(id) = self.window {
                    return window::minimize(id, true);
                }
            }
            Message::MaximizeWindow => {
                if let Some(id) = self.window {
                    return window::toggle_maximize(id);
                }
            }
            Message::ResizeWindow(direction) => {
                if let Some(id) = self.window {
                    return window::drag_resize(id, direction);
                }
            }
            Message::CloseCurrentWindow => {
                if let Some(id) = self.window {
                    return self.update(Message::CloseWindow(id));
                }
            }
            Message::CloseWindow(id) => {
                if !self.busy {
                    let flushed = self.pref_writer.flush();
                    return Task::future(async move {
                        let _ = flushed.await;
                    })
                    .then(move |_| window::close(id));
                }
                self.notice = "Wait for the current file operation to finish.".into();
            }
            Message::Watched(path) => {
                let ids: Vec<_> = self
                    .tab()
                    .panes()
                    .filter(|pane| pane.location().directory() == Some(&path))
                    .map(|pane| pane.id)
                    .collect();
                let mut tasks = Vec::new();
                for id in ids {
                    if let Some(pane) = self.by_id_mut(id) {
                        if pane.loading {
                            pane.dirty = true;
                        } else {
                            tasks.push(self.load(id));
                        }
                    }
                }
                return Task::batch(tasks);
            }
            Message::Drop(path) => {
                if let Some(parent) = self.pane().location().directory().cloned() {
                    return self.perform(Operation::Transfer {
                        paths: vec![path],
                        parent,
                        moving: false,
                    });
                }
            }
            Message::ClearNotice => {
                if !self.busy {
                    self.notice.clear();
                    self.failures.clear();
                }
            }
            Message::Listed(id, serial, result) => {
                let pane = self
                    .tabs
                    .iter_mut()
                    .flat_map(Tab::panes_mut)
                    .find(|pane| pane.id == id && pane.serial == serial);
                if let Some(pane) = pane {
                    pane.loading = false;
                    if pane.dirty {
                        return self.load(id);
                    }
                    let advance_columns = pane.listing.ancestors.is_empty()
                        && result
                            .as_ref()
                            .is_ok_and(|listing| !listing.ancestors.is_empty());
                    let mut scroll = None;
                    match result {
                        Ok(listing) => {
                            pane.error = None;
                            pane.listing = listing;
                            pane.focus_index.set(None);
                            pane.filter_entries();
                            if pane.selected.len() <= 8 {
                                let stale: Vec<_> = pane
                                    .selected
                                    .iter()
                                    .filter(|path| pane.get(path).is_none())
                                    .cloned()
                                    .collect();
                                for path in stale {
                                    pane.selected.remove(&path);
                                }
                            } else {
                                let current: BTreeSet<_> =
                                    pane.entries().map(|entry| entry.path.clone()).collect();
                                pane.selected.retain(|path| current.contains(path));
                            }
                            let reveal = pane.reveal.take().and_then(|path| {
                                let index = pane.visible().position(|entry| entry.path == path)?;
                                Some((path, index))
                            });
                            if let Some((reveal, index)) = reveal {
                                pane.selected = BTreeSet::from([reveal.clone()]);
                                pane.anchor = Some(reveal);
                                scroll = pane.viewports[0].reveal(pane.effective_layout(), index);
                                if let Some(y) = scroll {
                                    pane.viewports[0].offset = y;
                                }
                            }
                        }
                        Err(error) => pane.error = Some(error),
                    }
                    let scroll_columns = if advance_columns {
                        operation::snap_to_end(Id::from(format!("columns-{id}")))
                    } else {
                        Task::none()
                    };
                    return Task::batch([
                        self.load_thumbnails(id),
                        self.refresh_preview(),
                        scroll_columns,
                        scroll.map_or_else(Task::none, |y| scroll_to(id, y)),
                    ]);
                }
            }
            Message::Previewed(path, preview) => {
                if self.loading_preview.as_ref() == Some(&path) {
                    self.loading_preview = None;
                    self.preview = Some((path, preview));
                }
            }
            Message::Thumbnails(id, serial, items) => {
                self.thumb_work.remove(&id);
                let active = self.tab().panes().any(|pane| pane.id == id);
                if active
                    && self.by_id(id).is_some_and(|pane| pane.serial == serial)
                    && !items.is_empty()
                {
                    if self.thumbs.len() + items.len() > 320 {
                        let active: BTreeSet<_> = self
                            .tab()
                            .panes()
                            .flat_map(|pane| {
                                pane.viewports[0]
                                    .items(pane.effective_layout(), pane.visible_len())
                                    .map(|index| pane.entry_at(index).path.clone())
                            })
                            .collect();
                        self.thumbs.retain(|path, _| active.contains(path));
                    }
                    self.thumbs.extend(
                        items
                            .into_iter()
                            .map(|(path, time, image)| (path, (time, image))),
                    );
                    return self.load_thumbnails(id);
                }
                if active && self.by_id(id).is_some_and(|pane| pane.serial != serial) {
                    return self.load_thumbnails(id);
                }
            }
            Message::Background(result) => match result {
                Ok(handle) => {
                    self.background = Some(handle);
                    self.prefs.background = self.background_input.trim().into();
                    self.save();
                    self.notice = "Background updated".into();
                }
                Err(error) => self.notice = format!("Could not load the background. {error}"),
            },
            Message::Done(result) => {
                self.busy = false;
                match result {
                    Ok(outcome) => {
                        for (from, to) in &outcome.remaps {
                            self.remap_locations(from, to);
                        }
                        if let Some(clip) = &mut self.clipboard
                            && clip.moving
                        {
                            clip.paths.retain(|path| {
                                !outcome.remaps.iter().any(|(from, _)| from == path)
                            });
                            self.cut = clip.paths.iter().cloned().collect();
                        }
                        if let Some(path) = outcome.output {
                            for pane in self.tab_mut().panes_mut() {
                                if pane
                                    .location()
                                    .directory()
                                    .is_some_and(|parent| path.parent() == Some(parent.as_path()))
                                {
                                    pane.reveal = Some(path.clone());
                                }
                            }
                        }
                        self.failures = outcome.failures;
                        self.notice = match (outcome.count, self.failures.len()) {
                            (1, 0) => "Done · 1 item".into(),
                            (count, 0) => format!("Done · {count} items"),
                            (0, 1) => self.failures[0].clone(),
                            (count, errors) => {
                                format!("{count} completed · {errors} could not be processed")
                            }
                        };
                        self.save();
                    }
                    Err(error) => self.notice = error,
                }
                return self.load_visible();
            }
            Message::Paste(parent, text) => {
                if let Some(text) = text {
                    let (paths, moving) = if let Some(clip) = &self.clipboard
                        && clip.text == text
                    {
                        (clip.paths.clone(), clip.moving)
                    } else {
                        (
                            text.lines()
                                .filter_map(|line| {
                                    if let Some(uri) =
                                        line.trim_end_matches('\r').strip_prefix("file://")
                                    {
                                        storage::key_path(uri)
                                    } else {
                                        let path = PathBuf::from(line);
                                        path.is_absolute().then_some(path)
                                    }
                                })
                                .take(10_000)
                                .collect::<Vec<_>>(),
                            false,
                        )
                    };
                    if !paths.is_empty() {
                        return self.perform(Operation::Transfer {
                            paths,
                            parent,
                            moving,
                        });
                    }
                }
                self.notice = "Clipboard has no local files.".into();
            }
        }
        Task::none()
    }

    fn resort(&mut self) -> Task<Message> {
        self.save();
        for pane in self.tab_mut().panes_mut() {
            pane.reset_scroll();
        }
        let scrolls: Vec<_> = self
            .tab()
            .panes()
            .map(|pane| scroll_to(pane.id, 0.0))
            .collect();
        Task::batch([Task::batch(scrolls), self.load_visible()])
    }

    fn remap_locations(&mut self, from: &Path, to: &Path) {
        self.prefs.remap_paths(from, to);
        for pane in self
            .tabs
            .iter_mut()
            .chain(self.closed.iter_mut())
            .flat_map(Tab::panes_mut)
        {
            for location in &mut pane.history {
                if let Location::Directory(path) | Location::Search(path, _) = location
                    && let Ok(suffix) = path.strip_prefix(from)
                {
                    *path = if suffix.as_os_str().is_empty() {
                        to.to_path_buf()
                    } else {
                        to.join(suffix)
                    };
                }
            }
        }
    }

    pub fn archive_password(&mut self) -> Task<Message> {
        if let Some(entry) = self.pane().focus_entry() {
            return self.show_form(Form::ArchivePreview(entry.path.clone()), String::new());
        }
        Task::none()
    }
}

fn unique(parent: &Path, stem: &str, ext: &str) -> String {
    let name = format!("{stem}{ext}");
    if parent.join(&name).symlink_metadata().is_err() {
        return name;
    }
    for suffix in 2..10_000 {
        let name = format!("{stem} ({suffix}){ext}");
        if parent.join(&name).symlink_metadata().is_err() {
            return name;
        }
    }
    name
}

fn listen(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            modifiers,
            repeat: false,
            ..
        }) => Some(Message::Keyboard(
            if modifiers.shift() { key } else { modified_key },
            modifiers,
            status,
        )),
        Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
            Some(Message::Modifiers(modifiers))
        }
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::CancelPointer),
        Event::Window(window::Event::Opened { .. }) => Some(Message::WindowReady(id)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseWindow(id)),
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Drop(path)),
        _ => None,
    }
}

fn movement(event: Event, _: event::Status, _: window::Id) -> Option<Point> {
    match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => Some(position),
        _ => None,
    }
}

fn scroll_to(id: u64, y: f32) -> Task<Message> {
    operation::scroll_to(
        Id::from(format!("files-{id}-0")),
        operation::AbsoluteOffset {
            x: None,
            y: Some(y),
        },
    )
}
