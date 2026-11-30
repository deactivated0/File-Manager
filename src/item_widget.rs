use std::path::PathBuf;

use std::cell::Cell;

use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{self, Renderer as _},
        widget::{Operation, Tree},
    },
};

use crate::app::Message;

type FileItemStyle<'a> = dyn Fn(&Theme, bool) -> (Color, iced::Border) + 'a;

pub struct FileItem<'a> {
    pub content: Element<'a, Message>,
    pub pane: u64,
    pub path: PathBuf,
    pub color: Box<FileItemStyle<'a>>,
}

impl<'a> FileItem<'a> {
    pub fn element(self) -> Element<'a, Message> {
        Element::new(self)
    }
}

impl Widget<Message, Theme, Renderer> for FileItem<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<Cell<bool>>()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(Cell::new(false))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let hovered = layout
            .bounds()
            .intersection(viewport)
            .is_some_and(|bounds| cursor.is_over(bounds));
        let state = tree.state.downcast_ref::<Cell<bool>>();
        if state.replace(hovered) != hovered {
            shell.request_redraw();
        }
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let Some(position) = cursor.position_over(bounds) else {
            return;
        };
        let message = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(iced::touch::Event::FingerPressed { .. }) => Message::PressItem(
                self.pane,
                self.path.clone(),
                WINDOW_CURSOR.get().unwrap_or(position),
            ),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                Message::Context(self.pane, self.path.clone())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(iced::touch::Event::FingerLifted { .. }) => {
                Message::ReleaseItem(self.pane, Some(self.path.clone()))
            }
            _ => return,
        };
        shell.publish(message);
        shell.capture_event();
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if layout
            .bounds()
            .intersection(viewport)
            .is_some_and(|bounds| cursor.is_over(bounds))
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        let (color, border) = (self.color)(theme, cursor.is_over(bounds));
        if color.a > 0.0 || border.width > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border,
                    ..Default::default()
                },
                color,
            );
        }
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

thread_local! {
    static WINDOW_CURSOR: std::cell::Cell<Option<iced::Point>> = const { std::cell::Cell::new(None) };
}

pub struct WindowFrame<'a> {
    content: Element<'a, Message>,
}

impl<'a> WindowFrame<'a> {
    pub fn wrap(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        Element::new(Self {
            content: content.into(),
        })
    }
}

fn edge(bounds: Rectangle, cursor: mouse::Cursor) -> Option<iced::window::Direction> {
    use iced::window::Direction::*;
    let point = cursor.position_in(bounds)?;
    let x = if point.x < 5.0 {
        -1
    } else if point.x > bounds.width - 5.0 {
        1
    } else {
        0
    };
    let y = if point.y < 5.0 {
        -1
    } else if point.y > bounds.height - 5.0 {
        1
    } else {
        0
    };
    Some(match (x, y) {
        (-1, -1) => NorthWest,
        (1, -1) => NorthEast,
        (-1, 1) => SouthWest,
        (1, 1) => SouthEast,
        (-1, 0) => West,
        (1, 0) => East,
        (0, -1) => North,
        (0, 1) => South,
        _ => return None,
    })
}

impl Widget<Message, Theme, Renderer> for WindowFrame<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        WINDOW_CURSOR.set(cursor.position());
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) && let Some(direction) = edge(layout.bounds(), cursor)
        {
            shell.publish(Message::ResizeWindow(direction));
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        use iced::window::Direction::*;
        match edge(layout.bounds(), cursor) {
            Some(North | South) => mouse::Interaction::ResizingVertically,
            Some(East | West) => mouse::Interaction::ResizingHorizontally,
            Some(NorthEast | SouthWest) => mouse::Interaction::ResizingDiagonallyUp,
            Some(NorthWest | SouthEast) => mouse::Interaction::ResizingDiagonallyDown,
            None => self.content.as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            ),
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
