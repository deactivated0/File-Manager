use crate::storage;
use sevenz_rust2::{
    ArchiveEntry, ArchiveReader, ArchiveWriter, EncoderMethod, Password,
    encoder_options::AesEncoderOptions,
};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
};
use walkdir::WalkDir;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX_ENTRIES: usize = 200_000;
const MAX_EXPANDED: u64 = 64 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    SevenZip,
    Zip,
}

impl Format {
    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "7z" => Some(Self::SevenZip),
            "zip" => Some(Self::Zip),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::SevenZip => ".7z",
            Self::Zip => ".zip",
        }
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn member_path(name: &str, directory: bool) -> io::Result<PathBuf> {
    let name = if directory {
        name.trim_end_matches('/')
    } else {
        name
    };
    if name.is_empty() || name.contains(['\\', '\0', ':']) || name.split('/').count() > 128 {
        return Err(invalid(format!("Invalid archive path: {name:?}")));
    }
    let mut path = PathBuf::new();
    for part in name.split('/') {
        if matches!(part, "" | "." | "..") {
            return Err(invalid(format!("Invalid archive path: {name:?}")));
        }
        path.push(part);
    }
    Ok(path)
}

fn seven_reader(path: &Path, password: &str) -> io::Result<ArchiveReader<BufReader<File>>> {
    let mut reader = ArchiveReader::new_with_memory_limit(
        BufReader::new(storage::open_regular(path)?),
        Password::new(password),
        256 * 1024,
    )
    .map_err(io::Error::other)?;
    reader.set_thread_count(2);
    Ok(reader)
}

pub fn contents(path: &Path, password: &str) -> io::Result<String> {
    let mut output = String::new();
    let total;
    match Format::of(path) {
        Some(Format::SevenZip) => {
            let reader = seven_reader(path, password)?;
            let entries = &reader.archive().files;
            total = entries.len();
            for item in entries.iter().take(300) {
                output.push_str(item.name());
                if item.is_directory() && !item.name().ends_with('/') {
                    output.push('/');
                }
                output.push('\n');
            }
        }
        Some(Format::Zip) => {
            let archive = ZipArchive::new(BufReader::new(storage::open_regular(path)?))
                .map_err(io::Error::other)?;
            total = archive.len();
            for name in archive.file_names().take(300) {
                output.push_str(name);
                output.push('\n');
            }
        }
        None => return Err(invalid("Choose a .7z or .zip archive.")),
    }
    if total > 300 {
        output.push_str(&format!("\nShowing 300 of {total} entries."));
    }
    if total == 0 {
        output.push_str("Empty archive");
    }
    Ok(output)
}

struct Source {
    path: PathBuf,
    name: String,
    directory: bool,
}

fn sources(selected: &[PathBuf]) -> io::Result<Vec<Source>> {
    let mut sources = Vec::new();
    let mut seen = BTreeSet::new();
    for root in storage::contained(selected.to_vec()) {
        let parent = root
            .parent()
            .ok_or_else(|| invalid("The filesystem root cannot be archived."))?;
        for item in WalkDir::new(&root)
            .follow_root_links(false)
            .sort_by_file_name()
        {
            let item = item.map_err(io::Error::other)?;
            if !item.file_type().is_file() && !item.file_type().is_dir() {
                return Err(invalid(format!(
                    "Archive input must be a regular file or folder: {}",
                    item.path().display()
                )));
            }
            if sources.len() == MAX_ENTRIES {
                return Err(invalid("Selection has too many archive entries."));
            }
            let name = item
                .path()
                .strip_prefix(parent)
                .ok()
                .and_then(Path::to_str)
                .ok_or_else(|| invalid("Archive input names must be valid UTF-8."))?
                .to_owned();
            let directory = item.file_type().is_dir();
            let key = member_path(&name, directory)?;
            if !seen.insert(key) {
                return Err(invalid(format!(
                    "Multiple inputs map to {name:?} in the archive."
                )));
            }
            sources.push(Source {
                path: item.into_path(),
                name,
                directory,
            });
        }
    }
    if sources.is_empty() {
        return Err(invalid("Select files or folders to archive."));
    }
    Ok(sources)
}

