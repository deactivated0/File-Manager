use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
    fs::{self, File, FileTimes, Metadata, OpenOptions},
    io::{self, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

use chrono::{DateTime, Local};
use rustix::fs::{CWD, RenameFlags, renameat_with, statvfs};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    Grid,
    List,
    Compact,
    Columns,
}

impl Layout {
    pub const ALL: [Self; 4] = [Self::Grid, Self::List, Self::Compact, Self::Columns];
    pub fn label(self) -> &'static str {
        match self {
            Self::Grid => "Grid",
            Self::List => "List",
            Self::Compact => "Compact",
            Self::Columns => "Columns",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    Name,
    Modified,
    Size,
    Kind,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Name, Self::Modified, Self::Size, Self::Kind];
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Modified => "Modified",
            Self::Size => "Size",
            Self::Kind => "Type",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub appearance: Appearance,
    pub layout: Layout,
    pub hidden: bool,
    pub inspector: bool,
    pub thumbnails: bool,
    pub sort: Sort,
    pub descending: bool,
    pub directories_first: bool,
    pub pins: Vec<String>,
    pub tags: BTreeMap<String, BTreeSet<String>>,
    pub tag_names: Vec<String>,
    pub recent: Vec<String>,
    pub shortcuts: BTreeMap<String, String>,
    pub background: String,
    pub tabs: Vec<String>,
    pub active_tab: usize,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            layout: Layout::Grid,
            hidden: false,
            inspector: false,
            thumbnails: true,
            sort: Sort::Name,
            descending: false,
            directories_first: true,
            pins: Vec::new(),
            tags: BTreeMap::new(),
            tag_names: ["Personal", "Work", "Photos", "Important"]
                .map(str::to_owned)
                .into(),
            recent: Vec::new(),
            shortcuts: BTreeMap::new(),
            background: String::new(),
            tabs: Vec::new(),
            active_tab: 0,
        }
    }
}

impl Preferences {
    pub fn load() -> io::Result<Self> {
        match fs::read(config_file()) {
            Ok(data) => serde_json::from_slice(&data).map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let file = config_file();
        let dir = file.parent().expect("preferences have a parent directory");
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.write_all(b"\n")?;
        tmp.as_file().sync_all()?;
        tmp.persist(file).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn remember(&mut self, path: &Path) {
        let key = path_key(path);
        self.recent.retain(|existing| existing != &key);
        self.recent.insert(0, key);
        self.recent.truncate(60);
    }

    pub fn remap_paths(&mut self, old: &Path, new: &Path) {
        let remap = |key: &mut String| {
            if let Some(path) = key_path(key)
                && let Ok(suffix) = path.strip_prefix(old)
            {
                *key = path_key(&if suffix.as_os_str().is_empty() {
                    new.to_path_buf()
                } else {
                    new.join(suffix)
                });
            }
        };
        self.pins.iter_mut().for_each(remap);
        self.recent.iter_mut().for_each(remap);
        self.tags = std::mem::take(&mut self.tags).into_iter().fold(
            BTreeMap::new(),
            |mut tags, (mut key, values)| {
                remap(&mut key);
                tags.entry(key).or_insert_with(BTreeSet::new).extend(values);
                tags
            },
        );
    }
}

fn xdg_dir(variable: &str, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home().join(default))
}

fn config_file() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config").join("file-manager/preferences.json")
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn places() -> Vec<(&'static str, PathBuf)> {
    let home = home();
    let aliases = fs::read_to_string(xdg_dir("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs"))
        .unwrap_or_default();
    [
        ("Desktop", "DESKTOP"),
        ("Documents", "DOCUMENTS"),
        ("Downloads", "DOWNLOAD"),
        ("Pictures", "PICTURES"),
        ("Music", "MUSIC"),
        ("Videos", "VIDEOS"),
    ]
    .into_iter()
    .filter_map(|(label, key)| {
        let name = format!("XDG_{key}_DIR");
        let path = aliases
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(variable, _)| *variable == name)
            .and_then(|(_, value)| value.strip_prefix('"')?.strip_suffix('"'))
            .map(|value| match value.strip_prefix("$HOME/") {
                Some(relative) => home.join(relative),
                None => PathBuf::from(value.replace("\\\"", "\"").replace("\\\\", "\\")),
            })
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(label));
        (path != home && path.is_dir()).then_some((label, path))
    })
    .collect()
}

