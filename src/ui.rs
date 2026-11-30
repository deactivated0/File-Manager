use iced::{
    Background, Border, Color, ContentFit, Element, Fill, FillPortion, Font, Length, Shadow, Theme,
    Vector,
    alignment::{Horizontal, Vertical},
    font::Weight,
    widget::{
        Button, Column, Id, Row, Scrollable, Space, Text, TextInput, button, column, container,
        image, markdown, mouse_area, opaque, pick_list, progress_bar, row, rule, scrollable,
        sensor, stack, svg, text, text_input, tooltip,
    },
};

use crate::{
    actions::Action,
    app::{App, Form, Message, PROFILE, Pane, Panel, Split},
    archive::Format,
    icons,
    item_widget::{FileItem, WindowFrame},
    jobs::Location,
    preview::Preview,
    storage::{self, Appearance, Entry, Layout, Sort},
    viewport::{self, COMPACT_WIDTH, GRID_GAP, GRID_PADDING, GRID_WIDTH},
};

type View<'a> = Element<'a, Message>;

const BOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

#[derive(Clone, Copy)]
struct Palette {
    shell: Color,
    rail: Color,
    surface: Color,
    field: Color,
    line: Color,
    text: Color,
    muted: Color,
    hover: Color,
    selected: Color,
    accent: Color,
    solid: Color,
    on_solid: Color,
    danger: Color,
    toolbar: Color,
    nav: Color,
    content: Color,
    status: Color,
}

fn rgb(n: u32) -> Color {
    Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn palette(theme: &Theme) -> Palette {
    let values = if theme.extended_palette().is_dark {
        [
            0x1f1f1f, 0x181818, 0x2c2c2c, 0x181818, 0x303030, 0xe6e6e6, 0xa0a0a0, 0x2e3543,
            0x333333, 0x83c7ff, 0x92cbfa, 0x112638, 0xffaba5, 0x2c2c2c, 0x181818, 0x181818,
            0x1c1c1c,
        ]
    } else {
        [
            0xe9eef6, 0xf0f3f8, 0xfcfdff, 0xf3f6fb, 0xdce3ee, 0x232d3c, 0x54647a, 0xe7eef8,
            0xe0edff, 0x2867ac, 0x2c67ac, 0xffffff, 0x9e3930, 0xf0f3f8, 0xe9eef6, 0xfcfdff,
            0xe9eef6,
        ]
    };
    let [
        shell,
        rail,
        surface,
        field,
        line,
        text,
        muted,
        hover,
        selected,
        accent,
        solid,
        on_solid,
        danger,
        toolbar,
        nav,
        content,
        status,
    ] = values.map(rgb);
    Palette {
        shell,
        rail,
        surface,
        field,
        line,
        text,
        muted,
        hover,
        selected,
        accent,
        solid,
        on_solid,
        danger,
        toolbar,
        nav,
        content,
        status,
    }
}

#[derive(Clone, Copy)]
enum Style {
    Quiet,
    Selected,
    Outline,
    Accent,
    Dangerous,
    Tab(bool),
}

fn border(color: Color, radius: f32, width: f32) -> Border {
    Border {
        color,
        width,
        radius: radius.into(),
    }
}

fn clear_border(radius: f32) -> Border {
    border(Color::TRANSPARENT, radius, 0.0)
}

fn click_style(theme: &Theme, status: button::Status, kind: Style) -> button::Style {
    let p = palette(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let disabled = status == button::Status::Disabled;
    let (background, fg, edge) = match kind {
        Style::Quiet => (hovered.then_some(p.hover), p.text, clear_border(6.0)),
        Style::Selected => (Some(p.selected), p.accent, border(p.accent, 6.0, 1.0)),
        Style::Outline => (
            Some(if hovered { p.hover } else { p.surface }),
            p.text,
            border(p.line, 6.0, 1.0),
        ),
        Style::Accent => (
            Some(if hovered { p.accent } else { p.solid }),
            p.on_solid,
            clear_border(6.0),
        ),
        Style::Dangerous => (
            Some(if hovered { p.hover } else { p.surface }),
            p.danger,
            border(p.danger, 8.0, 1.0),
        ),
        Style::Tab(active) => (
            if active {
                Some(p.surface)
            } else {
                hovered.then_some(p.hover)
            },
            if active { p.accent } else { p.text },
            border(if active { p.line } else { Color::TRANSPARENT }, 8.0, 1.0),
        ),
    };
    button::Style {
        background: background.map(Background::Color),
        border: edge,
        text_color: if disabled {
            p.muted.scale_alpha(0.50)
        } else {
            fg
        },
        ..button::Style::default()
    }
}

fn frame(theme: &Theme, background: Color, radius: f32, outlined: bool) -> container::Style {
    let p = palette(theme);
    container::Style::default()
        .background(background)
        .color(p.text)
        .border(if outlined {
            border(p.line, radius, 1.0)
        } else {
            clear_border(radius)
        })
}

fn label<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into()).size(13)
}
fn strong<'a>(value: impl Into<String>) -> Text<'a> {
    label(value).font(BOLD)
}
fn muted<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into())
        .size(12)
        .style(|theme: &Theme| text::Style {
            color: Some(palette(theme).muted),
        })
}
fn accent<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into())
        .size(12)
        .font(BOLD)
        .style(|theme: &Theme| text::Style {
            color: Some(palette(theme).accent),
        })
}
fn error<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into())
        .size(13)
        .style(|theme: &Theme| text::Style {
            color: Some(palette(theme).danger),
        })
}

fn section<'a>(value: impl Into<String>) -> Text<'a> {
    muted(value).font(BOLD).size(10)
}

fn one_line(text: Text<'_>) -> Text<'_> {
    text.wrapping(iced::widget::text::Wrapping::None)
}

fn short(value: &str, chars: usize) -> String {
    if value.chars().count() <= chars {
        return value.into();
    }
    let mut output: String = value.chars().take(chars.saturating_sub(1)).collect();
    output.push('…');
    output
}

fn glyph<'a>(name: &str, size: u32) -> View<'a> {
    svg(icons::get(name))
        .width(size)
        .height(size)
        .style(|theme: &Theme, _| svg::Style {
            color: Some(palette(theme).muted),
        })
        .into()
}

fn art<'a>(name: &str, size: u32) -> View<'a> {
    svg(icons::get(name)).width(size).height(size).into()
}

fn tag_dot<'a>(tag: &str) -> View<'a> {
    let color = match tag {
        "Personal" => 0x3e91bc,
        "Work" => 0xc46d43,
        "Photos" => 0xc29631,
        "Important" => 0x6da66a,
        _ => {
            let code = tag.bytes().fold(0usize, |hash, byte| {
                hash.wrapping_mul(31).wrapping_add(usize::from(byte))
            });
            [0x6781cb, 0xa365a3, 0x428b81, 0xb26d83, 0x8b994c][code % 5]
        }
    };
    svg(icons::get("tag"))
        .width(16)
        .height(16)
        .style(move |_, _| svg::Style {
            color: Some(rgb(color)),
        })
        .into()
}

fn app_icon<'a>(size: u32) -> View<'a> {
    use std::sync::OnceLock;
    static ICON: OnceLock<image::Handle> = OnceLock::new();
    let handle = ICON.get_or_init(|| {
        let image = ::image::load_from_memory(include_bytes!("../assets/window-icon.png"))
            .expect("embedded app icon is a PNG")
            .into_rgba8();
        image::Handle::from_rgba(image.width(), image.height(), image.into_raw())
    });
    image(handle.clone()).width(size).height(size).into()
}

fn line() -> View<'static> {
    rule::horizontal(1)
        .style(|theme: &Theme| iced::widget::rule::Style {
            color: palette(theme).line,
            ..iced::widget::rule::default(theme)
        })
        .into()
}

