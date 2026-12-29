//! Shared pure menu cursor, themed `MenuList`, and multi-column `RowPool` builder.

use godot::classes::control::SizeFlags;
use godot::classes::{HBoxContainer, Label, Node, PanelContainer, VBoxContainer};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

/// Pure wrapping cursor over a static list of menu entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuCursor<T: Copy + Eq + 'static> {
    items: &'static [T],
    selected: usize,
}

impl<T: Copy + Eq + 'static> MenuCursor<T> {
    #[must_use]
    pub const fn new(items: &'static [T]) -> Self {
        Self { items, selected: 0 }
    }

    #[must_use]
    pub fn with_selected(items: &'static [T], item: T) -> Self {
        let selected = items.iter().position(|&entry| entry == item).unwrap_or(0);
        Self { items, selected }
    }

    pub const fn reset(&mut self) {
        self.selected = 0;
    }

    pub fn select(&mut self, item: T) {
        if let Some(idx) = self.items.iter().position(|&entry| entry == item) {
            self.selected = idx;
        }
    }

    #[must_use]
    pub const fn selected(&self) -> T {
        self.items[self.selected]
    }

    pub fn step_move(&mut self, up: bool, down: bool) {
        let count = self.items.len();
        if count == 0 {
            return;
        }
        if up && !down {
            self.selected = (self.selected + count - 1) % count;
        } else if down && !up {
            self.selected = (self.selected + 1) % count;
        }
    }

    pub fn step(&mut self, up: bool, down: bool, accept: bool) -> Option<T> {
        self.step_move(up, down);
        accept.then(|| self.selected())
    }
}

/// Theme variations and row sizing for a `MenuList`.
#[derive(Debug, Clone, Copy)]
pub struct MenuStyle {
    pub item: &'static str,
    pub item_selected: &'static str,
    pub label: &'static str,
    pub label_selected: &'static str,
    pub min_size: Vector2,
}

impl MenuStyle {
    pub const STANDARD: Self = Self {
        item: "PauseMenuItem",
        item_selected: "PauseMenuItemSelected",
        label: "PauseMenuLabel",
        label_selected: "PauseMenuLabelSelected",
        min_size: Vector2::new(260.0, 32.0),
    };

    pub const COMPACT: Self = Self {
        item: "SelectRivalItem",
        item_selected: "SelectRivalItemSelected",
        label: "SelectRivalLabel",
        label_selected: "SelectRivalLabelSelected",
        min_size: Vector2::new(200.0, 28.0),
    };
}

/// Scene-backed vertical list of selectable entries shared by pause, match-over, and select UI.
pub struct MenuList<T: Copy + Eq> {
    entries: Vec<(T, Gd<PanelContainer>, Gd<Label>)>,
    style: MenuStyle,
    shown_selected: Option<T>,
}

impl<T: Copy + Eq> MenuList<T> {
    #[must_use]
    pub fn build(
        container: &mut Gd<VBoxContainer>,
        items: &[T],
        label_of: impl Fn(T) -> &'static str,
        style: MenuStyle,
    ) -> Self {
        let mut entries = Vec::with_capacity(items.len());
        for &item in items {
            let mut panel = PanelContainer::new_alloc();
            panel.set_custom_minimum_size(style.min_size);
            panel.set_theme_type_variation(style.item);

            let mut label = Label::new_alloc();
            label.set_horizontal_alignment(HorizontalAlignment::CENTER);
            label.set_theme_type_variation(style.label);
            label.set_text(label_of(item));

            panel.add_child(&label.clone().upcast::<Node>());
            container.add_child(&panel.clone().upcast::<Node>());
            entries.push((item, panel, label));
        }
        Self {
            entries,
            style,
            shown_selected: None,
        }
    }

