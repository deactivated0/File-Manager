use crate::{archive, storage};
use iced::widget::{image::Handle, markdown};
use std::{
    io::{self, BufReader, Read},
    path::Path,
};

#[derive(Debug, Clone)]
pub enum Preview {
    Image(Handle),
    Markdown(Vec<markdown::Item>),
    Text(String),
    None(String),
}

pub fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico")
    )
}

pub fn picture(path: &Path, width: u32) -> io::Result<Handle> {
    let mut reader = image::ImageReader::new(BufReader::new(storage::open_regular(path)?))
        .with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(io::Error::other)?;
    let thumbnail = image.thumbnail(width, width).into_rgba8();
    Ok(Handle::from_rgba(
        thumbnail.width(),
        thumbnail.height(),
        thumbnail.into_raw(),
    ))
}

pub fn load(path: &Path, password: &str) -> Preview {
    if archive::Format::of(path).is_some() {
        return match archive::contents(path, password) {
            Ok(list) => Preview::Text(list),
            Err(error) => Preview::None(format!("Archive preview unavailable. {error}")),
        };
    }
    if is_image(path) {
        return picture(path, 1024)
            .map(Preview::Image)
            .unwrap_or_else(|error| Preview::None(format!("Image preview unavailable. {error}")));
    }
    let result = (|| -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        storage::open_regular(path)?
            .take(65_537)
            .read_to_end(&mut data)?;
        Ok(data)
    })();
    if let Ok(mut data) = result {
        let truncated = data.len() > 65_536;
        data.truncate(65_536);
        if !data.contains(&0) {
            if let Err(error) = std::str::from_utf8(&data)
                && error.error_len().is_none()
                && truncated
            {
                data.truncate(error.valid_up_to());
            }
            if let Ok(mut contents) = String::from_utf8(data)
                && !contents
                    .chars()
                    .take(512)
                    .any(|ch| ch.is_control() && !matches!(ch, '\r' | '\n' | '\t'))
            {
                if truncated {
                    contents.push_str("\n\nPreview limited to 64 KiB.");
                }
                let ext = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or_default();
                if ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown") {
                    return Preview::Markdown(markdown::parse(&contents).take(600).collect());
                }
                return Preview::Text(contents);
            }
        }
    }
    Preview::None("Preview is unavailable for this file type.".into())
}