fn vertical() -> View<'static> {
    rule::vertical(1)
        .style(|theme: &Theme| iced::widget::rule::Style {
            color: palette(theme).line,
            ..iced::widget::rule::default(theme)
        })
        .into()
}

fn scroll_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let p = palette(theme);
    for rail in [&mut style.horizontal_rail, &mut style.vertical_rail] {
        rail.background = None;
        rail.scroller.background = p.muted.scale_alpha(0.36).into();
        rail.scroller.border = clear_border(6.0);
    }
    style
}

fn scroller<'a>(content: impl Into<View<'a>>) -> Scrollable<'a, Message> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(5).margin(2),
        ))
        .style(scroll_style)
}

fn horizontal_scroller<'a>(content: impl Into<View<'a>>) -> Scrollable<'a, Message> {
    scrollable(content)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(5),
        ))
        .style(scroll_style)
}

fn push<'a>(
    content: impl Into<View<'a>>,
    msg: Option<Message>,
    kind: Style,
) -> Button<'a, Message> {
    button(content)
        .on_press_maybe(msg)
        .padding([7, 10])
        .clip(true)
        .style(move |theme, status| click_style(theme, status, kind))
}

fn plain<'a>(title: impl Into<String>, msg: Message) -> Button<'a, Message> {
    push(label(title), Some(msg), Style::Quiet)
}

fn tip<'a>(content: impl Into<View<'a>>, title: impl Into<String>) -> View<'a> {
    tooltip(
        content,
        container(muted(title))
            .padding([5, 8])
            .style(|theme| frame(theme, palette(theme).surface, 7.0, true)),
        tooltip::Position::Bottom,
    )
    .gap(4)
    .into()
}

fn square<'a>(
    icon: &str,
    title: impl Into<String>,
    msg: Option<Message>,
    active: bool,
) -> View<'a> {
    let disabled = msg.is_none();
    let symbol = svg(icons::get(icon))
        .width(17)
        .height(17)
        .style(move |theme: &Theme, _| {
            let p = palette(theme);
            let color = if active { p.accent } else { p.muted };
            svg::Style {
                color: Some(if disabled {
                    color.scale_alpha(0.42)
                } else {
                    color
                }),
            }
        });
    tip(
        push(
            symbol,
            msg,
            if active {
                Style::Selected
            } else {
                Style::Quiet
            },
        )
        .padding(7)
        .width(33)
        .height(32),
        title,
    )
}

fn action_button<'a>(
    app: &App,
    action: Action,
    icon: &str,
    title: &str,
    icon_only: bool,
) -> View<'a> {
    let key = app.shortcut(action);
    let tip_text = if key.is_empty() {
        action.label().into()
    } else {
        format!("{} · {key}", action.label())
    };
    let message = app.can(action).then_some(Message::Action(action));
    if icon_only {
        return square(icon, tip_text, message, false);
    }
    tip(
        push(
            row![glyph(icon, 16), label(title)]
                .spacing(6)
                .align_y(Vertical::Center),
            message,
            Style::Quiet,
        ),
        tip_text,
    )
}

fn field<'a>(placeholder: &str, value: &str) -> TextInput<'a, Message> {
    text_input(placeholder, value)
        .size(13)
        .padding([8, 10])
        .style(|theme: &Theme, status| {
            let p = palette(theme);
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: p.field.into(),
                border: border(if focused { p.accent } else { p.line }, 8.0, 1.0),
                icon: p.muted,
                placeholder: p.muted,
                value: p.text,
                selection: p.selected,
            }
        })
}

fn pick_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let p = palette(theme);
    pick_list::Style {
        text_color: p.text,
        placeholder_color: p.muted,
        handle_color: p.muted,
        background: if matches!(status, pick_list::Status::Active) {
            p.field
        } else {
            p.hover
        }
        .into(),
        border: border(p.line, 6.0, 1.0),
    }
}

pub fn view(app: &App) -> View<'_> {
    let body = row![sidebar(app), workspace(app)]
        .spacing(7)
        .padding([0, 8])
        .height(Fill);
    let base = container(column![tabs(app), navigation(app), body, status(app)].spacing(5))
        .width(Fill)
        .height(Fill)
        .style(|theme| frame(theme, palette(theme).shell, 0.0, false));
    let view: View<'_> = if let Some(panel) = app.panel {
        let dim = container(Space::new().width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(|_| {
                container::Style::default().background(Color::from_rgba(0.06, 0.10, 0.15, 0.38))
            });
        let backdrop = mouse_area(dim).on_press(Message::ClosePanel);
        let modal = container(opaque(dialog(app, panel)))
            .width(Fill)
            .height(Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .padding(26);
        stack![base, backdrop, modal]
            .width(Fill)
            .height(Fill)
            .into()
    } else {
        mouse_area(base).on_release(Message::CancelPointer).into()
    };
    WindowFrame::wrap(view)
}

fn tabs(app: &App) -> View<'_> {
    let brand = container(app_icon(25))
        .width(37)
        .height(32)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center);
    let brand = mouse_area(brand)
        .on_press(Message::DragWindow)
        .on_double_click(Message::MaximizeWindow);
    let mut tabs = Row::new().spacing(5).align_y(Vertical::Center);
    for (index, tab) in app.tabs.iter().enumerate() {
        let active = index == app.current;
        let location = tab.first.location();
        let tab_name = location.title();
        let icon = if tab.second.is_some() {
            "split"
        } else {
            location_icon(location)
        };
        let name = if active {
            strong(short(&tab_name, 24))
        } else {
            label(short(&tab_name, 24))
        };
        let select = push(
            row![place_icon(icon, 15), one_line(name)]
                .spacing(6)
                .align_y(Vertical::Center),
            Some(Message::SwitchTab(index)),
            Style::Quiet,
        )
        .padding([4, 7])
        .width(139)
        .height(29);
        let close = tip(
            push(
                glyph("close", 12),
                Some(Message::CloseTab(index)),
                Style::Quiet,
            )
            .padding(5),
            "Close tab",
        );
        let cell = container(row![select, close].spacing(2).align_y(Vertical::Center))
            .padding([1, 4])
            .style(move |theme| {
                let p = palette(theme);
                frame(theme, if active { p.surface } else { p.shell }, 7.0, active)
            });
        tabs = tabs.push(cell);
    }
    tabs = tabs.push(square(
        "plus",
        "New tab",
        Some(Message::Action(Action::NewTab)),
        false,
    ));
    let width = (app.tabs.len().min(3) as u32 * 174 + 35).min(680);
    let grip = mouse_area(Space::new().width(Fill).height(36))
        .on_press(Message::DragWindow)
        .on_double_click(Message::MaximizeWindow);
    container(
        row![
            brand,
            horizontal_scroller(tabs).width(width),
            grip,
            square(
                "terminal",
                "Command palette",
                Some(Message::Action(Action::Palette)),
                false
            ),
            square("minimize", "Minimize", Some(Message::MinimizeWindow), false),
            square(
                "maximize",
                "Maximize or restore",
                Some(Message::MaximizeWindow),
                false
            ),
            square(
                "close",
                "Close window",
                Some(Message::CloseCurrentWindow),
                false
            )
        ]
        .spacing(2)
        .align_y(Vertical::Center),
    )
    .width(Fill)
    .padding([6, 8])
    .into()
}

fn location_icon(location: &Location) -> &'static str {
    match location {
        Location::Directory(_) => "folder",
        Location::Search(..) => "search",
        Location::Tag(_) => "tag",
        Location::Home => "home",
        Location::Recent => "clock",
        Location::Gallery => "gallery",
        Location::Drives => "drive",
        Location::Trash => "trash",
    }
}

fn place_icon<'a>(name: &str, size: u32) -> View<'a> {
    match name {
        "home" => art("place-home", size),
        "drive" => art("place-drive", size),
        "trash" => art("place-trash", size),
        "gallery" => art("pictures", size),
        "folder" => art("folder", size),
        _ => glyph(name, size),
    }
}