pub fn path_key(path: &Path) -> String {
    let mut encoded = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub fn key_path(encoded: &str) -> Option<PathBuf> {
    let mut bytes = encoded.as_bytes().iter().copied();
    let mut decoded = Vec::with_capacity(encoded.len());
    while let Some(byte) = bytes.next() {
        decoded.push(if byte == b'%' {
            (char::from(bytes.next()?).to_digit(16)? * 16
                + char::from(bytes.next()?).to_digit(16)?) as u8
        } else {
            byte
        });
    }
    let path = PathBuf::from(OsString::from_vec(decoded));
    if path.is_absolute() && !path.as_os_str().as_bytes().contains(&0) {
        Some(path)
    } else {
        None
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub directory: bool,
    pub symlink: bool,
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub mode: u32,
    pub original: Option<PathBuf>,
}

impl Entry {
    pub fn read(path: PathBuf) -> io::Result<Self> {
        let metadata = path.symlink_metadata()?;
        let symlink = metadata.is_symlink();
        Ok(Self {
            directory: metadata.is_dir() || (symlink && path.is_dir()),
            name: basename(&path),
            len: metadata.len(),
            modified: metadata.modified().ok(),
            mode: metadata.permissions().mode(),
            path,
            symlink,
            original: None,
        })
    }

    pub fn extension(&self) -> String {
        if self.directory {
            return String::new();
        }
        self.path
            .extension()
            .and_then(OsStr::to_str)
            .unwrap_or_default()
            .to_ascii_lowercase()
    }

    pub fn kind(&self) -> String {
        if self.symlink {
            return "Symbolic link".into();
        }
        if self.directory {
            return "Folder".into();
        }
        let ext = self.extension();
        if ext.is_empty() {
            "File".into()
        } else {
            format!("{} file", ext.to_uppercase())
        }
    }
}

pub fn basename(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_bytes().starts_with(b"."))
}

pub fn list(path: &Path, hidden: bool, cancel: &AtomicBool) -> io::Result<Vec<Entry>> {
    Ok(fs::read_dir(path)?
        .take_while(|_| !cancel.load(Ordering::Relaxed))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|name| name.as_bytes().starts_with(b".file-manager-"))
                && (hidden || !is_hidden(path))
        })
        .filter_map(|path| Entry::read(path).ok())
        .collect())
}

pub fn search(root: &Path, query: &str, hidden: bool, cancel: &AtomicBool) -> (Vec<Entry>, bool) {
    let mut items = Vec::new();
    let query = query.to_lowercase();
    let files = WalkDir::new(root)
        .min_depth(1)
        .follow_root_links(true)
        .into_iter()
        .filter_entry(|entry| {
            !entry.file_name().as_bytes().starts_with(b".file-manager-")
                && (hidden || !is_hidden(entry.path()))
        });
    for file in files
        .take_while(|_| !cancel.load(Ordering::Relaxed))
        .filter_map(Result::ok)
    {
        if file
            .file_name()
            .to_string_lossy()
            .to_lowercase()
            .contains(&query)
        {
            if items.len() == 10_000 {
                return (items, true);
            }
            if let Ok(entry) = Entry::read(file.into_path()) {
                items.push(entry);
            }
        }
    }
    (items, false)
}

