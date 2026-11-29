//! A small multiline code editor tailored for 6502 assembly.
//!
//! It is intentionally dependency-light: GPUI thinks the element is one text
//! input, while the editor lays out each line itself. Syntax highlighting can
//! be added later by splitting each line into multiple [`TextRun`]s.

use std::collections::BTreeSet;
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollWheelEvent, ShapedLine, SharedString, Style, TextRun, UTF16Selection, Window, actions,
    div, fill, point, prelude::*, px, relative, rgb, size,
};

use crate::theme;

actions!(
    code_editor,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        Home,
        End,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectHome,
        SelectEnd,
        SelectAll,
        Paste,
        Cut,
        Copy,
        Newline,
        Tab,
        ToggleBreakpoint,
        ToggleTrace,
    ]
);

pub const LINE_HEIGHT: f32 = 24.0;
pub const FONT_SIZE: f32 = theme::CODE_FONT_SIZE;
pub const GUTTER_WIDTH: f32 = 60.0;
pub const TEXT_PADDING: f32 = 12.0;

/// Key bindings for the editor. Register these once during app startup.
pub fn key_bindings() -> Vec<KeyBinding> {
    let context = Some("CodeEditor");
    vec![
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("up", Up, context),
        KeyBinding::new("down", Down, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("enter", Newline, context),
        KeyBinding::new("tab", Tab, context),
        KeyBinding::new("f9", ToggleBreakpoint, context),
        KeyBinding::new("shift-f9", ToggleTrace, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-up", SelectUp, context),
        KeyBinding::new("shift-down", SelectDown, context),
        KeyBinding::new("shift-home", SelectHome, context),
        KeyBinding::new("shift-end", SelectEnd, context),
        KeyBinding::new("ctrl-a", SelectAll, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("ctrl-c", Copy, context),
        KeyBinding::new("cmd-c", Copy, context),
        KeyBinding::new("ctrl-x", Cut, context),
        KeyBinding::new("cmd-x", Cut, context),
        KeyBinding::new("ctrl-v", Paste, context),
        KeyBinding::new("cmd-v", Paste, context),
    ]
}

pub struct CodeEditor {
    focus_handle: FocusHandle,
    pub text: String,
    pub cursor: usize,
    /// The other end of the selection. `None` means no selection.
    anchor: Option<usize>,
    /// 1-based line to mark as the instruction pointer target.
    pub debug_line: Option<usize>,
    /// Breakpoint line numbers, 1-based.
    breakpoints: BTreeSet<usize>,
    /// Selected trace lines, 1-based.
    trace_lines: BTreeSet<usize>,
    /// Incremented whenever breakpoints change.
    pub breakpoints_revision: u64,
    /// Incremented whenever trace selections change.
    pub trace_revision: u64,
    /// Incremented whenever the text changes; lets the parent detect edits.
    pub revision: u64,
    scroll_line: usize,
    is_selecting: bool,

    // Layout information captured during paint, used for hit-testing.
    last_bounds: Option<Bounds<Pixels>>,
    last_line_height: Pixels,
    last_scroll: usize,
    last_visible_lines: usize,
    last_shapes: Vec<ShapedLine>,
    last_line_starts: Vec<usize>,
}

impl CodeEditor {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            text: text.into(),
            cursor: 0,
            anchor: None,
            debug_line: None,
            breakpoints: BTreeSet::new(),
            trace_lines: BTreeSet::new(),
            breakpoints_revision: 0,
            trace_revision: 0,
            revision: 0,
            scroll_line: 0,
            is_selecting: false,
            last_bounds: None,
            last_line_height: px(LINE_HEIGHT),
            last_scroll: 0,
            last_visible_lines: 30,
            last_shapes: Vec::new(),
            last_line_starts: vec![0],
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn breakpoints(&self) -> &BTreeSet<usize> {
        &self.breakpoints
    }

    pub fn trace_lines(&self) -> &BTreeSet<usize> {
        &self.trace_lines
    }

    fn toggle_breakpoint(&mut self, line: usize, cx: &mut Context<Self>) {
        if line == 0 {
            return;
        }
        if !self.breakpoints.remove(&line) {
            self.breakpoints.insert(line);
        }
        self.breakpoints_revision = self.breakpoints_revision.wrapping_add(1);
        cx.notify();
    }

    fn toggle_trace(&mut self, line: usize, cx: &mut Context<Self>) {
        if line == 0 {
            return;
        }
        if !self.trace_lines.remove(&line) {
            self.trace_lines.insert(line);
        }
        self.trace_revision = self.trace_revision.wrapping_add(1);
        cx.notify();
    }

    pub fn set_debug_line(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        if self.debug_line != line {
            self.debug_line = line;
            cx.notify();
        }
    }

    // ------------------------------------------------------------------
    // Text helpers
    // ------------------------------------------------------------------

    pub fn line_starts(&self) -> Vec<usize> {
        let mut starts = vec![0];
        for (index, byte) in self.text.bytes().enumerate() {
            if byte == b'\n' {
                starts.push(index + 1);
            }
        }
        starts
    }

    fn line_index_at(&self, offset: usize) -> usize {
        let starts = self.line_starts();
        match starts.binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        }
    }

    fn line_content_end(&self, line: usize, starts: &[usize]) -> usize {
        let start = starts[line];
        let mut end = starts.get(line + 1).copied().unwrap_or(self.text.len());
        if end > start && self.text.as_bytes()[end - 1] == b'\n' {
            end -= 1;
        }
        if end > start && self.text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        end
    }

    fn line_col(&self, offset: usize, starts: &[usize]) -> (usize, usize) {
        let line = self.line_index_at(offset);
        let col = offset.saturating_sub(starts[line]);
        (line, col)
    }

    fn selection_range(&self) -> Option<Range<usize>> {
        self.anchor.and_then(|anchor| {
            if anchor == self.cursor {
                None
            } else if anchor < self.cursor {
                Some(anchor..self.cursor)
            } else {
                Some(self.cursor..anchor)
            }
        })
    }

    fn prev_boundary(&self, offset: usize) -> usize {
        self.text[..offset]
            .char_indices()
            .next_back()
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.text[offset..]
            .chars()
            .next()
            .map(|ch| offset + ch.len_utf8())
            .unwrap_or(self.text.len())
    }

    fn ensure_cursor_visible(&mut self) {
        let line = self.line_index_at(self.cursor);
        let visible = self.last_visible_lines.max(1);
        if line < self.scroll_line {
            self.scroll_line = line;
        } else if line >= self.scroll_line + visible {
            self.scroll_line = line + 1 - visible;
        }
    }

    fn move_to(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
        self.cursor = offset.min(self.text.len());
        self.ensure_cursor_visible();
        cx.notify();
    }

    fn move_vertical(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let starts = self.line_starts();
        let line = self.line_index_at(self.cursor);
        let column = self.cursor.saturating_sub(starts[line]);
        let target = (line as isize + delta).clamp(0, starts.len() as isize - 1) as usize;
        let target_start = starts[target];
        let target_end = self.line_content_end(target, &starts);
        let offset = (target_start + column).min(target_end);
        self.move_to(offset, extend, cx);
    }

    fn move_home(&mut self, extend: bool, cx: &mut Context<Self>) {
        let starts = self.line_starts();
        let line = self.line_index_at(self.cursor);
        self.move_to(starts[line], extend, cx);
    }

    fn move_end(&mut self, extend: bool, cx: &mut Context<Self>) {
        let starts = self.line_starts();
        let line = self.line_index_at(self.cursor);
        let end = self.line_content_end(line, &starts);
        self.move_to(end, extend, cx);
    }

    fn replace_range(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let start = range.start.min(self.text.len());
        let end = range.end.min(self.text.len()).max(start);
        if !self.text.is_char_boundary(start) || !self.text.is_char_boundary(end) {
            return;
        }
        self.text.replace_range(start..end, text);
        self.cursor = start + text.len();
        self.anchor = None;
        self.revision = self.revision.wrapping_add(1);
        self.ensure_cursor_visible();
        cx.notify();
    }

    fn replace_selection(&mut self, text: &str, cx: &mut Context<Self>) {
        let range = self.selection_range().unwrap_or(self.cursor..self.cursor);
        self.replace_range(range, text, cx);
    }

    fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.replace_selection(text, cx);
    }

    fn delete_selection(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(range) = self.selection_range() {
            self.replace_range(range, "", cx);
            true
        } else {
            false
        }
    }

    fn on_backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        if self.delete_selection(cx) {
            return;
        }
        if self.cursor > 0 {
            let start = self.prev_boundary(self.cursor);
            self.replace_range(start..self.cursor, "", cx);
        }
    }

    fn on_delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        if self.delete_selection(cx) {
            return;
        }
        if self.cursor < self.text.len() {
            let end = self.next_boundary(self.cursor);
            self.replace_range(self.cursor..end, "", cx);
        }
    }

    fn on_left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(range) = self.selection_range() {
            self.move_to(range.start, false, cx);
        } else {
            let target = self.prev_boundary(self.cursor);
            self.move_to(target, false, cx);
        }
    }

    fn on_right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(range) = self.selection_range() {
            self.move_to(range.end, false, cx);
        } else {
            let target = self.next_boundary(self.cursor);
            self.move_to(target, false, cx);
        }
    }

    fn on_up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, false, cx);
    }

    fn on_down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, false, cx);
    }

    fn on_home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.move_home(false, cx);
    }

    fn on_end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.move_end(false, cx);
    }

    fn on_select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        let target = self.prev_boundary(self.cursor);
        self.move_to(target, true, cx);
    }

    fn on_select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        let target = self.next_boundary(self.cursor);
        self.move_to(target, true, cx);
    }

    fn on_select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, true, cx);
    }

    fn on_select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, true, cx);
    }

    fn on_select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        self.move_home(true, cx);
    }

    fn on_select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.move_end(true, cx);
    }

    fn on_select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
        cx.notify();
    }

    fn on_newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        let starts = self.line_starts();
        let line = self.line_index_at(self.cursor);
        let line_start = starts[line];
        let indent: String = self.text[line_start..]
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect();
        self.insert_text(&format!("\n{indent}"), cx);
    }

    fn on_tab(&mut self, _: &Tab, _: &mut Window, cx: &mut Context<Self>) {
        self.insert_text("    ", cx);
    }

    fn on_toggle_breakpoint(
        &mut self,
        _: &ToggleBreakpoint,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let line = self.line_index_at(self.cursor) + 1;
        self.toggle_breakpoint(line, cx);
    }

    fn on_toggle_trace(&mut self, _: &ToggleTrace, _: &mut Window, cx: &mut Context<Self>) {
        let line = self.line_index_at(self.cursor) + 1;
        self.toggle_trace(line, cx);
    }

    fn on_copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let text = if let Some(range) = self.selection_range() {
            self.text[range].to_string()
        } else {
            let starts = self.line_starts();
            let line = self.line_index_at(self.cursor);
            let end = starts.get(line + 1).copied().unwrap_or(self.text.len());
            self.text[starts[line]..end].to_string()
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn on_cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        let range = if let Some(range) = self.selection_range() {
            range
        } else {
            let starts = self.line_starts();
            let line = self.line_index_at(self.cursor);
            let end = starts.get(line + 1).copied().unwrap_or(self.text.len());
            starts[line]..end
        };
        let text = self.text[range.clone()].to_string();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.replace_range(range, "", cx);
        }
    }

    fn on_paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert_text(&text.replace("\r\n", "\n"), cx);
        }
    }

    fn on_scroll(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(LINE_HEIGHT));
        let lines = (delta.y / px(LINE_HEIGHT)).round() as isize;
        if lines == 0 {
            return;
        }
        let next = (self.scroll_line as isize - lines).max(0) as usize;
        if next != self.scroll_line {
            self.scroll_line = next;
            cx.notify();
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle);

        let in_gutter = self.last_bounds.is_some_and(|bounds| {
            event.position.x >= bounds.left() && event.position.x < bounds.left() + px(GUTTER_WIDTH)
        });
        if in_gutter {
            if let Some(line) = self.line_for_y(event.position.y) {
                self.toggle_breakpoint(line + 1, cx);
            }
            self.is_selecting = false;
            return;
        }

        self.is_selecting = true;
        let Some(offset) = self.offset_for_position(event.position) else {
            return;
        };

        if event.modifiers.shift {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
            self.cursor = offset;
            self.ensure_cursor_visible();
            cx.notify();
        } else {
            self.move_to(offset, false, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_down_right(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle);
        if let Some(line) = self.line_for_y(event.position.y) {
            self.toggle_trace(line + 1, cx);
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_selecting {
            return;
        }
        let Some(offset) = self.offset_for_position(event.position) else {
            return;
        };
        if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
        self.cursor = offset;
        self.ensure_cursor_visible();
        cx.notify();
    }

    fn line_for_y(&self, y: Pixels) -> Option<usize> {
        let bounds = self.last_bounds?;
        if y < bounds.top() || y > bounds.bottom() {
            return None;
        }
        let row = ((y - bounds.top()) / self.last_line_height)
            .floor()
            .max(0.0) as usize;
        let row = row.min(self.last_visible_lines.saturating_sub(1));
        let line = self.last_scroll + row;
        (line < self.line_starts().len()).then_some(line)
    }

    fn offset_for_position(&self, position: Point<Pixels>) -> Option<usize> {
        let bounds = self.last_bounds?;
        if self.last_shapes.is_empty() {
            return None;
        }

        if position.y < bounds.top() {
            return Some(0);
        }
        if position.y > bounds.bottom() {
            return Some(self.text.len());
        }

        let row = ((position.y - bounds.top()) / self.last_line_height)
            .floor()
            .max(0.0) as usize;
        let row = row.min(self.last_shapes.len().saturating_sub(1));
        let line = self.last_scroll + row;
        let starts = self.line_starts();
        if line >= starts.len() {
            return Some(self.text.len());
        }

        let line_len = self.line_content_end(line, &starts) - starts[line];
        let local_x = position.x - bounds.left() - px(GUTTER_WIDTH) - px(TEXT_PADDING);
        let column = if local_x <= px(0.0) {
            0
        } else {
            self.last_shapes[row]
                .closest_index_for_x(local_x)
                .min(line_len)
        };
        Some(starts[line] + column)
    }

    // ------------------------------------------------------------------
    // UTF-16 conversion for the platform input handler
    // ------------------------------------------------------------------

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.text.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.text.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
}

impl Focusable for CodeEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for CodeEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.selection_range().unwrap_or(self.cursor..self.cursor);
        Some(UTF16Selection {
            range: self.range_to_utf16(&range),
            reversed: self.anchor.is_some_and(|anchor| anchor > self.cursor),
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|range| self.range_from_utf16(&range))
            .unwrap_or_else(|| self.selection_range().unwrap_or(self.cursor..self.cursor));
        self.replace_range(range, new_text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_text_in_range(range_utf16, new_text, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let starts = self.line_starts();
        let (line, column) = self.line_col(range.start, &starts);
        let row = line.checked_sub(self.last_scroll)?;
        let shape = self.last_shapes.get(row)?;
        let x = bounds.left() + px(GUTTER_WIDTH) + px(TEXT_PADDING) + shape.x_for_index(column);
        let y = bounds.top() + px(row as f32 * LINE_HEIGHT);
        Some(Bounds::new(point(x, y), size(px(2.0), px(LINE_HEIGHT))))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        self.offset_for_position(point)
            .map(|offset| self.offset_to_utf16(offset))
    }
}

impl Render for CodeEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus_handle = self.focus_handle(cx);
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(theme::EDITOR_BG))
            .text_color(rgb(theme::TEXT))
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .font_family(theme::MONO_FONT)
            .track_focus(&focus_handle)
            .key_context("CodeEditor")
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::on_backspace))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_home))
            .on_action(cx.listener(Self::on_end))
            .on_action(cx.listener(Self::on_select_left))
            .on_action(cx.listener(Self::on_select_right))
            .on_action(cx.listener(Self::on_select_up))
            .on_action(cx.listener(Self::on_select_down))
            .on_action(cx.listener(Self::on_select_home))
            .on_action(cx.listener(Self::on_select_end))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_paste))
            .on_action(cx.listener(Self::on_newline))
            .on_action(cx.listener(Self::on_tab))
            .on_action(cx.listener(Self::on_toggle_breakpoint))
            .on_action(cx.listener(Self::on_toggle_trace))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down_right))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll_wheel(cx.listener(Self::on_scroll))
            .child(EditorElement {
                editor: cx.entity(),
            })
    }
}

