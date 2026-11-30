use iced::{
    Subscription, Task,
    futures::{
        SinkExt, StreamExt,
        channel::{mpsc, oneshot},
        executor::{ThreadPool, ThreadPoolBuilder},
    },
};
use notify::{EventKind, RecursiveMode, Watcher};
use std::{
    collections::BTreeMap,
    fs, io,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    archive,
    storage::{self, Entry},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Directory(PathBuf),
    Search(PathBuf, String),
    Tag(String),
    Home,
    Recent,
    Gallery,
    Drives,
    Trash,
}

impl Location {
    pub fn title(&self) -> String {
        match self {
            Self::Directory(path) => {
                if *path == storage::home() {
                    "Home folder".into()
                } else {
                    storage::basename(path)
                }
            }
            Self::Search(_, search) => format!("Search: {search}"),
            Self::Tag(tag) => tag.clone(),
            Self::Home => "Home".into(),
            Self::Recent => "Recent".into(),
            Self::Gallery => "Gallery".into(),
            Self::Drives => "Storage".into(),
            Self::Trash => "Trash".into(),
        }
    }

    pub fn directory(&self) -> Option<&PathBuf> {
        match self {
            Self::Directory(path) => Some(path),
            _ => None,
        }
    }

    pub fn recursive_root(&self) -> PathBuf {
        match self {
            Self::Directory(path) | Self::Search(path, _) => path.clone(),
            _ => storage::home(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub ancestors: Vec<(PathBuf, Vec<Entry>)>,
    pub volumes: Vec<storage::Volume>,
    pub warning: Option<String>,
}

pub fn listing(
    location: Location,
    hidden: bool,
    columns: bool,
    tags: BTreeMap<String, std::collections::BTreeSet<String>>,
    recent: Vec<String>,
    cancel: &AtomicBool,
) -> io::Result<Listing> {
    let mut result = Listing::default();
    let keys = |keys: Vec<String>| -> Vec<Entry> {
        keys.into_iter()
            .filter_map(|key| Entry::read(storage::key_path(&key)?).ok())
            .collect()
    };
    result.entries = match location {
        Location::Directory(path) => {
            if columns && path != storage::home() {
                let home = storage::home();
                let in_home = path.starts_with(&home);
                let mut ancestors: Vec<_> = path
                    .ancestors()
                    .skip(1)
                    .take_while(|parent| !in_home || parent.starts_with(&home))
                    .take(3)
                    .map(|parent| {
                        (
                            parent.to_path_buf(),
                            storage::list(parent, hidden, cancel).unwrap_or_default(),
                        )
                    })
                    .collect();
                ancestors.reverse();
                result.ancestors = ancestors;
            }
            storage::list(&path, hidden, cancel)?
        }
        Location::Search(root, query) => {
            let (found, limited) = storage::search(&root, &query, hidden, cancel);
            if limited {
                result.warning = Some("Showing the first 10,000 matches. Refine the search for more specific results.".into());
            }
            found
        }
        Location::Tag(tag) => keys(
            tags.into_iter()
                .filter_map(|(key, values)| values.contains(&tag).then_some(key))
                .collect(),
        ),
        Location::Recent | Location::Home => keys(recent),
        Location::Gallery => {
            let home = storage::home();
            let root = storage::places()
                .into_iter()
                .find(|(label, _)| *label == "Pictures")
                .map(|(_, path)| path)
                .unwrap_or(home);
            let images = walkdir::WalkDir::new(root)
                .min_depth(1)
                .follow_root_links(true)
                .into_iter()
                .filter_entry(|item| hidden || !storage::is_hidden(item.path()));
            images
                .take_while(|_| !cancel.load(Ordering::Relaxed))
                .filter_map(Result::ok)
                .filter(|item| item.file_type().is_file() && crate::preview::is_image(item.path()))
                .take(2000)
                .filter_map(|item| Entry::read(item.into_path()).ok())
                .collect()
        }
        Location::Drives => {
            result.volumes = storage::volumes();
            Vec::new()
        }
        Location::Trash => storage::trash_items(),
    };
    Ok(result)
}

#[derive(Debug)]
pub enum Operation {
    Create {
        parent: PathBuf,
        name: String,
        directory: bool,
    },
    Rename {
        source: PathBuf,
        destination: PathBuf,
    },
    Transfer {
        paths: Vec<PathBuf>,
        parent: PathBuf,
        moving: bool,
    },
    Trash(Vec<PathBuf>),
    Delete {
        paths: Vec<PathBuf>,
        in_trash: bool,
    },
    Restore(Vec<(PathBuf, PathBuf)>),
    Compress {
        paths: Vec<PathBuf>,
        destination: PathBuf,
        format: archive::Format,
        password: String,
    },
    Extract {
        source: PathBuf,
        destination: PathBuf,
        password: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub count: usize,
    pub output: Option<PathBuf>,
    pub remaps: Vec<(PathBuf, PathBuf)>,
    pub failures: Vec<String>,
}

pub fn apply(operation: Operation) -> Outcome {
    let mut result = Outcome::default();
    let mut record = |path: &std::path::Path, status: io::Result<Option<PathBuf>>| match status {
        Ok(output) => {
            result.count += 1;
            result.output = output;
        }
        Err(error) => result
            .failures
            .push(format!("{}: {error}", storage::basename(path))),
    };
    match operation {
        Operation::Create {
            parent,
            name,
            directory,
        } => record(
            &parent,
            storage::create(&parent, &name, directory).map(Some),
        ),
        Operation::Rename {
            source,
            destination,
        } => {
            let status = storage::rename(&source, &destination);
            if status.is_ok() {
                result.remaps.push((source.clone(), destination.clone()));
            }
            record(&source, status.map(|()| Some(destination)));
        }
        Operation::Transfer {
            paths,
            parent,
            moving,
        } => {
            for source in storage::contained(paths) {
                let status = storage::transfer(&source, &parent, moving);
                if moving && let Ok(path) = &status {
                    result.remaps.push((source.clone(), path.clone()));
                }
                record(&source, status.map(Some));
            }
        }
        Operation::Trash(paths) => {
            for path in storage::contained(paths) {
                record(&path, storage::trash(&path).map(|()| None));
            }
        }
        Operation::Delete { paths, in_trash } => {
            for path in storage::contained(paths) {
                let status = if in_trash {
                    storage::purge(&path)
                } else {
                    storage::remove(&path)
                };
                record(&path, status.map(|()| None));
            }
        }
        Operation::Restore(paths) => {
            for (path, original) in paths {
                record(&path, storage::restore(&path, &original).map(|()| None));
            }
        }
        Operation::Compress {
            paths,
            destination,
            format,
            password,
        } => record(
            &destination,
            archive::create(&paths, &destination, format, &password)
                .map(|()| Some(destination.clone())),
        ),
        Operation::Extract {
            source,
            destination,
            password,
        } => record(
            &source,
            archive::extract(&source, &destination, &password).map(|()| Some(destination)),
        ),
    }
    if result.count != 1 {
        result.output = None;
    }
    result
}

pub fn worker<O: Send + 'static, Message: Send + 'static>(
    work: impl FnOnce() -> O + Send + 'static,
    map: impl FnOnce(Result<O, String>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = oneshot::channel();
            static WORKERS: LazyLock<Result<ThreadPool, String>> = LazyLock::new(|| {
                ThreadPoolBuilder::new()
                    .pool_size(3)
                    .name_prefix("fm-io-")
                    .create()
                    .map_err(|error| error.to_string())
            });
            let pool = WORKERS.as_ref().map_err(Clone::clone)?;
            pool.spawn_ok(async move {
                let _ = tx.send(work());
            });
            rx.await
                .map_err(|_| "A background operation ended unexpectedly.".into())
        },
        map,
    )
}

pub fn open(path: impl AsRef<std::ffi::OsStr>) -> io::Result<()> {
    let mut child = Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn watch(mut paths: Vec<PathBuf>) -> Subscription<PathBuf> {
    paths.sort_unstable();
    paths.dedup();
    if paths.is_empty() {
        Subscription::none()
    } else {
        Subscription::run_with(WatchPaths(paths), watch_stream)
    }
}

#[derive(Hash)]
struct WatchPaths(Vec<PathBuf>);

fn watch_stream(paths: &WatchPaths) -> impl iced::futures::Stream<Item = PathBuf> + use<> {
    let paths = paths.0.clone();
    iced::stream::channel(8, async move |mut output| {
        let (mut sender, mut events) = mpsc::channel(16);
        let directories = paths.clone();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            for path in event.paths {
                if path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(".file-manager-"))
                {
                    continue;
                }
                for directory in &directories {
                    if path == *directory || path.parent() == Some(directory.as_path()) {
                        let _ = sender.try_send(directory.clone());
                    }
                }
            }
        });
        let Ok(mut watcher) = watcher else { return };
        for path in paths {
            let _ = watcher.watch(&path, RecursiveMode::NonRecursive);
        }
        while let Some(path) = events.next().await {
            if output.send(path).await.is_err() {
                break;
            }
        }
    })
}

pub fn valid_directory(value: &str, base: &std::path::Path) -> io::Result<PathBuf> {
    let path = if value == "~" {
        storage::home()
    } else if let Some(rest) = value.strip_prefix("~/") {
        storage::home().join(rest)
    } else if let Some(uri) = value.strip_prefix("file://") {
        storage::key_path(uri).ok_or_else(|| io::Error::other("Enter a local file URI."))?
    } else {
        base.join(value)
    };
    let path = fs::canonicalize(path)?;
    if !path.is_dir() {
        return Err(io::Error::other("The location is not a folder."));
    }
    Ok(path)
}