pub fn create(
    selected: &[PathBuf],
    destination: &Path,
    format: Format,
    password: &str,
) -> io::Result<()> {
    let items = sources(selected)?;
    let parent = destination
        .parent()
        .ok_or_else(|| invalid("Choose an archive destination."))?
        .canonicalize()?;
    for path in selected {
        if path.symlink_metadata()?.is_dir() && parent.starts_with(path.canonicalize()?) {
            return Err(invalid(
                "Save the archive outside the folders being archived.",
            ));
        }
    }
    let mut stage = tempfile::Builder::new()
        .prefix(".file-manager-archive-")
        .tempfile_in(parent)?;
    match format {
        Format::SevenZip => {
            let mut writer = ArchiveWriter::new(stage.as_file_mut()).map_err(io::Error::other)?;
            if !password.is_empty() {
                writer.set_content_methods(vec![
                    AesEncoderOptions::new(Password::new(password)).into(),
                    EncoderMethod::LZMA2.into(),
                ]);
            }
            for item in items {
                let metadata = if item.directory {
                    ArchiveEntry::new_directory(&item.name)
                } else {
                    ArchiveEntry::new_file(&item.name)
                };
                let file = (!item.directory)
                    .then(|| storage::open_regular(&item.path).map(BufReader::new))
                    .transpose()?;
                writer
                    .push_archive_entry(metadata, file)
                    .map_err(io::Error::other)?;
            }
            writer.finish()?;
        }
        Format::Zip => {
            let mut writer = ZipWriter::new(stage.as_file_mut());
            for item in items {
                let options =
                    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
                if item.directory {
                    writer
                        .add_directory(format!("{}/", item.name), options)
                        .map_err(io::Error::other)?;
                } else {
                    let mut file = BufReader::new(storage::open_regular(&item.path)?);
                    let options =
                        options.large_file(file.get_ref().metadata()?.len() >= u32::MAX.into());
                    writer
                        .start_file(item.name, options)
                        .map_err(io::Error::other)?;
                    io::copy(&mut file, &mut writer)?;
                }
            }
            writer.finish().map_err(io::Error::other)?;
        }
    }
    stage.as_file().sync_all()?;
    stage
        .persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}

#[derive(Default)]
struct Manifest {
    entries: BTreeSet<PathBuf>,
    bytes: u64,
}

impl Manifest {
    fn add(&mut self, name: &str, directory: bool, size: u64) -> io::Result<PathBuf> {
        let path = member_path(name, directory)?;
        self.bytes = self
            .bytes
            .checked_add(size)
            .ok_or_else(|| invalid("Archive size overflow."))?;
        if self.bytes > MAX_EXPANDED || self.entries.len() >= MAX_ENTRIES {
            return Err(invalid("Extraction limit is 64 GiB or 200,000 entries."));
        }
        if !self.entries.insert(path.clone()) {
            return Err(invalid(format!("Duplicate archive path: {name:?}")));
        }
        Ok(path)
    }
}

fn write_member(
    root: &Path,
    path: &Path,
    directory: bool,
    size: u64,
    input: &mut dyn Read,
) -> io::Result<()> {
    let output = root.join(path);
    if directory {
        return fs::create_dir_all(output);
    }
    let parent = output
        .parent()
        .ok_or_else(|| invalid("Missing archive item parent."))?;
    fs::create_dir_all(parent)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    let count = io::copy(&mut input.take(size.saturating_add(1)), &mut output)?;
    if count != size {
        return Err(invalid("Archive member did not match its declared size."));
    }
    Ok(())
}

