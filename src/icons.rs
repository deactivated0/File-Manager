use iced::widget::svg::Handle;
use std::{collections::HashMap, sync::OnceLock};

pub fn get(name: &str) -> Handle {
    static ICONS: OnceLock<HashMap<&'static str, Handle>> = OnceLock::new();
    let icons = ICONS.get_or_init(|| {
        const SOURCES: &[(&str, &[u8])] = &[
            ("archive", include_bytes!("../assets/icons/archive.svg")),
            ("back", include_bytes!("../assets/icons/back.svg")),
            ("check", include_bytes!("../assets/icons/check.svg")),
            ("chevron", include_bytes!("../assets/icons/chevron.svg")),
            ("clock", include_bytes!("../assets/icons/clock.svg")),
            ("close", include_bytes!("../assets/icons/close.svg")),
            ("columns", include_bytes!("../assets/icons/columns.svg")),
            ("compact", include_bytes!("../assets/icons/compact.svg")),
            ("copy", include_bytes!("../assets/icons/copy.svg")),
            ("cut", include_bytes!("../assets/icons/cut.svg")),
            ("desktop", include_bytes!("../assets/icons/desktop.svg")),
            ("documents", include_bytes!("../assets/icons/documents.svg")),
            ("dots", include_bytes!("../assets/icons/dots.svg")),
            ("downloads", include_bytes!("../assets/icons/downloads.svg")),
            ("drive", include_bytes!("../assets/icons/drive.svg")),
            ("edit", include_bytes!("../assets/icons/edit.svg")),
            (
                "file-archive",
                include_bytes!("../assets/icons/file-archive.svg"),
            ),
            (
                "file-audio",
                include_bytes!("../assets/icons/file-audio.svg"),
            ),
            ("file-code", include_bytes!("../assets/icons/file-code.svg")),
            ("file-font", include_bytes!("../assets/icons/file-font.svg")),
            (
                "file-image",
                include_bytes!("../assets/icons/file-image.svg"),
            ),
            ("file-pdf", include_bytes!("../assets/icons/file-pdf.svg")),
            (
                "file-sheet",
                include_bytes!("../assets/icons/file-sheet.svg"),
            ),
            (
                "file-slide",
                include_bytes!("../assets/icons/file-slide.svg"),
            ),
            ("file-text", include_bytes!("../assets/icons/file-text.svg")),
            (
                "file-video",
                include_bytes!("../assets/icons/file-video.svg"),
            ),
            ("file-word", include_bytes!("../assets/icons/file-word.svg")),
            ("file", include_bytes!("../assets/icons/file.svg")),
            ("filter", include_bytes!("../assets/icons/filter.svg")),
            ("folder", include_bytes!("../assets/icons/folder.svg")),
            ("forward", include_bytes!("../assets/icons/forward.svg")),
            ("gallery", include_bytes!("../assets/icons/gallery.svg")),
            ("grid", include_bytes!("../assets/icons/grid.svg")),
            ("home", include_bytes!("../assets/icons/home.svg")),
            ("info", include_bytes!("../assets/icons/info.svg")),
            ("link", include_bytes!("../assets/icons/link.svg")),
            ("list", include_bytes!("../assets/icons/list.svg")),
            ("maximize", include_bytes!("../assets/icons/maximize.svg")),
            ("menu", include_bytes!("../assets/icons/menu.svg")),
            ("minimize", include_bytes!("../assets/icons/minimize.svg")),
            ("music", include_bytes!("../assets/icons/music.svg")),
            ("paste", include_bytes!("../assets/icons/paste.svg")),
            ("pictures", include_bytes!("../assets/icons/pictures.svg")),
            ("pin", include_bytes!("../assets/icons/pin.svg")),
            (
                "place-drive",
                include_bytes!("../assets/icons/place-drive.svg"),
            ),
            (
                "place-home",
                include_bytes!("../assets/icons/place-home.svg"),
            ),
            (
                "place-trash",
                include_bytes!("../assets/icons/place-trash.svg"),
            ),
            ("plus", include_bytes!("../assets/icons/plus.svg")),
            ("preview", include_bytes!("../assets/icons/preview.svg")),
            ("refresh", include_bytes!("../assets/icons/refresh.svg")),
            ("rename", include_bytes!("../assets/icons/rename.svg")),
            ("search", include_bytes!("../assets/icons/search.svg")),
            ("settings", include_bytes!("../assets/icons/settings.svg")),
            ("sort", include_bytes!("../assets/icons/sort.svg")),
            ("split", include_bytes!("../assets/icons/split.svg")),
            ("tag", include_bytes!("../assets/icons/tag.svg")),
            ("terminal", include_bytes!("../assets/icons/terminal.svg")),
            ("trash", include_bytes!("../assets/icons/trash.svg")),
            ("up", include_bytes!("../assets/icons/up.svg")),
            ("videos", include_bytes!("../assets/icons/videos.svg")),
        ];
        SOURCES
            .iter()
            .map(|(name, data)| (*name, Handle::from_memory(*data)))
            .collect()
    });
    icons.get(name).unwrap_or(&icons["file"]).clone()
}