fn navigation(app: &App) -> View<'_> {
    let pane = app.pane();
    let path: View<'_> = if let Some(address) = &app.address {
        field("Path, ~, or local file URI", address)
            .on_input(Message::AddressChanged)
            .on_submit(Message::AddressSubmit)
            .id(Id::new("address"))
            .width(Fill)
            .into()
    } else {
        container(
            row![
                breadcrumbs(pane),
                square(
                    "edit",
                    "Edit location · Ctrl+L",
                    Some(Message::Action(Action::Address)),
                    false
                )
            ]
            .align_y(Vertical::Center),
        )
        .width(Fill)
        .padding([1, 4])
        .style(|theme| frame(theme, palette(theme).content, 9.0, true))
        .into()
    };
    let query = field("Find files in this folder", &pane.search)
        .on_input(Message::QueryChanged)
        .on_submit(Message::QuerySubmit)
        .id(Id::new("search"))
        .width(Fill);
    let search = row![glyph("search", 16), query]
        .width(230)
        .align_y(Vertical::Center)
        .spacing(6);
    container(
        row![
            action_button(app, Action::Back, "back", "", true),
            action_button(app, Action::Forward, "forward", "", true),
            action_button(app, Action::Up, "up", "", true),
            action_button(app, Action::Refresh, "refresh", "", true),
            path,
            search,
        ]
        .align_y(Vertical::Center)
        .spacing(5),
    )
    .width(Fill)
    .padding([0, 9])
    .style(|theme| frame(theme, palette(theme).nav, 6.0, false))
    .into()
}

fn breadcrumbs(pane: &Pane) -> View<'_> {
    let mut crumbs = Row::new().spacing(1).align_y(Vertical::Center);
    if let Location::Directory(path) = pane.location() {
        let home = storage::home();
        let mut levels: Vec<_> = path
            .ancestors()
            .take_while(|parent| !path.starts_with(&home) || parent.starts_with(&home))
            .collect();
        levels.reverse();
        if levels.len() > 4 {
            crumbs = crumbs
                .push(plain(
                    "…",
                    Message::Go(
                        pane.id,
                        Location::Directory(levels[levels.len() - 5].to_path_buf()),
                    ),
                ))
                .push(glyph("chevron", 11));
            levels.drain(..levels.len() - 4);
        }
        for (index, directory) in levels.iter().enumerate() {
            let name = if *directory == home {
                "Home folder".into()
            } else {
                storage::basename(directory)
            };
            let content = if index + 1 == levels.len() {
                one_line(strong(short(&name, 24)))
            } else {
                one_line(label(short(&name, 18)))
            };
            if index > 0 {
                crumbs = crumbs.push(glyph("chevron", 11));
            }
            crumbs = crumbs.push(
                push(
                    content,
                    Some(Message::Go(
                        pane.id,
                        Location::Directory(directory.to_path_buf()),
                    )),
                    Style::Quiet,
                )
                .padding([5, 6]),
            );
        }
    } else {
        crumbs = crumbs
            .push(place_icon(location_icon(pane.location()), 17))
            .push(one_line(strong(short(&pane.location().title(), 56))));
    }
    container(crumbs)
        .width(Fill)
        .padding([0, 6])
        .clip(true)
        .into()
}

fn sidebar(app: &App) -> View<'_> {
    let pane = app.pane();
    let link = |location: Location, name: String, icon: View<'static>| -> View<'_> {
        let active = *pane.location() == location;
        let bar = container(Space::new().width(3).height(15)).style(move |theme| {
            if active {
                frame(theme, palette(theme).accent, 3.0, false)
            } else {
                container::Style::default()
            }
        });
        push(
            row![bar, icon, one_line(label(short(&name, 23)))]
                .align_y(Vertical::Center)
                .spacing(8),
            Some(Message::Go(pane.id, location)),
            if active {
                Style::Selected
            } else {
                Style::Quiet
            },
        )
        .padding([4, 5])
        .width(Fill)
        .into()
    };
    let fixed = [
        (Location::Home, "Home"),
        (Location::Recent, "Recent"),
        (Location::Gallery, "Gallery"),
        (Location::Trash, "Trash"),
    ];
    let mut links = Column::new().spacing(2);
    for (location, name) in fixed {
        let glyph = place_icon(location_icon(&location), 16);
        links = links.push(link(location, name.into(), glyph));
    }
    links = links
        .push(Space::new().height(9))
        .push(section("Places"))
        .push(link(
            Location::Directory(storage::home()),
            "Home folder".into(),
            art("folder", 18),
        ));
    for (name, path) in &app.places {
        links = links.push(link(
            Location::Directory(path.clone()),
            (*name).into(),
            art(&name.to_ascii_lowercase(), 18),
        ));
    }
    for item in &app.prefs.pins {
        if let Some(path) = storage::key_path(item) {
            if path == storage::home() || app.places.iter().any(|(_, existing)| existing == &path) {
                continue;
            }
            links = links.push(link(
                Location::Directory(path.clone()),
                storage::basename(&path),
                glyph("pin", 16),
            ));
        }
    }
    links = links
        .push(Space::new().height(8))
        .push(section("Drives"))
        .push(link(
            Location::Drives,
            "Storage".into(),
            place_icon("drive", 17),
        ));
    links = links.push(Space::new().height(8)).push(
        row![
            section("Tags"),
            Space::new().width(Fill),
            tip(
                push(glyph("plus", 13), Some(Message::NewTag), Style::Quiet).padding(3),
                "New tag"
            )
        ]
        .align_y(Vertical::Center),
    );
    for tag in &app.prefs.tag_names {
        links = links.push(link(Location::Tag(tag.clone()), tag.clone(), tag_dot(tag)));
    }
    let settings = push(
        row![glyph("settings", 18), label("Settings")]
            .align_y(Vertical::Center)
            .spacing(8),
        Some(Message::Show(Panel::Settings)),
        Style::Quiet,
    )
    .width(Fill);
    container(column![scroller(links).height(Fill), line(), settings].spacing(6))
        .width(169)
        .height(Fill)
        .padding(8)
        .style(|theme| frame(theme, palette(theme).rail, 7.0, true))
        .into()
}

fn toolbar(app: &App) -> View<'_> {
    let pane = app.pane();
    let mut controls = Row::new().spacing(3).align_y(Vertical::Center);
    let open = *pane.location() == Location::Trash;
    if open {
        controls = controls
            .push(action_button(
                app,
                Action::Restore,
                "back",
                "Restore",
                false,
            ))
            .push(action_button(app, Action::Delete, "trash", "Delete", false));
    } else {
        controls = controls
            .push(push(
                row![glyph("plus", 15), label("New"), glyph("chevron", 9)]
                    .align_y(Vertical::Center)
                    .spacing(4),
                app.can(Action::NewFolder)
                    .then_some(Message::Show(Panel::New)),
                Style::Quiet,
            ))
            .push(action_button(app, Action::Cut, "cut", "", true))
            .push(action_button(app, Action::Copy, "copy", "", true))
            .push(action_button(app, Action::Paste, "paste", "", true))
            .push(action_button(app, Action::Rename, "rename", "", true))
            .push(action_button(app, Action::Trash, "trash", "", true))
            .push(if app.can(Action::Extract) {
                action_button(app, Action::Extract, "archive", "Extract", false)
            } else {
                action_button(app, Action::Compress, "archive", "7z", false)
            });
    }
    controls = controls.push(Space::new().width(Fill));
    let sort = pick_list(Sort::ALL, Some(app.prefs.sort), Message::Sort)
        .text_size(12)
        .padding([6, 7])
        .style(pick_style);
    controls = controls.push(sort);
    for (layout, icon) in Layout::ALL
        .into_iter()
        .zip(["grid", "list", "compact", "columns"])
    {
        controls = controls.push(square(
            icon,
            layout.label(),
            Some(Message::SetLayout(layout)),
            pane.layout == layout,
        ));
    }
    controls = controls
        .push(square(
            "split",
            "Split view · F3",
            Some(Message::Action(Action::Split)),
            app.tab().second.is_some(),
        ))
        .push(square(
            "preview",
            "Inspector · Ctrl+I",
            Some(Message::Action(Action::Inspector)),
            app.prefs.inspector,
        ))
        .push(square(
            "dots",
            "More actions",
            Some(Message::Show(Panel::Menu)),
            false,
        ));
    container(controls)
        .width(Fill)
        .padding([5, 7])
        .clip(true)
        .style(|theme| frame(theme, palette(theme).toolbar, 7.0, true))
        .into()
}