pub fn order(entries: &mut [Entry], by: Sort, descending: bool, directories_first: bool) {
    entries.sort_by_cached_key(|entry| {
        let group = directories_first && !entry.directory;
        let name = entry.name.to_lowercase();
        let value = match by {
            Sort::Name => (None, 0, String::new()),
            Sort::Modified => (entry.modified, 0, String::new()),
            Sort::Size => (None, entry.len, String::new()),
            Sort::Kind => (None, 0, entry.extension()),
        };
        (group, value, name)
    });
    if descending {
        let folders = entries.partition_point(|entry| directories_first && entry.directory);
        entries[..folders].reverse();
        entries[folders..].reverse();
    }
}

pub fn date(value: Option<SystemTime>) -> String {
    value
        .map(|value| {
            DateTime::<Local>::from(value)
                .format("%Y-%m-%d  %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "Unknown".into())
}

pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    for unit in ["KiB", "MiB", "GiB", "TiB", "PiB"] {
        value /= 1024.0;
        if value < 1024.0 || unit == "PiB" {
            return format!("{value:.1} {unit}");
        }
    }
    unreachable!()
}

pub fn leaf(name: &str) -> io::Result<&OsStr> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter a single file or folder name.",
        ));
    }
    Ok(OsStr::new(name))
}

pub fn create(parent: &Path, name: &str, directory: bool) -> io::Result<PathBuf> {
    let path = parent.join(leaf(name)?);
    if directory {
        fs::create_dir(&path)?;
    } else {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
    }
    Ok(path)
}

pub fn rename(source: &Path, destination: &Path) -> io::Result<()> {
    renameat_with(CWD, source, CWD, destination, RenameFlags::NOREPLACE).map_err(io::Error::from)
}

fn unsupported_kind(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!("Unsupported file type: {}", path.display()),
    )
}

fn copy_metadata(file: &File, metadata: &Metadata) -> io::Result<()> {
    let mut times = FileTimes::new();
    if let Ok(modified) = metadata.modified() {
        times = times.set_modified(modified);
    }
    if let Ok(accessed) = metadata.accessed() {
        times = times.set_accessed(accessed);
    }
    file.set_times(times)?;
    file.set_permissions(fs::Permissions::from_mode(metadata.mode() & 0o777))
}

fn copy_tree(source: &Path, dest: &Path) -> io::Result<()> {
    let metadata = source.symlink_metadata()?;
    if metadata.is_symlink() {
        return symlink(fs::read_link(source)?, dest);
    }
    if metadata.is_file() {
        let mut old = open_regular(source)?;
        let mut new = OpenOptions::new().write(true).create_new(true).open(dest)?;
        io::copy(&mut old, &mut new)?;
        return copy_metadata(&new, &metadata);
    }
    if !metadata.is_dir() {
        return Err(unsupported_kind(source));
    }
    fs::create_dir(dest)?;
    for child in fs::read_dir(source)? {
        let child = child?;
        copy_tree(&child.path(), &dest.join(child.file_name()))?;
    }
    copy_metadata(&File::open(dest)?, &metadata)
}

pub fn open_regular(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = File::options()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW).bits() as i32)
        .open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(unsupported_kind(path))
    }
}

pub fn remove(path: &Path) -> io::Result<()> {
    if path.symlink_metadata()?.is_dir() {
        let actual = path.canonicalize()?;
        if mounts().iter().any(|mount| mount.path.starts_with(&actual)) {
            return Err(io::Error::other("The folder contains a mounted volume."));
        }
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn contained(input: Vec<PathBuf>) -> Vec<PathBuf> {
    let unique: BTreeSet<_> = input.into_iter().collect();
    unique
        .iter()
        .filter(|path| {
            !path
                .ancestors()
                .skip(1)
                .any(|parent| unique.contains(parent))
        })
        .cloned()
        .collect()
}

pub fn transfer(source: &Path, target_dir: &Path, moving: bool) -> io::Result<PathBuf> {
    let metadata = source.symlink_metadata()?;
    let source_name = source.file_name().ok_or_else(|| unsupported_kind(source))?;
    let target_dir = target_dir.canonicalize()?;
    let dest = target_dir.join(source_name);
    if metadata.is_dir() && target_dir.starts_with(source.canonicalize()?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "A folder cannot contain itself.",
        ));
    }
    if moving {
        match rename(source, &dest) {
            Ok(()) => return Ok(dest),
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => (),
            Err(error) => return Err(error),
        }
    }
    let stage = tempfile::Builder::new()
        .prefix(".file-manager-copy-")
        .tempdir_in(&target_dir)?;
    let staged = stage.path().join("item");
    copy_tree(source, &staged)?;
    rename(&staged, &dest)?;
    if moving && let Err(error) = remove(source) {
        return Err(io::Error::other(format!(
            "Copy saved at {}. Could not finish removing the source: {error}",
            dest.display()
        )));
    }
    Ok(dest)
}