struct EditorElement {
    editor: Entity<CodeEditor>,
}

impl IntoElement for EditorElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

struct PrepaintState {
    shapes: Vec<ShapedLine>,
    numbers: Vec<ShapedLine>,
    line_starts: Vec<usize>,
    scroll: usize,
    visible: usize,
    current_line: Option<PaintQuad>,
    debug_line: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
    breakpoints: Vec<PaintQuad>,
    traces: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let editor = self.editor.read(cx);
        let text = editor.text.clone();
        let line_starts = editor.line_starts();
        let line_count = line_starts.len();
        let style = window.text_style();
        let font = style.font();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = px(LINE_HEIGHT);

        let visible = ((bounds.size.height / line_height).floor() as usize).max(1);
        let max_scroll = line_count.saturating_sub(visible);
        let scroll = editor.scroll_line.min(max_scroll);
        let end = (scroll + visible).min(line_count);

        let mut shapes = Vec::with_capacity(end.saturating_sub(scroll));
        let mut numbers = Vec::with_capacity(end.saturating_sub(scroll));
        let mut selection = Vec::new();
        let mut breakpoints = Vec::new();
        let mut traces = Vec::new();
        let mut cursor = None;
        let mut current_line = None;
        let mut debug_line = None;

        let cursor_line = editor.line_index_at(editor.cursor);
        let selection_range = editor.selection_range();
        let text_x = bounds.left() + px(GUTTER_WIDTH) + px(TEXT_PADDING);
        let editor_debug_line = editor.debug_line.map(|line| line.saturating_sub(1));