fn workspace(app: &App) -> View<'_> {
    let tab = app.tab();
    let first = pane_view(app, &tab.first);
    let panes: View<'_> = if let Some(second) = &tab.second {
        let second = pane_view(app, second);
        match tab.split {
            Split::Side => row![first, second]
                .width(Fill)
                .height(Fill)
                .spacing(8)
                .into(),
            Split::Below => column![first, second]
                .width(Fill)
                .height(Fill)
                .spacing(8)
                .into(),
        }
    } else {
        first
    };
    let section: View<'_> = if app.prefs.inspector {
        row![panes, inspector(app)]
            .spacing(8)
            .height(Fill)
            .width(Fill)
            .into()
    } else {
        panes
    };
    let body = if let Some(background) = &app.background {
        stack![
            image(background.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(ContentFit::Cover),
            section
        ]
        .width(Fill)
        .height(Fill)
        .into()
    } else {
        section
    };
    column![toolbar(app), body]
        .spacing(8)
        .width(Fill)
        .height(Fill)
        .into()
}

fn pane_view<'a>(app: &'a App, pane: &'a Pane) -> View<'a> {
    let active = app.pane().id == pane.id;
    let split = app.tab().second.is_some();
    let title = short(&pane.location().title(), 56);
    let name = if split {
        push(
            row![
                glyph(location_icon(pane.location()), 16),
                one_line(strong(title))
            ]
            .align_y(Vertical::Center)
            .spacing(6),
            Some(Message::Activate(pane.id)),
            if active {
                Style::Selected
            } else {
                Style::Quiet
            },
        )
        .padding([4, 7])
    } else {
        push(one_line(strong(title).size(15)), None, Style::Quiet)
            .padding([3, 0])
            .style(|theme, _| button::Style {
                text_color: palette(theme).text,
                ..Default::default()
            })
    };
    let mut heading = row![name, Space::new().width(Fill)]
        .align_y(Vertical::Center)
        .spacing(5);
    if pane.loading {
        heading = heading.push(muted("Loading…"));
    }
    if split
        && app
            .tab()
            .second
            .as_ref()
            .is_some_and(|second| second.id == pane.id)
    {
        heading = heading.push(square(
            "close",
            "Close split",
            Some(Message::CloseSplit),
            false,
        ));
    }
    let show_heading = split || matches!(pane.location(), Location::Search(..) | Location::Tag(_));
    let heading = container(heading).padding([5, 9]);
    let body = if let Some(message) = &pane.error {
        empty("Folder unavailable", message, "info")
    } else if *pane.location() == Location::Home {
        home(app, pane)
    } else if *pane.location() == Location::Drives {
        volumes(pane)
    } else if pane.layout == Layout::Columns && pane.location().directory().is_some() {
        columns(app, pane)
    } else if pane.visible_len() == 0 {
        let (title, detail, icon) = match pane.location() {
            Location::Search(..) => (
                "No files found",
                "Try a shorter name or search a different folder.",
                "search",
            ),
            Location::Tag(_) => (
                "No items use this tag",
                "Select a file and use Tags to add it here.",
                "tag",
            ),
            Location::Trash => (
                "Trash is empty",
                "Items moved to Trash appear here.",
                "trash",
            ),
            Location::Recent => (
                "No recent files",
                "Files you open from File Manager appear here.",
                "clock",
            ),
            Location::Gallery => (
                "No images found",
                "Your Pictures folder is the default gallery source.",
                "gallery",
            ),
            _ if !pane.filter.is_empty() => (
                "No matching names",
                "Clear the filter to see the folder again.",
                "filter",
            ),
            _ => (
                "This folder is empty",
                "Create a folder or paste files here.",
                "folder",
            ),
        };
        if pane.loading {
            empty("Loading files…", "", "folder")
        } else {
            empty(title, detail, icon)
        }
    } else {
        files(app, pane)
    };
    let mut content = Column::new().width(Fill).height(Fill);
    if show_heading {
        content = content.push(heading).push(line());
    }
    content = content.push(body);
    if let Some(warning) = &pane.listing.warning {
        content = content.push(container(muted(warning)).padding([7, 10]));
    }
    let workspace_background = app.background.is_some();
    let panel = container(content)
        .width(Fill)
        .height(Fill)
        .clip(true)
        .style(move |theme| {
            let p = palette(theme);
            let background = if workspace_background {
                p.content.scale_alpha(0.84)
            } else {
                p.content
            };
            let mut style = frame(theme, background, 7.0, true);
            if active && split {
                style.border.color = p.accent;
            }
            style
        });
    mouse_area(panel)
        .on_release(Message::ReleaseItem(pane.id, None))
        .into()
}

fn empty<'a>(title: &str, detail: &str, icon: &str) -> View<'a> {
    let picture = if icon == "folder" {
        art("folder", 58)
    } else {
        glyph(icon, 34)
    };
    let content = column![
        picture,
        strong(title).size(17),
        muted(detail).align_x(Horizontal::Center)
    ]
    .align_x(Horizontal::Center)
    .spacing(8);
    container(content)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .width(Fill)
        .height(Fill)
        .padding(18)
        .into()
}

fn entry_icon(entry: &Entry) -> &'static str {
    if entry.directory {
        return match entry.name.as_str() {
            "Desktop" => "desktop",
            "Documents" => "documents",
            "Downloads" => "downloads",
            "Pictures" => "pictures",
            "Music" => "music",
            "Videos" => "videos",
            _ => "folder",
        };
    }
    match entry.extension().as_str() {
        "rs" | "c" | "h" | "cpp" | "go" | "js" | "jsx" | "ts" | "tsx" | "html" | "css" | "py"
        | "sh" | "json" | "yaml" | "yml" | "toml" | "xml" | "php" => "file-code",
        "doc" | "docx" | "odt" => "file-word",
        "ppt" | "pptx" | "odp" => "file-slide",
        "ttf" | "otf" | "woff" | "woff2" => "file-font",
        "md" | "txt" | "rtf" | "log" => "file-text",
        "png" | "jpeg" | "jpg" | "gif" | "webp" | "bmp" | "ico" | "svg" | "avif" => "file-image",
        "flac" | "mp3" | "m4a" | "ogg" | "opus" | "wav" => "file-audio",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "file-video",
        "zip" | "7z" | "tar" | "xz" | "gz" | "zst" | "rar" | "bz2" => "file-archive",
        "pdf" => "file-pdf",
        "csv" | "ods" | "xlsx" | "xls" => "file-sheet",
        _ => "file",
    }
}

fn entry_visual<'a>(app: &App, entry: &Entry, size: u32, thumbnails: bool) -> View<'a> {
    if thumbnails
        && app.prefs.thumbnails
        && let Some(handle) = app.thumb(entry)
    {
        return image(handle.clone())
            .width(size + 18)
            .height(size)
            .content_fit(ContentFit::Contain)
            .into();
    }
    art(entry_icon(entry), size)
}