#[derive(Debug, Clone)]
pub struct Volume {
    pub path: PathBuf,
    pub label: String,
    pub filesystem: String,
    pub capacity: u64,
    pub available: u64,
}

#[derive(Debug, Clone)]
struct Mount {
    path: PathBuf,
    kind: String,
}

fn mounts() -> Vec<Mount> {
    let data = fs::read("/proc/self/mountinfo").unwrap_or_default();
    data.split(|byte| *byte == b'\n')
        .filter_map(|line| {
            let fields: Vec<_> = line.split(|byte| *byte == b' ').collect();
            let divider = fields.iter().position(|field| *field == b"-")?;
            let path = fields.get(4)?;
            let mut decoded = Vec::new();
            let mut i = 0;
            while i < path.len() {
                if path[i] == b'\\' && i + 3 < path.len() {
                    let octal = std::str::from_utf8(&path[i + 1..i + 4]).ok()?;
                    decoded.push(u8::from_str_radix(octal, 8).ok()?);
                    i += 4;
                } else {
                    decoded.push(path[i]);
                    i += 1;
                }
            }
            Some(Mount {
                path: PathBuf::from(OsString::from_vec(decoded)),
                kind: String::from_utf8_lossy(fields.get(divider + 1)?).into_owned(),
            })
        })
        .collect()
}

pub fn volumes() -> Vec<Volume> {
    let mut seen = BTreeSet::new();
    let mut results: Vec<_> = mounts()
        .into_iter()
        .filter(|mount| {
            mount.path == Path::new("/")
                || (!mount.path.starts_with("/etc")
                    && !mount.path.starts_with("/usr")
                    && (mount.path.starts_with("/run/media")
                        || mount.path.starts_with("/media")
                        || mount.path.starts_with("/mnt")
                        || mount.path == Path::new("/home")
                        || matches!(mount.kind.as_str(), "nfs" | "nfs4" | "cifs" | "fuse.sshfs")))
        })
        .filter(|mount| seen.insert(mount.path.clone()))
        .map(|mount| {
            let (capacity, available) = statvfs(&mount.path)
                .map(|stats| {
                    (
                        stats.f_blocks.saturating_mul(stats.f_frsize),
                        stats.f_bavail.saturating_mul(stats.f_frsize),
                    )
                })
                .unwrap_or_default();
            let label = if mount.path == Path::new("/") {
                "System volume".into()
            } else {
                basename(&mount.path)
            };
            Volume {
                path: mount.path,
                label,
                capacity,
                available,
                filesystem: mount.kind,
            }
        })
        .collect();
    results.sort_by(|left, right| left.path.cmp(&right.path));
    results
}

fn home_trash() -> PathBuf {
    xdg_dir("XDG_DATA_HOME", ".local/share").join("Trash")
}

fn private_directory(path: &Path) -> io::Result<Metadata> {
    use std::os::unix::fs::DirBuilderExt;
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error),
    }
    private_metadata(path)
}

