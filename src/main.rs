#![cfg(target_os = "linux")]

mod actions;
mod app;
mod archive;
mod icons;
mod item_widget;
mod jobs;
mod preview;
mod session;
mod storage;
mod ui;
mod viewport;

use app::App;
use iced::{Size, window};

fn main() -> iced::Result {
    match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(std::ffi::OsStr::to_str)
    {
        Some("--help" | "-h") => {
            println!(
                "File Manager

Usage: file-manager [--] [FOLDER | FILE_URI]…
       file-manager --version"
            );
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!("File Manager {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => (),
    }
    let icon = image::load_from_memory(include_bytes!("../assets/window-icon.png"))
        .ok()
        .and_then(|image| {
            let rgba = image.into_rgba8();
            let (width, height) = rgba.dimensions();
            window::icon::from_rgba(rgba.into_raw(), width, height).ok()
        });
    iced::application(App::boot, App::update, ui::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .executor::<session::UiExecutor>()
        .window(window::Settings {
            size: Size::new(1150.0, 740.0),
            min_size: Some(Size::new(830.0, 510.0)),
            decorations: false,
            icon,
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                application_id: "io.github.deactivated0.FileManager".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}