fn entry_interaction<'a>(
    app: &App,
    pane: &Pane,
    entry: &Entry,
    content: impl Into<View<'a>>,
    selected: bool,
    width: Length,
    padding: [u16; 2],
) -> View<'a> {
    let drop_target = app.dragging && entry.directory;
    FileItem {
        content: container(content)
            .width(width)
            .height(Fill)
            .padding(padding)
            .clip(true)
            .into(),
        pane: pane.id,
        path: entry.path.clone(),
        color: Box::new(move |theme, hovered| {
            let p = palette(theme);
            if selected || (hovered && drop_target) {
                (p.selected, border(p.accent.scale_alpha(0.8), 5.0, 1.0))
            } else {
                (
                    if hovered { p.hover } else { Color::TRANSPARENT },
                    clear_border(5.0),
                )
            }
        }),
    }
    .element()
}

fn tile<'a>(app: &App, pane: &Pane, entry: &Entry) -> View<'a> {
    let mut bottom = Row::with_children(app.tags(&entry.path).take(3).map(tag_dot))
        .spacing(2)
        .align_y(Vertical::Center);
    if entry.symlink {
        bottom = bottom.push(glyph("link", 11));
    }
    if app.cut.contains(&entry.path) {
        bottom = bottom.push(muted("Cut"));
    }
    let content = column![
        container(entry_visual(app, entry, 60, true))
            .width(Fill)
            .height(60)
            .align_x(Horizontal::Center),
        label(short(&entry.name, 31))
            .size(12)
            .align_x(Horizontal::Center)
            .width(Fill),
        bottom,
    ]
    .spacing(1)
    .align_x(Horizontal::Center)
    .width(Fill);
    entry_interaction(
        app,
        pane,
        entry,
        content,
        pane.selected.contains(&entry.path),
        GRID_WIDTH.into(),
        [2, 3],
    )
}

fn compact<'a>(app: &App, pane: &Pane, entry: &Entry) -> View<'a> {
    let content = row![
        entry_visual(app, entry, 18, false),
        one_line(label(short(&entry.name, 26)))
    ]
    .spacing(6)
    .align_y(Vertical::Center);
    entry_interaction(
        app,
        pane,
        entry,
        content,
        pane.selected.contains(&entry.path),
        COMPACT_WIDTH.into(),
        [3, 6],
    )
}

fn item_row<'a>(
    app: &App,
    pane: &Pane,
    entry: &Entry,
    metadata: bool,
    column_open: bool,
) -> View<'a> {
    let mut name = row![
        entry_visual(app, entry, 19, false),
        one_line(label(short(&entry.name, if metadata { 55 } else { 36 })))
    ]
    .spacing(7)
    .align_y(Vertical::Center)
    .width(FillPortion(if metadata { 6 } else { 1 }));
    if entry.symlink {
        name = name.push(glyph("link", 12));
    }
    if app.cut.contains(&entry.path) {
        name = name.push(muted("Cut"));
    }
    let mut content = Row::new().push(name).align_y(Vertical::Center).spacing(9);
    if metadata {
        let mut tag_list = Row::new().spacing(4);
        for tag in app.tags(&entry.path).take(3) {
            tag_list = tag_list.push(tag_dot(tag));
        }
        content = content
            .push(tag_list.width(FillPortion(1)))
            .push(one_line(muted(storage::date(entry.modified))).width(FillPortion(3)))
            .push(
                one_line(muted(if entry.directory {
                    String::new()
                } else {
                    storage::size(entry.len)
                }))
                .width(FillPortion(2)),
            );
    } else if entry.directory && pane.layout == Layout::Columns {
        content = content.push(glyph("chevron", 13));
    }
    entry_interaction(
        app,
        pane,
        entry,
        content,
        column_open || pane.selected.contains(&entry.path),
        Fill,
        [3, 8],
    )
}

fn file_scroll<'a>(
    pane: &Pane,
    slot: usize,
    layout: Layout,
    count: usize,
    item: impl Fn(usize) -> View<'a>,
) -> View<'a> {
    let viewport = pane.viewports[slot];
    let height = viewport::row_height(layout);
    let columns = viewport.columns(layout);
    let rows = viewport.rows(layout, count);
    let total = count.div_ceil(columns);
    let mut content = Column::new()
        .width(Fill)
        .push(Space::new().height(rows.start as f32 * height));
    for row_index in rows.clone() {
        let start = row_index * columns;
        let items = start..(start + columns).min(count);
        let line = Row::with_children(items.map(&item))
            .spacing(GRID_GAP)
            .width(Fill)
            .height(height - 3.0);
        content = content.push(line).push(Space::new().height(3));
    }
    content = content.push(Space::new().height((total - rows.end) as f32 * height));
    let padding = if matches!(layout, Layout::Grid | Layout::Compact) {
        GRID_PADDING as u16
    } else {
        5
    };
    let id = pane.id;
    sensor(
        scroller(
            container(content)
                .padding([viewport::top_padding(layout) as u16, padding])
                .width(Fill),
        )
        .id(Id::from(format!("files-{id}-{slot}")))
        .on_scroll(move |viewport| Message::ViewOffset(id, slot, viewport.absolute_offset().y))
        .height(Fill)
        .width(Fill),
    )
    .on_resize(move |size| Message::ViewSize(id, slot, size))
    .into()
}

fn files<'a>(app: &'a App, pane: &'a Pane) -> View<'a> {
    let layout = pane.effective_layout();
    let metadata = app.tab().second.is_none();
    let mut view = Column::new().height(Fill);
    if matches!(layout, Layout::List | Layout::Columns) {
        let header_style = |theme: &Theme| frame(theme, palette(theme).field, 0.0, false);
        let mut headers = row![
            plain("Name", Message::Sort(Sort::Name))
                .padding([4, 8])
                .width(FillPortion(6))
        ]
        .align_y(Vertical::Center)
        .spacing(9);
        if metadata {
            headers = headers
                .push(section("Tags").width(FillPortion(1)))
                .push(
                    plain("Date modified", Message::Sort(Sort::Modified))
                        .padding([4, 0])
                        .width(FillPortion(3)),
                )
                .push(
                    plain("Size", Message::Sort(Sort::Size))
                        .padding([4, 0])
                        .width(FillPortion(2)),
                );
        }
        view = view
            .push(
                container(headers)
                    .width(Fill)
                    .padding([2, 12])
                    .style(header_style),
            )
            .push(line());
    }
    view.push(file_scroll(pane, 0, layout, pane.visible_len(), |index| {
        let entry = pane.entry_at(index);
        match layout {
            Layout::Grid => tile(app, pane, entry),
            Layout::Compact => compact(app, pane, entry),
            _ => item_row(app, pane, entry, metadata, false),
        }
    }))
    .into()
}

fn columns<'a>(app: &'a App, pane: &'a Pane) -> View<'a> {
    let children = &pane.listing.ancestors;
    let mut chain = Row::new().height(Fill);
    for (index, (parent, files)) in children.iter().enumerate() {
        let current = children
            .get(index + 1)
            .map(|(path, _)| path)
            .or_else(|| pane.location().directory());
        let items = file_scroll(pane, index + 1, Layout::Columns, files.len(), |i| {
            item_row(app, pane, &files[i], false, Some(&files[i].path) == current)
        });
        let head = push(
            row![
                art("folder", 15),
                one_line(strong(short(&storage::basename(parent), 22)))
            ]
            .align_y(Vertical::Center)
            .spacing(5),
            Some(Message::Go(pane.id, Location::Directory(parent.clone()))),
            Style::Quiet,
        )
        .width(Fill);
        chain = chain
            .push(column![head, line(), items].width(215).height(Fill))
            .push(vertical());
    }
    let content: View<'a> = if pane.visible_len() == 0 {
        container(muted(if pane.loading {
            "Loading…"
        } else {
            "Empty folder"
        }))
        .padding(10)
        .width(Fill)
        .height(Fill)
        .into()
    } else {
        file_scroll(pane, 0, Layout::Columns, pane.visible_len(), |i| {
            item_row(app, pane, pane.entry_at(i), false, false)
        })
    };
    let last = column![
        container(accent(short(&pane.location().title(), 24))).padding([8, 10]),
        line(),
        content
    ]
    .width(if children.is_empty() {
        Fill
    } else {
        245.into()
    })
    .height(Fill);
    chain = chain.push(last);
    if children.is_empty() {
        chain.into()
    } else {
        horizontal_scroller(chain)
            .id(Id::from(format!("columns-{}", pane.id)))
            .width(Fill)
            .height(Fill)
            .into()
    }
}