fn private_metadata(path: &Path) -> io::Result<Metadata> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_dir()
        || metadata.uid() != rustix::process::getuid().as_raw()
        || metadata.permissions().mode() & 0o077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Trash directory must be private and owned by the current user.",
        ));
    }
    Ok(metadata)
}

fn volume_trash(mount: &Path) -> Vec<PathBuf> {
    let uid = rustix::process::getuid().as_raw();
    let shared = mount.join(".Trash");
    let mut options = Vec::new();
    if shared
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_dir() && meta.mode() & 0o1000 != 0)
    {
        options.push(shared.join(uid.to_string()));
    }
    options.push(mount.join(format!(".Trash-{uid}")));
    options
}

fn setup_trash(root: &Path) -> io::Result<()> {
    private_directory(root)?;
    private_directory(&root.join("files"))?;
    private_directory(&root.join("info"))?;
    Ok(())
}

pub fn trash(source: &Path) -> io::Result<()> {
    let name = source.file_name().ok_or_else(|| unsupported_kind(source))?;
    let parent = source
        .parent()
        .ok_or_else(|| unsupported_kind(source))?
        .canonicalize()?;
    let source = parent.join(name);
    let metadata = source.symlink_metadata()?;
    let local = home_trash();
    if source.starts_with(&local) || local.starts_with(&source) {
        return Err(io::Error::other(
            "The Trash directory cannot be moved into itself.",
        ));
    }
    fs::create_dir_all(local.parent().expect("home trash has a parent"))?;
    setup_trash(&local)?;
    let (root, stored) = if local.metadata()?.dev() == metadata.dev() {
        (local, path_key(&source))
    } else {
        let mount = mounts()
            .into_iter()
            .filter(|mount| {
                source.starts_with(&mount.path)
                    && mount
                        .path
                        .metadata()
                        .is_ok_and(|meta| meta.dev() == metadata.dev())
            })
            .max_by_key(|mount| mount.path.components().count())
            .ok_or_else(|| io::Error::other("Cannot locate this volume's Trash."))?;
        if source == mount.path {
            return Err(io::Error::other("A mount point cannot be placed in Trash."));
        }
        let root = volume_trash(&mount.path)
            .into_iter()
            .find(|candidate| setup_trash(candidate).is_ok())
            .ok_or_else(|| io::Error::other("This volume has no writable Trash."))?;
        if source.starts_with(&root) || root.starts_with(&source) {
            return Err(io::Error::other(
                "The Trash directory cannot be moved into itself.",
            ));
        }
        (
            root,
            path_key(
                source
                    .strip_prefix(&mount.path)
                    .expect("source is on mount"),
            ),
        )
    };
    let contents = format!(
        "[Trash Info]\nPath={stored}\nDeletionDate={}\n",
        Local::now().format("%Y-%m-%dT%H:%M:%S")
    );
    let info_dir = root.join("info");
    for attempt in 0..10_000 {
        let mut id = if attempt == 0 && name.as_bytes().len() <= 235 {
            name.to_owned()
        } else {
            let prefix = &name.as_bytes()[..name.as_bytes().len().min(220)];
            let mut bytes = prefix.to_vec();
            bytes.extend(format!(".{attempt}").bytes());
            OsString::from_vec(bytes)
        };
        let dest = root.join("files").join(&id);
        id.push(".trashinfo");
        let info = info_dir.join(id);
        let mut record = tempfile::NamedTempFile::new_in(&info_dir)?;
        record.write_all(contents.as_bytes())?;
        record.as_file().sync_all()?;
        match record.persist_noclobber(&info) {
            Ok(_) => (),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.error),
        }
        match rename(&source, &dest) {
            Ok(()) => return Ok(()),
            Err(error) => {
                fs::remove_file(&info)?;
                if error.kind() != io::ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
        }
    }
    Err(io::Error::other("No available entry name in Trash."))
}