        for line in scroll..end {
            let start = line_starts[line];
            let line_end = editor.line_content_end(line, &line_starts);
            let line_text = &text[start..line_end];
            let row = line - scroll;
            let active = line == cursor_line;
            let debug = editor_debug_line == Some(line);

            if active {
                current_line = Some(fill(
                    Bounds::new(
                        point(bounds.left(), bounds.top() + line_height * row),
                        size(bounds.size.width, line_height),
                    ),
                    rgb(theme::EDITOR_CURRENT_LINE),
                ));
            }
            if debug {
                debug_line = Some(fill(
                    Bounds::new(
                        point(bounds.left(), bounds.top() + line_height * row),
                        size(bounds.size.width, line_height),
                    ),
                    rgb(theme::DEBUG_LINE),
                ));
            }

            if editor.breakpoints.contains(&(line + 1)) {
                let marker = px(8.0);
                let y = bounds.top() + line_height * row + (line_height - marker) * 0.5;
                breakpoints.push(fill(
                    Bounds::new(point(bounds.left() + px(3.0), y), size(marker, marker)),
                    rgb(theme::RED),
                ));
            }
            if editor.trace_lines.contains(&(line + 1)) {
                let width = px(9.0);
                let height = px(10.0);
                let x = bounds.left() + px(12.0);
                let y = bounds.top() + line_height * row + (line_height - height) * 0.5;
                traces.push(fill(
                    Bounds::new(point(x, y), size(width, height)),
                    rgb(theme::YELLOW),
                ));
                traces.push(fill(
                    Bounds::new(point(x, y), size(px(2.0), height)),
                    rgb(theme::EDITOR_BG),
                ));
                for offset in [3.0, 6.0] {
                    traces.push(fill(
                        Bounds::new(point(x + px(3.0), y + px(offset)), size(px(5.0), px(1.0))),
                        rgb(theme::EDITOR_BG),
                    ));
                }
            }

            let spans = crate::syntax::highlight_line(line_text);
            let mut runs = Vec::with_capacity(spans.len().max(1));
            for span in &spans {
                runs.push(TextRun {
                    len: span.range.len(),
                    font: font.clone(),
                    color: rgb(span.color).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            if runs.is_empty() {
                runs.push(TextRun {
                    len: 0,
                    font: font.clone(),
                    color: rgb(theme::TEXT).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            let shaped = window.text_system().shape_line(
                SharedString::from(line_text.to_string()),
                font_size,
                &runs,
                None,
            );

            let number_text = format!("{}", line + 1);
            let number_color = if active || debug {
                theme::ACCENT
            } else {
                theme::MUTED
            };
            let number_run = TextRun {
                len: number_text.len(),
                font: font.clone(),
                color: rgb(number_color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let number = window.text_system().shape_line(
                SharedString::from(number_text),
                font_size,
                &[number_run],
                None,
            );

            if active {
                let offset = editor.cursor.saturating_sub(start).min(line_text.len());
                let x = text_x + shaped.x_for_index(offset);
                let y = bounds.top() + line_height * row + px(2.0);
                cursor = Some(fill(
                    Bounds::new(point(x, y), size(px(2.0), line_height - px(4.0))),
                    rgb(theme::ACCENT),
                ));
            }

            if let Some(range) = &selection_range
                && range.start < line_end + usize::from(line + 1 < line_count)
                && range.end > start
            {
                let selected_start = range.start.max(start);
                let selected_end = range.end.min(line_end);
                let mut x1 = px(0.0);
                let mut x2 = px(0.0);
                if selected_start < selected_end {
                    x1 = shaped.x_for_index(selected_start - start);
                    x2 = shaped.x_for_index(selected_end - start);
                }
                if range.end > line_end {
                    x2 = x2.max(shaped.width);
                }
                if selected_start == selected_end && range.end > line_end {
                    x1 = px(0.0);
                    x2 = px(8.0);
                }
                if x2 > x1 {
                    selection.push(fill(
                        Bounds::new(
                            point(text_x + x1, bounds.top() + line_height * row),
                            size(x2 - x1, line_height),
                        ),
                        rgb(theme::SELECTION),
                    ));
                }
            }

            shapes.push(shaped);
            numbers.push(number);
        }

        PrepaintState {
            shapes,
            numbers,
            line_starts,
            scroll,
            visible,
            current_line,
            debug_line,
            selection,
            breakpoints,
            traces,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );

        let line_height = px(LINE_HEIGHT);
        let text_x = bounds.left() + px(GUTTER_WIDTH) + px(TEXT_PADDING);
        let gutter_line_x = bounds.left() + px(GUTTER_WIDTH) - px(1.0);

        window.paint_quad(fill(
            Bounds::new(
                point(bounds.left(), bounds.top()),
                size(bounds.size.width, bounds.size.height),
            ),
            rgb(theme::EDITOR_BG),
        ));
        window.paint_quad(fill(
            Bounds::new(
                point(gutter_line_x, bounds.top()),
                size(px(1.0), bounds.size.height),
            ),
            rgb(theme::BORDER),
        ));

        if let Some(current) = prepaint.current_line.take() {
            window.paint_quad(current);
        }
        if let Some(debug) = prepaint.debug_line.take() {
            window.paint_quad(debug);
        }
        for quad in prepaint.selection.drain(..) {
            window.paint_quad(quad);
        }
        for marker in prepaint.breakpoints.drain(..) {
            window.paint_quad(marker);
        }
        for marker in prepaint.traces.drain(..) {
            window.paint_quad(marker);
        }

        for (row, number) in prepaint.numbers.iter().enumerate() {
            let y = bounds.top() + line_height * row;
            let x = bounds.left() + px(GUTTER_WIDTH) - px(6.0) - number.width;
            let _ = number.paint(point(x, y), line_height, window, cx);
        }

        for (row, shape) in prepaint.shapes.iter().enumerate() {
            let y = bounds.top() + line_height * row;
            let _ = shape.paint(point(text_x, y), line_height, window, cx);
        }

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        let shapes = std::mem::take(&mut prepaint.shapes);
        let line_starts = std::mem::take(&mut prepaint.line_starts);
        let scroll = prepaint.scroll;
        let visible = prepaint.visible;
        self.editor.update(cx, |editor, _cx| {
            editor.last_bounds = Some(bounds);
            editor.last_line_height = line_height;
            editor.last_scroll = scroll;
            editor.last_visible_lines = visible;
            editor.last_shapes = shapes;
            editor.last_line_starts = line_starts;
            editor.scroll_line = scroll;
        });
    }
}