fn home<'a>(app: &'a App, pane: &'a Pane) -> View<'a> {
    let recent = &pane.listing.entries;
    let mut places = Row::new().spacing(9);
    let links = std::iter::once((
        "Home folder".to_owned(),
        storage::home(),
        "folder".to_string(),
    ))
    .chain(
        app.places
            .iter()
            .map(|(name, path)| ((*name).into(), path.clone(), name.to_ascii_lowercase())),
    )
    .chain(
        app.prefs
            .pins
            .iter()
            .filter_map(|key| storage::key_path(key))
            .filter(|path| {
                *path != storage::home() && !app.places.iter().any(|(_, current)| current == path)
            })
            .map(|path| (storage::basename(&path), path, "folder".into())),
    );
    for (name, dir, icon) in links {
        let content = column![art(&icon, 55), label(short(&name, 18))]
            .align_x(Horizontal::Center)
            .spacing(2)
            .width(Fill);
        places = places.push(
            push(
                content,
                Some(Message::Go(pane.id, Location::Directory(dir))),
                Style::Outline,
            )
            .width(117)
            .height(89),
        );
    }
    let latest = app
        .prefs
        .recent
        .iter()
        .filter_map(|key| storage::key_path(key))
        .filter_map(|path| recent.iter().find(|entry| entry.path == path))
        .take(12)
        .map(|entry| {
            container(item_row(
                app,
                pane,
                entry,
                app.tab().second.is_none(),
                false,
            ))
            .height(29)
            .into()
        });
    let latest: View<'_> = if recent.is_empty() {
        container(muted("Files you open will appear here."))
            .padding([9, 0])
            .into()
    } else {
        Column::with_children(latest).spacing(1).into()
    };
    let sections = column![
        strong("Quick access").size(17),
        places.wrap(),
        Space::new().height(10),
        row![
            strong("Recent files").size(16),
            Space::new().width(Fill),
            plain("See all", Message::Go(pane.id, Location::Recent))
        ]
        .align_y(Vertical::Center),
        line(),
        latest,
    ]
    .spacing(10)
    .width(Fill)
    .padding(18);
    scroller(sections).height(Fill).width(Fill).into()
}

fn volumes(pane: &Pane) -> View<'_> {
    let mut cards = Row::new().spacing(12);
    for volume in &pane.listing.volumes {
        let used = if volume.capacity != 0 {
            1. - volume.available as f32 / volume.capacity as f32
        } else {
            0.
        };
        let content = column![
            row![glyph("drive", 24), strong(short(&volume.label, 22))]
                .spacing(8)
                .align_y(Vertical::Center),
            one_line(muted(short(&volume.path.to_string_lossy(), 26))),
            progress_bar(0.0..=1.0, used.clamp(0., 1.))
                .girth(6)
                .style(|theme| {
                    let p = palette(theme);
                    progress_bar::Style {
                        background: p.line.into(),
                        bar: p.accent.into(),
                        border: clear_border(3.),
                    }
                }),
            muted(if volume.capacity == 0 {
                volume.filesystem.clone()
            } else {
                format!(
                    "{} free of {}",
                    storage::size(volume.available),
                    storage::size(volume.capacity)
                )
            }),
        ]
        .spacing(7)
        .width(Fill);
        cards = cards.push(
            push(
                content,
                Some(Message::Go(
                    pane.id,
                    Location::Directory(volume.path.clone()),
                )),
                Style::Outline,
            )
            .padding([12, 13])
            .width(222),
        );
    }
    if pane.listing.volumes.is_empty() {
        return empty("No volumes found", "", "drive");
    }
    scroller(container(cards.wrap()).padding(14).width(Fill))
        .width(Fill)
        .height(Fill)
        .into()
}

fn metadata<'a>(app: &App, entry: &Entry) -> Column<'a, Message> {
    let mut fields = column![
        info_row("Type", entry.kind()),
        info_row(
            "Size",
            if entry.directory {
                "Folder".into()
            } else {
                storage::size(entry.len)
            }
        ),
        info_row("Modified", storage::date(entry.modified)),
        info_row("Permissions", format!("{:04o}", entry.mode & 0o7777)),
        info_row(
            "Location",
            entry
                .path
                .parent()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default()
        ),
    ]
    .spacing(9);
    if let Some(path) = &entry.original {
        fields = fields.push(info_row(
            "Original path",
            path.to_string_lossy().into_owned(),
        ));
    }
    let tags: Vec<_> = app.tags(&entry.path).collect();
    if !tags.is_empty() {
        fields = fields.push(info_row("Tags", tags.join(", ")));
    }
    fields
}

fn info_row<'a>(name: &str, value: String) -> View<'a> {
    column![section(name.to_uppercase()), label(value)]
        .spacing(3)
        .width(Fill)
        .into()
}

fn inspector(app: &App) -> View<'_> {
    let header = row![
        strong("Inspector"),
        Space::new().width(Fill),
        square(
            "close",
            "Hide inspector",
            Some(Message::Action(Action::Inspector)),
            false
        )
    ]
    .align_y(Vertical::Center);
    let controls = row![
        push(
            label("Details").size(12),
            Some(Message::SetPreview(false)),
            Style::Tab(!app.preview_mode)
        )
        .width(Fill),
        push(
            label("Preview").size(12),
            Some(Message::SetPreview(true)),
            Style::Tab(app.preview_mode)
        )
        .width(Fill),
    ]
    .spacing(4)
    .width(Fill);
    let pane = app.pane();
    let detail: View<'_> = if let Some(entry) = pane.focus_entry() {
        let mut detail = column![];
        if app.preview_mode {
            match app
                .preview
                .as_ref()
                .filter(|(path, _)| path == &entry.path)
                .map(|(_, body)| body)
            {
                Some(Preview::Text(body)) => {
                    let text = if body.is_empty() {
                        "(Empty file)"
                    } else {
                        body.as_str()
                    };
                    detail = detail.push(label(text).size(12).font(Font::MONOSPACE));
                }
                Some(Preview::Markdown(items)) => {
                    let mut style = markdown::Style::from_palette(Theme::Light.palette());
                    style.link_color = rgb(0x3786cc);
                    let content =
                        markdown::view(items, markdown::Settings::with_text_size(13, style))
                            .map(|uri| Message::PreviewLink(uri.to_string()));
                    detail = detail.push(content);
                }
                Some(Preview::Image(handle)) => {
                    detail = detail.push(
                        image(handle.clone())
                            .width(Fill)
                            .height(245)
                            .content_fit(ContentFit::Contain),
                    );
                }
                Some(Preview::None(body)) => detail = detail.push(muted(body)),
                None => {
                    detail = detail.push(muted(if entry.directory || entry.symlink {
                        "Choose a regular file to preview."
                    } else {
                        "Loading preview…"
                    }))
                }
            }
            if app.can(Action::Extract) && Format::of(&entry.path) == Some(Format::SevenZip) {
                detail = detail.push(
                    push(
                        label("Enter archive password"),
                        Some(Message::ArchivePassword),
                        Style::Outline,
                    )
                    .width(Fill),
                );
            }
        } else {
            detail = detail
                .push(
                    container(entry_visual(app, entry, 72, true))
                        .width(Fill)
                        .align_x(Horizontal::Center),
                )
                .push(strong(entry.name.clone()).size(16))
                .push(metadata(app, entry));
            if *pane.location() != Location::Trash {
                detail = detail.push(
                    push(
                        row![glyph("tag", 15), label("Tags")]
                            .spacing(5)
                            .align_y(Vertical::Center),
                        Some(Message::Show(Panel::Tags)),
                        Style::Outline,
                    )
                    .width(Fill),
                );
            }
        }
        scroller(detail.spacing(11).width(Fill).padding([7, 1]))
            .width(Fill)
            .height(Fill)
            .into()
    } else {
        empty(
            "No selection",
            "Select a file or folder to inspect it.",
            "preview",
        )
    };
    container(column![header, controls, line(), detail].spacing(8))
        .width(243)
        .height(Fill)
        .padding(11)
        .style(|theme| frame(theme, palette(theme).rail, 7.0, true))
        .into()
}