pub fn extract(source: &Path, destination: &Path, password: &str) -> io::Result<()> {
    let parent = destination
        .parent()
        .ok_or_else(|| invalid("Choose an extraction destination."))?;
    if destination.symlink_metadata().is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Extraction folder already exists.",
        ));
    }
    let stage = tempfile::Builder::new()
        .prefix(".file-manager-extract-")
        .tempdir_in(parent)?;
    let mut manifest = Manifest::default();
    match Format::of(source) {
        Some(Format::SevenZip) => {
            let mut reader = seven_reader(source, password)?;
            for item in &reader.archive().files {
                let mode = (item.windows_attributes() >> 16) & 0o170000;
                if item.is_anti_item()
                    || item.windows_attributes() & 0x400 != 0
                    || !matches!(mode, 0 | 0o100000 | 0o040000)
                {
                    return Err(invalid(format!(
                        "Unsupported archive entry type: {:?}",
                        item.name()
                    )));
                }
                manifest.add(item.name(), item.is_directory(), item.size())?;
            }
            reader
                .for_each_entries(|item, data| {
                    let path = member_path(item.name(), item.is_directory())?;
                    write_member(stage.path(), &path, item.is_directory(), item.size(), data)?;
                    Ok(true)
                })
                .map_err(io::Error::other)?;
        }
        Some(Format::Zip) => {
            let mut reader = ZipArchive::new(BufReader::new(storage::open_regular(source)?))
                .map_err(io::Error::other)?;
            for index in 0..reader.len() {
                let mut item = reader.by_index(index).map_err(io::Error::other)?;
                let mode = item.unix_mode().unwrap_or_default() & 0o170000;
                if !matches!(mode, 0 | 0o100000 | 0o040000) {
                    return Err(invalid(format!(
                        "Unsupported archive entry type: {:?}",
                        item.name()
                    )));
                }
                let (directory, size) = (item.is_dir(), item.size());
                let path = manifest.add(item.name(), directory, size)?;
                write_member(stage.path(), &path, directory, size, &mut item)?;
            }
        }
        None => return Err(invalid("Choose a .7z or .zip archive.")),
    }
    storage::rename(stage.path(), destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_round_trip_nested_files_and_empty_directories() -> io::Result<()> {
        for (format, password) in [
            (Format::SevenZip, ""),
            (Format::SevenZip, "fixture-password"),
            (Format::Zip, ""),
        ] {
            let temp = tempfile::tempdir()?;
            let input = temp.path().join("Project files");
            fs::create_dir_all(input.join("notes/empty"))?;
            fs::write(input.join("notes/README.md"), "Hello, world!\n")?;
            fs::write(input.join("notes/blank"), "")?;
            let archive = temp.path().join(format!("backup{}", format.extension()));
            create(&[input], &archive, format, password)?;
            assert!(contents(&archive, password)?.contains("Project files/notes/README.md"));
            if !password.is_empty() {
                let wrong = temp.path().join("wrong");
                assert!(extract(&archive, &wrong, "bad-password").is_err());
                assert!(!wrong.exists());
            }
            let dest = temp.path().join("restored");
            extract(&archive, &dest, password)?;
            assert_eq!(
                fs::read(dest.join("Project files/notes/README.md"))?,
                b"Hello, world!\n"
            );
            assert_eq!(
                fs::metadata(dest.join("Project files/notes/blank"))?.len(),
                0
            );
            assert!(dest.join("Project files/notes/empty").is_dir());
            assert_eq!(
                extract(&archive, &dest, password).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_paths_leave_no_partial_extraction() -> io::Result<()> {
        use std::io::Write;
        let temp = tempfile::tempdir()?;
        let archive = temp.path().join("invalid.zip");
        let mut zip = ZipWriter::new(File::create(&archive)?);
        zip.start_file("valid.txt", SimpleFileOptions::default())?;
        zip.write_all(b"valid")?;
        zip.start_file("../unwanted", SimpleFileOptions::default())?;
        zip.write_all(b"unexpected")?;
        zip.finish()?;
        let dest = temp.path().join("output");
        assert!(extract(&archive, &dest, "").is_err());
        assert!(!dest.exists());
        assert!(!temp.path().join("unwanted").exists());
        assert_eq!(fs::read_dir(temp.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn archive_creation_preserves_existing_destination() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let input = temp.path().join("test.txt");
        fs::write(&input, b"input")?;
        let dest = temp.path().join("test.7z");
        fs::write(&dest, b"existing")?;
        assert_eq!(
            create(&[input], &dest, Format::SevenZip, "")
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(dest)?, b"existing");
        Ok(())
    }
}