    pub fn sync(&mut self, selected: T) {
        if self.shown_selected == Some(selected) {
            return;
        }
        self.shown_selected = Some(selected);
        for (item, panel, label) in &mut self.entries {
            let is_selected = *item == selected;
            panel.set_theme_type_variation(if is_selected {
                self.style.item_selected
            } else {
                self.style.item
            });
            label.set_theme_type_variation(if is_selected {
                self.style.label_selected
            } else {
                self.style.label
            });
        }
    }
}

/// Layout and theme specification for one column inside a `RowPool`.
#[derive(Debug, Clone, Copy)]
pub struct ColumnSpec {
    pub variation: &'static str,
    pub align: HorizontalAlignment,
    pub expand: bool,
    pub min_width: f32,
}

struct PooledRow<const COLS: usize> {
    container: Gd<HBoxContainer>,
    labels: [Gd<Label>; COLS],
}

/// Reusable multi-column row pool shared by control sheets and character technique lists.
pub struct RowPool<const COLS: usize> {
    container: Gd<VBoxContainer>,
    separation: i32,
    columns: [ColumnSpec; COLS],
    rows: Vec<PooledRow<COLS>>,
}

impl<const COLS: usize> RowPool<COLS> {
    #[must_use]
    pub const fn new(
        container: Gd<VBoxContainer>,
        separation: i32,
        columns: [ColumnSpec; COLS],
    ) -> Self {
        Self {
            container,
            separation,
            columns,
            rows: Vec::new(),
        }
    }

    pub fn sync<S: AsRef<str>>(&mut self, rows: &[[S; COLS]]) {
        while self.rows.len() < rows.len() {
            let mut row = HBoxContainer::new_alloc();
            row.add_theme_constant_override("separation", self.separation);
            let labels = std::array::from_fn(|idx| {
                let spec = self.columns[idx];
                let mut label = Label::new_alloc();
                if spec.expand {
                    label.set_h_size_flags(SizeFlags::EXPAND_FILL);
                }
                if spec.min_width > 0.0 {
                    label.set_custom_minimum_size(Vector2::new(spec.min_width, 0.0));
                }
                label.set_horizontal_alignment(spec.align);
                label.set_theme_type_variation(spec.variation);
                row.add_child(&label.clone().upcast::<Node>());
                label
            });
            self.container.add_child(&row.clone().upcast::<Node>());
            self.rows.push(PooledRow {
                container: row,
                labels,
            });
        }
        for (idx, pooled) in self.rows.iter_mut().enumerate() {
            if let Some(values) = rows.get(idx) {
                for (col, label) in pooled.labels.iter_mut().enumerate() {
                    label.set_text(values[col].as_ref());
                }
                pooled.container.set_visible(true);
            } else {
                pooled.container.set_visible(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Entry {
        First,
        Second,
        Third,
    }

    const ALL: [Entry; 3] = [Entry::First, Entry::Second, Entry::Third];

    #[test]
    fn menu_cursor_wraps_both_ways_and_ignores_opposite_presses() {
        let mut cursor = MenuCursor::new(&ALL);
        assert_eq!(cursor.selected(), Entry::First);

        cursor.step_move(true, false);
        assert_eq!(cursor.selected(), Entry::Third);

        cursor.step_move(false, true);
        assert_eq!(cursor.selected(), Entry::First);

        cursor.step_move(true, true);
        assert_eq!(cursor.selected(), Entry::First);
    }

    #[test]
    fn menu_cursor_with_selected_select_reset_and_accept() {
        let mut cursor = MenuCursor::with_selected(&ALL, Entry::Second);
        assert_eq!(cursor.selected(), Entry::Second);

        assert_eq!(cursor.step(false, true, false), None);
        assert_eq!(cursor.selected(), Entry::Third);
        assert_eq!(cursor.step(false, false, true), Some(Entry::Third));

        cursor.select(Entry::Second);
        assert_eq!(cursor.selected(), Entry::Second);

        cursor.reset();
        assert_eq!(cursor.selected(), Entry::First);
    }
}