fn trash_info(item: &Path) -> Option<PathBuf> {
    if item.parent()?.file_name()? != "files" {
        return None;
    }
    let mut filename = item.file_name()?.to_owned();
    filename.push(".trashinfo");
    Some(item.parent()?.parent()?.join("info").join(filename))
}

pub fn trash_items() -> Vec<Entry> {
    let mut roots = BTreeMap::from([(home_trash(), None)]);
    for mount in mounts() {
        for root in volume_trash(&mount.path) {
            if private_metadata(&root).is_ok() {
                roots.insert(root, Some(mount.path.clone()));
            }
        }
    }
    let mut items = Vec::new();
    for (root, mount) in roots {
        if private_metadata(&root).is_err()
            || private_metadata(&root.join("files")).is_err()
            || private_metadata(&root.join("info")).is_err()
        {
            continue;
        }
        let Ok(children) = fs::read_dir(root.join("files")) else {
            continue;
        };
        for child in children.filter_map(Result::ok) {
            let Ok(mut entry) = Entry::read(child.path()) else {
                continue;
            };
            if let Some(info) = trash_info(&entry.path)
                && let Ok(contents) = fs::read_to_string(info)
                && let Some(encoded) = contents.lines().find_map(|line| line.strip_prefix("Path="))
            {
                entry.original = if encoded.starts_with('/') {
                    key_path(encoded)
                } else {
                    mount.as_ref().and_then(|mount| {
                        let decoded = key_path(&format!("/{encoded}"))?;
                        let relative = decoded.strip_prefix("/").ok()?;
                        relative
                            .components()
                            .all(|part| matches!(part, Component::Normal(_)))
                            .then(|| mount.join(relative))
                    })
                };
                if let Some(original) = &entry.original {
                    entry.name = basename(original);
                }
            }
            items.push(entry);
        }
    }
    items
}

pub fn restore(item: &Path, original: &Path) -> io::Result<()> {
    let info = trash_info(item).ok_or_else(|| io::Error::other("Missing Trash metadata."))?;
    rename(item, original)?;
    if let Err(error) = fs::remove_file(info)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(io::Error::other(format!(
            "Item restored. Could not remove Trash metadata: {error}"
        )));
    }
    Ok(())
}

pub fn purge(item: &Path) -> io::Result<()> {
    remove(item)?;
    if let Some(info) = trash_info(item)
        && let Err(error) = fs::remove_file(info)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    Ok(())
}

impl std::fmt::Display for Sort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_local_paths_round_trip_arbitrary_linux_names() {
        let path = PathBuf::from(OsString::from_vec(b"/sample/% text#.\xff".to_vec()));
        assert_eq!(key_path(&path_key(&path)), Some(path));
        assert_eq!(key_path("/bad%"), None);
        assert_eq!(key_path("relative"), None);
    }

    #[test]
    fn transfers_keep_symlinks_and_never_replace_a_destination() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        fs::create_dir_all(&source)?;
        fs::create_dir_all(&target)?;
        fs::write(source.join("notes"), b"notes")?;
        symlink("notes", source.join("alias"))?;
        assert!(transfer(&source, &source, false).is_err());
        let copied = transfer(&source, &target, false)?;
        assert_eq!(fs::read(copied.join("notes"))?, b"notes");
        assert_eq!(fs::read_link(copied.join("alias"))?, Path::new("notes"));
        assert_eq!(
            transfer(&source, &target, true).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(source.join("notes"))?, b"notes");
        Ok(())
    }

    #[test]
    fn move_keeps_the_existing_target_intact_on_conflict() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let first = create(temp.path(), "first", false)?;
        let second = create(temp.path(), "second", false)?;
        fs::write(&first, b"first")?;
        fs::write(&second, b"second")?;
        assert!(rename(&first, &second).is_err());
        assert_eq!(fs::read(&first)?, b"first");
        assert_eq!(fs::read(&second)?, b"second");
        assert!(leaf("../bad").is_err());
        assert!(leaf(".").is_err());
        Ok(())
    }
}