fn status(app: &App) -> View<'_> {
    let pane = app.pane();
    let count = if *pane.location() == Location::Drives {
        pane.listing.volumes.len()
    } else {
        pane.visible_len()
    };
    let selected = pane.selected.len();
    let units = if *pane.location() == Location::Drives {
        "volumes"
    } else {
        "items"
    };
    let size = if selected > 0 {
        pane.selection_bytes()
    } else {
        0
    };
    let selected = if selected == 0 {
        String::new()
    } else if size > 0 {
        format!("{selected} selected  ·  {}", storage::size(size))
    } else {
        format!("{selected} selected")
    };
    let mut bar = row![
        muted(format!("{count} {units}")),
        muted(selected),
        Space::new().width(Fill)
    ]
    .align_y(Vertical::Center)
    .spacing(10);
    if app.dragging {
        bar = bar.push(accent("Drop to copy · Hold Shift to move"));
    } else if !app.notice.is_empty() {
        let (message, enabled) = if app.failures.is_empty() {
            (Message::ClearNotice, !app.busy)
        } else {
            (Message::Show(Panel::Errors), true)
        };
        bar = bar.push(
            push(
                one_line(accent(short(&app.notice, 82))),
                enabled.then_some(message),
                Style::Quiet,
            )
            .padding([2, 5]),
        );
    }
    bar = bar.push(muted(pane.layout.label()));
    container(bar)
        .padding([4, 14])
        .width(Fill)
        .height(30)
        .style(|theme| frame(theme, palette(theme).status, 6.0, false))
        .into()
}

fn dialog(app: &App, panel: Panel) -> View<'_> {
    let close = square("close", "Close", Some(Message::ClosePanel), false);
    let mut width = 435;
    let (title, content): (&str, View<'_>) = match panel {
        Panel::New => (
            "New item",
            menu_actions(app, &[Action::NewFolder, Action::NewFile]),
        ),
        Panel::Menu => {
            let filter = field("Filter by name in this view", &app.pane().filter)
                .on_input(Message::FilterChanged)
                .on_submit(Message::ClosePanel);
            let buttons = menu_actions(
                app,
                &[
                    Action::NewFile,
                    Action::Pin,
                    Action::CopyPath,
                    Action::Hidden,
                    Action::SplitBelow,
                    Action::SwitchPane,
                    Action::CopyOther,
                    Action::MoveOther,
                    Action::CompressZip,
                    Action::Properties,
                    Action::Delete,
                    Action::Settings,
                    Action::About,
                ],
            );
            let ordering = row![
                push(
                    label(if app.prefs.descending {
                        "Descending"
                    } else {
                        "Ascending"
                    }),
                    Some(Message::ReverseSort),
                    Style::Outline
                ),
                push(
                    label(if app.prefs.directories_first {
                        "Folders first ✓"
                    } else {
                        "Folders mixed"
                    }),
                    Some(Message::FoldersFirst),
                    Style::Outline
                ),
            ]
            .spacing(6);
            (
                "More actions",
                column![filter, ordering, line(), buttons].spacing(8).into(),
            )
        }
        Panel::Context => {
            let pane = app.pane();
            let actions: &[Action] = if *pane.location() == Location::Trash {
                &[Action::Restore, Action::Properties, Action::Delete]
            } else {
                &[
                    Action::Open,
                    Action::OpenTab,
                    Action::OpenOther,
                    Action::Copy,
                    Action::Cut,
                    Action::CopyOther,
                    Action::MoveOther,
                    Action::CopyPath,
                    Action::Rename,
                    Action::Pin,
                    Action::Extract,
                    Action::Compress,
                    Action::CompressZip,
                    Action::Properties,
                    Action::Trash,
                ]
            };
            let heading = if pane.selected.len() == 1 {
                pane.focus_entry()
                    .map(|entry| short(&entry.name, 64))
                    .unwrap_or_default()
            } else {
                format!("{} selected", pane.selected.len())
            };
            let mut content =
                column![muted(heading), line(), menu_actions(app, actions)].spacing(6);
            if *pane.location() != Location::Trash {
                content = content.push(
                    push(
                        row![glyph("tag", 16), label("Edit tags")]
                            .align_y(Vertical::Center)
                            .spacing(6),
                        Some(Message::Show(Panel::Tags)),
                        Style::Outline,
                    )
                    .width(Fill),
                );
            }
            ("File actions", content.into())
        }
        Panel::Palette => {
            width = 520;
            let query = app.palette.to_lowercase();
            let actions: Vec<_> = Action::ALL
                .into_iter()
                .filter(|action| {
                    app.can(*action)
                        && (action.label().to_ascii_lowercase().contains(&query)
                            || app.shortcut(*action).to_ascii_lowercase().contains(&query))
                })
                .collect();
            let input = field("Search actions or shortcuts", &app.palette)
                .id(Id::new("palette"))
                .on_input(Message::PaletteInput)
                .on_submit_maybe(actions.first().copied().map(Message::Action));
            let accessible: View<'_> = if actions.is_empty() {
                muted("No action matches the search.").into()
            } else {
                menu_actions(app, &actions)
            };
            (
                "Command palette",
                column![input, accessible].spacing(10).into(),
            )
        }
        Panel::Settings => {
            width = 545;
            ("Settings", settings(app))
        }
        Panel::About => (
            "About",
            column![
                row![
                    app_icon(91),
                    column![
                        strong("File Manager").size(25),
                        muted(format!("Version {} · MIT", env!("CARGO_PKG_VERSION"))),
                        label("Native Wayland file manager built with Rust and Iced.")
                    ]
                    .spacing(6)
                ]
                .align_y(Vertical::Center)
                .spacing(10),
                line(),
                section("PROJECT AUTHOR"),
                push(
                    row![label(PROFILE), glyph("link", 15)]
                        .align_y(Vertical::Center)
                        .spacing(8),
                    Some(Message::GitHub),
                    Style::Outline
                ),
            ]
            .spacing(10)
            .into(),
        ),
        Panel::Form => {
            if let Some(form) = &app.form {
                (form.title(), editor(app, form))
            } else {
                ("Edit", muted("No item selected.").into())
            }
        }
        Panel::Confirm => {
            let pane = app.pane();
            let target = if pane.selected.len() == 1 {
                format!(
                    "“{}”",
                    pane.focus_entry()
                        .map(|entry| short(&entry.name, 100))
                        .unwrap_or_default()
                )
            } else {
                format!("{} items", pane.selected.len())
            };
            (
                "Delete permanently",
                column![
                    label(format!("Permanently delete {target}?")),
                    muted("This removes the selected data from disk."),
                    row![
                        Space::new().width(Fill),
                        plain("Cancel", Message::ClosePanel),
                        push(
                            label("Delete permanently"),
                            Some(Message::ConfirmDelete),
                            Style::Dangerous
                        )
                    ]
                    .spacing(7),
                ]
                .spacing(12)
                .into(),
            )
        }
        Panel::Tags => {
            let pane = app.pane();
            let mut content = Column::new().spacing(6);
            if !pane.selected.is_empty() {
                content = content.push(muted(format!(
                    "Tap a tag to apply or remove it for {} selected item(s).",
                    pane.selected.len()
                )));
            }
            for tag in &app.prefs.tag_names {
                let checked = !pane.selected.is_empty()
                    && pane
                        .selected
                        .iter()
                        .all(|path| app.tags(path).any(|existing| existing == tag));
                let mark = if checked {
                    glyph("check", 15)
                } else {
                    Space::new().width(15).into()
                };
                let button = push(
                    row![
                        tag_dot(tag),
                        label(tag.clone()),
                        Space::new().width(Fill),
                        mark
                    ]
                    .spacing(7)
                    .align_y(Vertical::Center),
                    (!pane.selected.is_empty()).then_some(Message::Tag(tag.clone())),
                    if checked {
                        Style::Selected
                    } else {
                        Style::Outline
                    },
                )
                .width(Fill);
                content = content.push(button);
            }
            content = content.push(plain("＋  New tag", Message::NewTag));
            ("Tags", content.into())
        }
        Panel::Properties => {
            let pane = app.pane();
            let content: View<'_> = if pane.selected.len() > 1 {
                let size = pane
                    .entries()
                    .filter(|entry| pane.selected.contains(&entry.path) && !entry.directory)
                    .fold(0u64, |sum, entry| sum.saturating_add(entry.len));
                column![
                    strong(format!("{} selected", pane.selected.len())),
                    info_row("Total selected file size", storage::size(size))
                ]
                .spacing(9)
                .into()
            } else if let Some(entry) = pane.focus_entry() {
                column![
                    row![
                        entry_visual(app, entry, 62, true),
                        strong(entry.name.clone()).size(17)
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center),
                    line(),
                    metadata(app, entry),
                    plain("Copy path", Message::Action(Action::CopyPath)),
                ]
                .spacing(9)
                .into()
            } else {
                muted("No selection").into()
            };
            ("Properties", content)
        }
        Panel::Errors => (
            "File operation details",
            Column::with_children(app.failures.iter().map(|failure| error(failure).into()))
                .spacing(8)
                .into(),
        ),
    };
    let header =
        row![strong(title).size(19), Space::new().width(Fill), close].align_y(Vertical::Center);
    let frame_style = |theme: &Theme| {
        let mut style = frame(theme, palette(theme).surface, 16.0, true);
        style.shadow = Shadow {
            color: Color::BLACK.scale_alpha(0.3),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        };
        style
    };
    container(
        column![
            header,
            line(),
            scroller(content).width(Fill).height(Length::Shrink)
        ]
        .spacing(10),
    )
    .width(Fill)
    .max_width(width)
    .padding(17)
    .style(frame_style)
    .into()
}

