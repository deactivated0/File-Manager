use std::ops::Range;

use iced::Size;

use crate::storage::Layout;

pub const GRID_WIDTH: f32 = 108.0;
pub const COMPACT_WIDTH: f32 = 176.0;
pub const GRID_GAP: f32 = 8.0;
pub const GRID_PADDING: f32 = 12.0;
pub const LIST_PADDING: f32 = 4.0;
const SCROLLBAR: f32 = 9.0;

#[derive(Debug, Clone, Copy)]
pub struct Viewport {
    pub size: Size,
    pub offset: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            size: Size::new(350.0, 720.0),
            offset: 0.0,
        }
    }
}

impl Viewport {
    pub fn columns(self, layout: Layout) -> usize {
        let width = match layout {
            Layout::Grid => GRID_WIDTH,
            Layout::Compact => COMPACT_WIDTH,
            _ => return 1,
        };
        ((self.size.width - GRID_PADDING * 2.0 - SCROLLBAR + GRID_GAP) / (width + GRID_GAP))
            .floor()
            .max(1.0) as usize
    }

    pub fn rows(self, layout: Layout, count: usize) -> Range<usize> {
        let height = row_height(layout);
        let total = count.div_ceil(self.columns(layout));
        let first = (self.offset / height).floor() as usize;
        let start = first.saturating_sub(3).min(total);
        let end = ((self.offset + self.size.height) / height).ceil() as usize;
        start..end.saturating_add(4).clamp(start, total)
    }

    pub fn items(self, layout: Layout, count: usize) -> Range<usize> {
        let rows = self.rows(layout, count);
        let columns = self.columns(layout);
        (rows.start * columns).min(count)..(rows.end * columns).min(count)
    }

    pub fn reveal(self, layout: Layout, index: usize) -> Option<f32> {
        let height = row_height(layout);
        let top = (index / self.columns(layout)) as f32 * height + top_padding(layout);
        if top < self.offset {
            Some((top - top_padding(layout)).max(0.0))
        } else if top + height > self.offset + self.size.height {
            Some((top + height + top_padding(layout) - self.size.height).max(0.0))
        } else {
            None
        }
    }
}

pub fn row_height(layout: Layout) -> f32 {
    match layout {
        Layout::Grid => 104.0,
        Layout::Compact => 28.0,
        _ => 31.0,
    }
}

pub fn top_padding(layout: Layout) -> f32 {
    match layout {
        Layout::Grid | Layout::Compact => GRID_PADDING,
        _ => LIST_PADDING,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_folders_mount_only_nearby_rows() {
        let viewport = Viewport {
            size: Size::new(910.0, 600.0),
            offset: 140_000.0,
        };
        let items = viewport.items(Layout::List, 100_000);
        assert!(items.start > 4_000);
        assert!(items.len() < 32);
        assert!(viewport.reveal(Layout::List, 99_999).unwrap() > 3_000_000.0);
        for layout in [Layout::Grid, Layout::Compact, Layout::Columns] {
            let items = viewport.items(layout, 100_000);
            assert!(items.len() < 150);
            assert_eq!(items.start % viewport.columns(layout), 0);
        }
        assert_eq!(viewport.items(Layout::Grid, 5), 5..5);
    }
}