fn menu_actions<'a>(app: &App, actions: &[Action]) -> View<'a> {
    let rows = actions
        .iter()
        .copied()
        .filter(|action| app.can(*action))
        .map(|action| {
            push(
                row![
                    label(action.label()),
                    Space::new().width(Fill),
                    muted(app.shortcut(action))
                ]
                .align_y(Vertical::Center),
                Some(Message::Action(action)),
                Style::Quiet,
            )
            .width(Fill)
            .padding([6, 7])
            .into()
        });
    Column::with_children(rows).width(Fill).spacing(2).into()
}

fn editor<'a>(app: &'a App, form: &Form) -> View<'a> {
    let mut content = Column::new().spacing(9);
    if !matches!(form, Form::ArchivePreview(_)) {
        content = content.push(strong(form.label())).push(
            field(form.label(), &app.form_value)
                .on_input(Message::FormValue)
                .on_submit(Message::SubmitForm)
                .id(Id::new("form")),
        );
    }
    if form.password() {
        let necessary = matches!(form, Form::ArchivePreview(_));
        let label = if necessary {
            "Password"
        } else if matches!(form, Form::Extract(..)) {
            "7z password, if encrypted"
        } else {
            "7z password (optional)"
        };
        content = content.push(strong(label)).push(
            field(label, &app.secret)
                .secure(true)
                .on_input(Message::Secret)
                .on_submit(Message::SubmitForm)
                .id(Id::new("secret")),
        );
    }
    if matches!(form, Form::Extract(..)) {
        content = content.push(muted("A new folder is created beside the archive."));
    }
    if !app.form_error.is_empty() {
        content = content.push(error(&app.form_error));
    }
    content
        .push(
            row![
                Space::new().width(Fill),
                plain("Cancel", Message::ClosePanel),
                push(
                    label(form.button()),
                    Some(Message::SubmitForm),
                    Style::Accent
                )
            ]
            .spacing(8),
        )
        .into()
}

fn settings(app: &App) -> View<'_> {
    let theme = Row::with_children(Appearance::ALL.into_iter().map(|choice| {
        push(
            label(choice.label()),
            Some(Message::Theme(choice)),
            if app.prefs.appearance == choice {
                Style::Selected
            } else {
                Style::Outline
            },
        )
        .width(Fill)
        .into()
    }))
    .spacing(6);
    let bg = row![
        field(
            "Path to PNG, JPEG, WebP, GIF, BMP, or ICO",
            &app.background_input
        )
        .on_input(Message::BackgroundInput)
        .on_submit(Message::ApplyBackground)
        .width(Fill),
        push(
            label("Apply"),
            Some(Message::ApplyBackground),
            Style::Outline
        ),
        plain("Clear", Message::ClearBackground),
    ]
    .spacing(5)
    .align_y(Vertical::Center);
    let visible = row![
        push(
            label(if app.prefs.thumbnails {
                "Thumbnails ✓"
            } else {
                "Thumbnails"
            }),
            Some(Message::ToggleThumbnails),
            Style::Outline
        ),
        push(
            label(if app.prefs.hidden {
                "Hidden files ✓"
            } else {
                "Hidden files"
            }),
            Some(Message::Action(Action::Hidden)),
            Style::Outline
        ),
        push(
            label(if app.prefs.inspector {
                "Inspector ✓"
            } else {
                "Inspector"
            }),
            Some(Message::Action(Action::Inspector)),
            Style::Outline
        ),
    ]
    .spacing(6);
    let tags = Row::with_children(app.prefs.tag_names.iter().map(|tag| {
        push(
            row![tag_dot(tag), muted(tag.clone()), glyph("close", 12)]
                .align_y(Vertical::Center)
                .spacing(5),
            Some(Message::RemoveTag(tag.clone())),
            Style::Quiet,
        )
        .padding([4, 5])
        .into()
    }))
    .spacing(3)
    .wrap();
    let mut first = column![
        section("APPEARANCE"),
        theme,
        visible,
        strong("Workspace background"),
        bg,
        line(),
        row![
            section("TAGS"),
            Space::new().width(Fill),
            plain("New tag", Message::NewTag)
        ]
        .align_y(Vertical::Center),
        tags,
        line(),
        row![
            section("KEYBOARD SHORTCUTS"),
            Space::new().width(Fill),
            plain("Restore defaults", Message::ResetShortcuts)
        ]
        .align_y(Vertical::Center),
        muted(
            "Select a shortcut, then press the new keys. Backspace clears it and Escape cancels."
        ),
    ]
    .spacing(9);
    if !app.notice.is_empty() {
        first = first.push(accent(short(&app.notice, 95)));
    }
    for action in Action::ALL {
        let key = app.shortcut(action);
        let editing = app.remap == Some(action);
        let chord = if editing {
            "Press keys…"
        } else if key.is_empty() {
            "Assign"
        } else {
            key
        };
        first = first.push(
            row![
                label(action.label()),
                Space::new().width(Fill),
                push(
                    label(chord),
                    Some(Message::Remap(action)),
                    if editing {
                        Style::Selected
                    } else {
                        Style::Outline
                    }
                )
                .padding([4, 8])
            ]
            .align_y(Vertical::Center),
        );
    }
    first
        .push(line())
        .push(plain("About File Manager", Message::Show(Panel::About)))
        .into()
}
