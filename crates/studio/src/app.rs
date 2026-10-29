//! The 6502 Studio workbench: editor, debugger and peripherals in one window.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{
    ClickEvent, Context, CursorStyle, DragMoveEvent, KeyBinding, MouseButton, MouseDownEvent,
    ScrollWheelEvent, Task, Window, actions, div, prelude::*, px, rgb,
};
use mos6502::{
    BREAK, CARRY, Cpu, DECIMAL, INTERRUPT_DISABLE, NEGATIVE, OVERFLOW, UNUSED, ZERO, disassemble,
};
use mos6502_asm::{AsmError, Program, SAMPLE_PROGRAM, assemble};
use mos6502_machine::System;

use crate::display::DisplayElement;
use crate::editor::CodeEditor;
use crate::layout::{self, PanelSizes, Splitter};
use crate::theme;
use crate::widgets;

actions!(studio, [Assemble, RunPause, Step, Reset]);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-b", Assemble, None),
        KeyBinding::new("f5", RunPause, None),
        KeyBinding::new("f10", Step, None),
        KeyBinding::new("ctrl-shift-r", Reset, None),
    ]
}

const MEMORY_ROWS: usize = 13;
const CONSOLE_LINES: usize = 3;
const STACK_ROWS: usize = 10;
const LISTING_ROWS: usize = 12;

#[derive(Clone, Copy)]
struct SplitterDrag;

struct SplitterPreview;

impl Render for SplitterPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size(px(1.0))
    }
}

#[derive(Clone, Copy)]
struct DragState {
    splitter: Splitter,
    start_x: f32,
    start_y: f32,
    start_sizes: PanelSizes,
}

struct ListingRow {
    address: u16,
    bytes: Vec<u8>,
    text: String,
}

pub struct Studio {
    editor: gpui::Entity<CodeEditor>,
    system: System,
    cpu: Cpu,
    program: Option<Program>,
    listing: Vec<ListingRow>,
    listing_scroll: usize,
    listing_follow: bool,
    listing_rows: usize,
    running: bool,
    halted: bool,
    dirty: bool,
    run_task: Option<Task<()>>,
    status: String,
    problems: Vec<AsmError>,
    mem_start: u16,
    follow_pc: bool,
    memory_rows: usize,
    stack_offset: u16,
    stack_follow: bool,
    stack_rows: usize,
    panels: PanelSizes,
    drag_resize: Option<DragState>,
    breakpoint_addresses: BTreeSet<u16>,
    resume_breakpoint_pc: Option<u16>,
    last_revision: u64,
    last_breakpoints_revision: u64,
    entry: u16,
}

impl Studio {
    pub fn new(cx: &mut Context<Self>, autorun: bool) -> Self {
        let editor = cx.new(|cx| CodeEditor::new(SAMPLE_PROGRAM, cx));
        let mut studio = Self {
            editor: editor.clone(),
            system: System::new(),
            cpu: Cpu::new(),
            program: None,
            listing: Vec::new(),
            listing_scroll: 0,
            listing_follow: true,
            listing_rows: LISTING_ROWS,
            running: false,
            halted: false,
            dirty: true,
            run_task: None,
            status: "Ready".to_string(),
            problems: Vec::new(),
            mem_start: 0x0600,
            follow_pc: true,
            memory_rows: MEMORY_ROWS,
            stack_offset: 0,
            stack_follow: true,
            stack_rows: STACK_ROWS,
            panels: PanelSizes::default(),
            drag_resize: None,
            breakpoint_addresses: BTreeSet::new(),
            resume_breakpoint_pc: None,
            last_revision: 0,
            last_breakpoints_revision: 0,
            entry: 0x0600,
        };

        studio.assemble_now(cx);

        cx.observe(&editor, |studio, editor, cx| {
            let (revision, breakpoints_revision) = {
                let editor = editor.read(cx);
                (editor.revision, editor.breakpoints_revision)
            };
            if revision != studio.last_revision {
                studio.last_revision = revision;
                studio.dirty = true;
                studio.problems.clear();
                studio.status = "Source changed - assemble or run to update the machine.".into();
                studio
                    .editor
                    .update(cx, |editor, cx| editor.set_debug_line(None, cx));
                cx.notify();
            }
            if breakpoints_revision != studio.last_breakpoints_revision {
                studio.last_breakpoints_revision = breakpoints_revision;
                studio.refresh_breakpoints(cx);
                if studio
                    .resume_breakpoint_pc
                    .is_some_and(|pc| !studio.breakpoint_addresses.contains(&pc))
                {
                    studio.resume_breakpoint_pc = None;
                }
                cx.notify();
            }
        })
        .detach();

        if autorun {
            studio.toggle_run(cx);
        }

        studio
    }

    pub fn focus_editor(&self, window: &mut Window, cx: &gpui::App) {
        use gpui::Focusable as _;
        let handle = self.editor.read(cx).focus_handle(cx);
        window.focus(&handle);
    }

    // ------------------------------------------------------------------
    // Panel resizing
    // ------------------------------------------------------------------

    fn begin_resize(&mut self, splitter: Splitter, x: f32, y: f32, window: &Window) {
        let viewport = window.viewport_size();
        let metrics = layout::resolve(
            self.panels,
            viewport.width / px(1.0),
            viewport.height / px(1.0),
        );
        self.drag_resize = Some(DragState {
            splitter,
            start_x: x,
            start_y: y,
            start_sizes: PanelSizes::from_metrics(metrics),
        });
    }

    fn on_split_drag(
        &mut self,
        event: &DragMoveEvent<SplitterDrag>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag_resize else {
            return;
        };
        let viewport = window.viewport_size();
        let dx = event.event.position.x / px(1.0) - drag.start_x;
        let dy = event.event.position.y / px(1.0) - drag.start_y;
        self.panels = layout::resize(
            drag.start_sizes,
            drag.splitter,
            dx,
            dy,
            viewport.width / px(1.0),
            viewport.height / px(1.0),
        );
        cx.notify();
    }

    fn reset_split(&mut self, splitter: Splitter, cx: &mut Context<Self>) {
        self.panels.reset(splitter);
        cx.notify();
    }

    fn splitter_handle(
        &self,
        id: &'static str,
        splitter: Splitter,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + 'static {
        let column_edge = splitter.resizes_columns();
        let cursor = if column_edge {
            CursorStyle::ResizeColumn
        } else {
            CursorStyle::ResizeRow
        };
        let active = cx.has_active_drag()
            && self
                .drag_resize
                .is_some_and(|drag| drag.splitter == splitter);

        let band = div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .bg(rgb(if active { theme::ACCENT_DIM } else { theme::BG }))
            .cursor(cursor)
            .hover(|style| style.bg(rgb(theme::ACCENT_DIM)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |studio, event: &MouseDownEvent, window, cx| {
                    studio.begin_resize(
                        splitter,
                        event.position.x / px(1.0),
                        event.position.y / px(1.0),
                        window,
                    );
                    cx.notify();
                }),
            )
            .on_drag(SplitterDrag, |_, _, _, cx| cx.new(|_| SplitterPreview))
            .on_click(cx.listener(move |studio, event: &ClickEvent, _window, cx| {
                if event.click_count() >= 2 {
                    studio.reset_split(splitter, cx);
                }
            }));

        let line = div()
            .flex_none()
            .bg(rgb(if active { theme::ACCENT } else { theme::BORDER }));
        if column_edge {
            band.w(px(layout::SPLITTER_SIZE))
                .h_full()
                .child(line.w(px(1.0)).h_full())
        } else {
            band.h(px(layout::SPLITTER_SIZE))
                .w_full()
                .child(line.h(px(1.0)).w_full())
        }
    }

    // ------------------------------------------------------------------
    // Machine control
    // ------------------------------------------------------------------

    fn assemble_now(&mut self, cx: &mut Context<Self>) -> bool {
        let source = self.editor.read(cx).text().to_string();
        match assemble(&source) {
            Ok(program) => {
                let mut system = System::new();
                for segment in &program.segments {
                    system.load(segment.address, &segment.bytes);
                }
                system.set_reset_vector(program.entry);

                let mut cpu = Cpu::new();
                cpu.reset(&mut system);
                cpu.pc = program.entry;

                let listing = build_listing(&source, &program);

                self.system = system;
                self.cpu = cpu;
                self.entry = program.entry;
                self.mem_start = program.entry & 0xFFF0;
                self.follow_pc = true;
                self.stack_follow = true;
                self.listing = listing;
                self.listing_scroll = 0;
                self.listing_follow = true;
                self.status = format!(
                    "Assembled {} bytes at ${:04X} - entry ${:04X}",
                    program.total_bytes(),
                    program.origin,
                    program.entry
                );
                self.problems.clear();
                self.running = false;
                self.halted = false;
                self.run_task = None;
                self.program = Some(program);
                self.dirty = false;
                self.resume_breakpoint_pc = None;
                self.last_revision = self.editor.read(cx).revision;
                self.refresh_breakpoints(cx);
                self.sync_debug(cx);
                cx.notify();
                true
            }
            Err(errors) => {
                self.running = false;
                self.halted = false;
                self.run_task = None;
                self.resume_breakpoint_pc = None;
                self.dirty = true;
                self.status = format!(
                    "Assembly failed: {} error{}",
                    errors.len(),
                    if errors.len() == 1 { "" } else { "s" }
                );
                self.problems = errors;
                cx.notify();
                false
            }
        }
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.running = false;
        self.halted = false;
        self.run_task = None;
        self.resume_breakpoint_pc = None;
        self.system.reset_devices();
        self.cpu = Cpu::new();
        self.cpu.reset(&mut self.system);
        self.cpu.pc = self.entry;
        self.mem_start = self.entry & 0xFFF0;
        self.follow_pc = true;
        self.stack_follow = true;
        self.listing_follow = true;
        self.status = format!("Reset - PC ${:04X}", self.cpu.pc);
        self.sync_debug(cx);
        cx.notify();
    }

    fn toggle_run(&mut self, cx: &mut Context<Self>) {
        if self.running {
            self.pause(cx);
            return;
        }

        if self.dirty || self.program.is_none() {
            if !self.assemble_now(cx) {
                return;
            }
        } else if self.halted {
            self.restart(cx);
        }

        if self.program.is_none() {
            return;
        }

        self.refresh_breakpoints(cx);
        self.running = true;
        self.halted = false;
        self.status = "Running at ~1 MHz - F5 to pause".to_string();

        let task = cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;

                let keep_running = weak
                    .update(cx, |studio, cx| {
                        if !studio.running {
                            return false;
                        }
                        studio.advance(16_667, cx);
                        cx.notify();
                        studio.running
                    })
                    .unwrap_or(false);

                if !keep_running {
                    break;
                }
            }
        });

        self.run_task = Some(task);
        cx.notify();
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.running = false;
        self.run_task = None;
        self.resume_breakpoint_pc = None;
        self.status = format!("Paused - PC ${:04X}", self.cpu.pc);
        self.sync_debug(cx);
        cx.notify();
    }

    fn step_once(&mut self, cx: &mut Context<Self>) {
        self.resume_breakpoint_pc = None;
        if self.running {
            self.pause(cx);
        }
        if (self.dirty || self.program.is_none()) && !self.assemble_now(cx) {
            return;
        }
        if self.halted {
            self.status = "Program is halted at BRK - press Reset or Run".to_string();
            cx.notify();
            return;
        }

        if self.system.peek(self.cpu.pc) == 0x00 {
            self.halted = true;
            self.status = format!("Stopped at BRK - PC ${:04X}", self.cpu.pc);
            self.sync_debug(cx);
            cx.notify();
            return;
        }

        let cycles = self.cpu.step(&mut self.system);
        self.status = format!("Stepped {cycles} cycles - PC ${:04X}", self.cpu.pc);
        self.sync_debug(cx);
        self.follow_view();
        cx.notify();
    }

    fn advance(&mut self, cycle_budget: u64, cx: &mut Context<Self>) {
        let start = self.cpu.cycles;
        let mut steps = 0;
        let mut skip_breakpoint = self.resume_breakpoint_pc.take() == Some(self.cpu.pc);
        while self.cpu.cycles.wrapping_sub(start) < cycle_budget && steps < 100_000 {
            if !skip_breakpoint && self.breakpoint_addresses.contains(&self.cpu.pc) {
                self.running = false;
                self.resume_breakpoint_pc = Some(self.cpu.pc);
                self.status = format!("Breakpoint hit - PC ${:04X}", self.cpu.pc);
                self.sync_debug(cx);
                self.follow_view();
                return;
            }
            skip_breakpoint = false;
            if self.system.peek(self.cpu.pc) == 0x00 {
                self.running = false;
                self.halted = true;
                self.status = format!("Stopped at BRK - PC ${:04X}", self.cpu.pc);
                self.sync_debug(cx);
                self.follow_view();
                return;
            }
            self.cpu.step(&mut self.system);
            steps += 1;
        }
        self.sync_debug(cx);
        self.follow_view();
    }

    fn sync_debug(&mut self, cx: &mut Context<Self>) {
        let line = self
            .program
            .as_ref()
            .and_then(|program| program.line_for_address(self.cpu.pc));
        self.editor
            .update(cx, |editor, cx| editor.set_debug_line(line, cx));
        self.follow_stack();
        self.follow_listing();
    }

    fn refresh_breakpoints(&mut self, cx: &gpui::App) {
        let breakpoints = self.editor.read(cx).breakpoints().clone();
        self.breakpoint_addresses = self
            .program
            .as_ref()
            .map(|program| breakpoint_addresses(program, &breakpoints))
            .unwrap_or_default();
    }

    fn follow_stack(&mut self) {
        if !self.stack_follow {
            return;
        }
        let rows = self.stack_rows.max(1) as u16;
        let max = 0x100u16.saturating_sub(rows);
        self.stack_offset = (self.cpu.sp as u16).saturating_sub(rows / 2).min(max);
    }

    fn follow_listing(&mut self) {
        if !self.listing_follow || self.listing.is_empty() {
            return;
        }
        let pc = self.cpu.pc as u32;
        let Some(index) = self.listing.iter().position(|row| {
            let start = row.address as u32;
            let end = start + row.bytes.len().max(1) as u32;
            pc >= start && pc < end
        }) else {
            return;
        };
        let rows = self.listing_rows.max(1);
        let max = self.listing.len().saturating_sub(rows);
        if index < self.listing_scroll {
            self.listing_scroll = index.min(max);
        } else if index >= self.listing_scroll + rows {
            self.listing_scroll = (index + 1 - rows).min(max);
        }
    }

    fn jump_stack_to_sp(&mut self, cx: &mut Context<Self>) {
        self.stack_follow = true;
        self.follow_stack();
        cx.notify();
    }

    fn jump_listing_to_pc(&mut self, cx: &mut Context<Self>) {
        self.listing_follow = true;
        let pc = self.cpu.pc as u32;
        if let Some(index) = self.listing.iter().position(|row| {
            let start = row.address as u32;
            let end = start + row.bytes.len().max(1) as u32;
            pc >= start && pc < end
        }) {
            let rows = self.listing_rows.max(1);
            let max = self.listing.len().saturating_sub(rows);
            self.listing_scroll = index.saturating_sub(3).min(max);
        }
        cx.notify();
    }

    fn on_scroll_stack(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(17.0));
        let rows = (delta.y / px(17.0)).round() as isize;
        if rows == 0 {
            return;
        }
        self.stack_follow = false;
        let max = 0x100usize.saturating_sub(self.stack_rows.max(1));
        self.stack_offset = (self.stack_offset as isize - rows).clamp(0, max as isize) as u16;
        cx.notify();
    }

    fn on_scroll_listing(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(17.0));
        let rows = (delta.y / px(17.0)).round() as isize;
        if rows == 0 {
            return;
        }
        self.listing_follow = false;
        let max = self.listing.len().saturating_sub(self.listing_rows.max(1)) as isize;
        self.listing_scroll = (self.listing_scroll as isize - rows).clamp(0, max) as usize;
        cx.notify();
    }

    fn follow_view(&mut self) {
        if self.follow_pc {
            self.mem_start = self.cpu.pc & 0xFFF0;
        }
    }

    fn press_key(&mut self, byte: u8, name: &str, cx: &mut Context<Self>) {
        self.system.press_key(byte);
        self.status = format!("Latched key {name} at $F002 (status at $F001)");
        cx.notify();
    }

    fn clear_console(&mut self, cx: &mut Context<Self>) {
        self.system.clear_console();
        self.status = "Console cleared".to_string();
        cx.notify();
    }

    fn jump_memory_to_pc(&mut self, cx: &mut Context<Self>) {
        self.mem_start = self.cpu.pc & 0xFFF0;
        self.follow_pc = true;
        cx.notify();
    }

    fn page_memory(&mut self, direction: i32, cx: &mut Context<Self>) {
        self.follow_pc = false;
        let next = self.mem_start as i32 + direction * 0x100;
        self.mem_start = next.clamp(0, 0xFF00) as u16;
        cx.notify();
    }

    fn on_scroll_memory(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(15.0));
        let rows = (delta.y / px(15.0)).round() as i32;
        if rows == 0 {
            return;
        }
        self.follow_pc = false;
        let next = self.mem_start as i32 - rows * 16;
        self.mem_start = next.clamp(0, 0xFF00) as u16 & 0xFFF0;
        cx.notify();
    }

    fn on_assemble(&mut self, _: &Assemble, _: &mut Window, cx: &mut Context<Self>) {
        self.assemble_now(cx);
    }

    fn on_run_pause(&mut self, _: &RunPause, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_run(cx);
    }

    fn on_step(&mut self, _: &Step, _: &mut Window, cx: &mut Context<Self>) {
        self.step_once(cx);
    }

    fn on_reset(&mut self, _: &Reset, _: &mut Window, cx: &mut Context<Self>) {
        if self.dirty || self.program.is_none() {
            self.assemble_now(cx);
        } else {
            self.restart(cx);
        }
    }

    // ------------------------------------------------------------------
    // UI
    // ------------------------------------------------------------------

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let (state, state_color) = if self.running {
            ("RUNNING", theme::GREEN)
        } else if self.resume_breakpoint_pc == Some(self.cpu.pc) {
            ("BREAKPOINT", theme::RED)
        } else if self.halted {
            ("HALTED", theme::YELLOW)
        } else if self.program.is_none() {
            ("NO PROGRAM", theme::RED)
        } else {
            ("READY", theme::MUTED)
        };

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(layout::TOOLBAR_HEIGHT))
            .child(widgets::button(
                "assemble",
                "ASSEMBLE  CTRL+B",
                false,
                cx.listener(|studio, _: &ClickEvent, _window, cx| {
                    studio.assemble_now(cx);
                }),
            ))
            .child(widgets::button(
                "run",
                if self.running { "PAUSE  F5" } else { "RUN  F5" },
                true,
                cx.listener(|studio, _: &ClickEvent, _window, cx| {
                    studio.toggle_run(cx);
                }),
            ))
            .child(widgets::button(
                "step",
                "STEP  F10",
                false,
                cx.listener(|studio, _: &ClickEvent, _window, cx| {
                    studio.step_once(cx);
                }),
            ))
            .child(widgets::button(
                "reset",
                "RESET  CTRL+SHIFT+R",
                false,
                cx.listener(|studio, _: &ClickEvent, _window, cx| {
                    if studio.dirty || studio.program.is_none() {
                        studio.assemble_now(cx);
                    } else {
                        studio.restart(cx);
                    }
                }),
            ))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(px(27.0))
                    .border_1()
                    .border_color(rgb(theme::BORDER))
                    .bg(rgb(theme::PANEL_ALT))
                    .child(div().size(px(6.0)).bg(rgb(state_color)))
                    .child(
                        div()
                            .text_size(px(theme::UI_FONT_SIZE))
                            .font_family(theme::MONO_FONT)
                            .text_color(rgb(state_color))
                            .child(state),
                    ),
            )
    }

    fn editor_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let line_count = self.editor.read(cx).text.lines().count().max(1);
        let breakpoint_count = self.editor.read(cx).breakpoints().len();
        widgets::panel()
            .min_w(px(0.0))
            .child(
                widgets::panel_header("SOURCE").child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .text_color(rgb(theme::MUTED))
                                .child(format!("{line_count} lines")),
                        )
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(if breakpoint_count > 0 {
                                    theme::RED
                                } else {
                                    theme::MUTED
                                }))
                                .child(format!("{breakpoint_count} BP")),
                        )
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(if self.dirty {
                                    theme::YELLOW
                                } else {
                                    theme::GREEN
                                }))
                                .child(if self.dirty { "MODIFIED" } else { "ASSEMBLED" }),
                        ),
                ),
            )
            .child(div().flex_1().min_h(px(0.0)).child(self.editor.clone()))
    }

    fn listing_panel(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let rows = self.listing_rows.max(1);
        let max_scroll = self.listing.len().saturating_sub(rows);
        let scroll = self.listing_scroll.min(max_scroll);
        let count = self.listing.len();
        let stale = self.dirty && count > 0;
        let status = if stale {
            "STALE".to_string()
        } else {
            format!("{count} ENTRIES")
        };

        widgets::panel()
            .h(px(height))
            .flex_none()
            .child(
                widgets::panel_header("MACHINE CODE").child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(if stale { theme::YELLOW } else { theme::MUTED }))
                                .child(status),
                        )
                        .child(widgets::tiny_button(
                            "listing-pc",
                            "PC",
                            cx.listener(|studio, _: &ClickEvent, _window, cx| {
                                studio.jump_listing_to_pc(cx);
                            }),
                        )),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(17.0))
                    .line_height(px(17.0))
                    .px_2()
                    .text_size(px(theme::UI_FONT_SIZE))
                    .font_family(theme::MONO_FONT)
                    .text_color(rgb(theme::MUTED_DIM))
                    .child(div().w(px(52.0)).child("ADDR"))
                    .child(div().w(px(132.0)).child("BYTES"))
                    .child(div().flex_1().child("SOURCE")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .px_2()
                    .py_1()
                    .on_scroll_wheel(cx.listener(Self::on_scroll_listing))
                    .when(self.listing.is_empty(), |body| {
                        body.child(
                            div()
                                .p_2()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(theme::MUTED))
                                .child("Assemble to see machine code."),
                        )
                    })
                    .children(self.listing.iter().skip(scroll).take(rows).map(|row| {
                        let is_pc = {
                            let pc = self.cpu.pc as u32;
                            let start = row.address as u32;
                            pc >= start && pc < start + row.bytes.len().max(1) as u32
                        };
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(17.0))
                            .line_height(px(17.0))
                            .when(is_pc, |line| line.bg(rgb(theme::ACCENT_DIM)))
                            .child(
                                div()
                                    .w(px(52.0))
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(rgb(if is_pc {
                                        theme::ACCENT
                                    } else {
                                        theme::MUTED
                                    }))
                                    .child(format!("{:04X}", row.address)),
                            )
                            .child(
                                div()
                                    .w(px(132.0))
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(rgb(theme::TEXT))
                                    .child(format_listing_bytes(&row.bytes)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(rgb(theme::TEXT))
                                    .child(row.text.clone()),
                            )
                    })),
            )
    }

    fn registers_panel(&self) -> impl IntoElement {
        let cpu = &self.cpu;
        let next = disassemble(|address| self.system.peek(address), cpu.pc);
        let flags = [
            ("N", cpu.flag(NEGATIVE)),
            ("V", cpu.flag(OVERFLOW)),
            ("-", cpu.flag(UNUSED)),
            ("B", cpu.flag(BREAK)),
            ("D", cpu.flag(DECIMAL)),
            ("I", cpu.flag(INTERRUPT_DISABLE)),
            ("Z", cpu.flag(ZERO)),
            ("C", cpu.flag(CARRY)),
        ];

        widgets::panel()
            .flex_1()
            .child(
                widgets::panel_header("CPU").child(
                    div()
                        .text_size(px(theme::UI_FONT_SIZE))
                        .font_family(theme::MONO_FONT)
                        .text_color(rgb(theme::MUTED))
                        .child(format!("${:04X}", cpu.pc)),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .child(register_row("A", format!("${:02X}", cpu.a), theme::GREEN))
                    .child(register_row("X", format!("${:02X}", cpu.x), theme::GREEN))
                    .child(register_row("Y", format!("${:02X}", cpu.y), theme::GREEN))
                    .child(register_row(
                        "PC",
                        format!("${:04X}", cpu.pc),
                        theme::ACCENT,
                    ))
                    .child(register_row(
                        "SP",
                        format!("$01{:02X}", cpu.sp),
                        theme::YELLOW,
                    ))
                    .child(
                        div().flex().flex_row().gap_1().mt_1().children(
                            flags
                                .iter()
                                .map(|(letter, active)| flag_box(letter, *active)),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .mt_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .text_color(rgb(theme::MUTED))
                                    .child("NEXT"),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO_FONT)
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .text_color(rgb(theme::TEXT))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(format!("{:04X}  {}", cpu.pc, next.text)),
                            ),
                    ),
            )
    }

    fn stack_panel(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let sp_address = 0x0100 + self.cpu.sp as u16;
        let rows = self.stack_rows.max(1);
        let max_offset = 0x100usize.saturating_sub(rows);
        let offset = (self.stack_offset as usize).min(max_offset) as u16;
        let start = 0x0100 + offset;

        widgets::panel()
            .w(px(width))
            .child(
                widgets::panel_header("STACK").child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(theme::YELLOW))
                                .child(format!("${sp_address:04X}")),
                        )
                        .child(widgets::tiny_button(
                            "stack-sp",
                            "SP",
                            cx.listener(|studio, _: &ClickEvent, _window, cx| {
                                studio.jump_stack_to_sp(cx);
                            }),
                        )),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .px_2()
                    .py_1()
                    .on_scroll_wheel(cx.listener(Self::on_scroll_stack))
                    .children((0..rows).map(|row| {
                        let address = start + row as u16;
                        let value = self.system.peek(address);
                        let is_sp = address == sp_address;
                        let is_free = address > sp_address;
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(17.0))
                            .line_height(px(17.0))
                            .when(is_sp, |row| row.bg(rgb(theme::ACCENT_DIM)))
                            .child(
                                div()
                                    .w(px(46.0))
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(rgb(if is_sp {
                                        theme::ACCENT
                                    } else {
                                        theme::MUTED
                                    }))
                                    .child(format!("{address:04X}")),
                            )
                            .child(
                                div()
                                    .w(px(34.0))
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(rgb(if is_sp {
                                        theme::YELLOW
                                    } else if is_free {
                                        theme::MUTED_DIM
                                    } else {
                                        theme::TEXT
                                    }))
                                    .child(format!("{value:02X}")),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::UI_FONT_SIZE))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(rgb(theme::YELLOW))
                                    .child(if is_sp { "< SP" } else { "" }),
                            )
                    })),
            )
    }

    fn display_panel(&self, height: f32) -> impl IntoElement {
        widgets::panel()
            .h(px(height))
            .child(
                widgets::panel_header("DISPLAY").child(
                    div()
                        .text_size(px(theme::UI_FONT_SIZE))
                        .font_family(theme::MONO_FONT)
                        .text_color(rgb(theme::MUTED))
                        .child("64x32  $F100"),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .p_1()
                    .child(DisplayElement::new(self.system.display())),
            )
    }

    fn console_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let lines = self.system.console().lines(CONSOLE_LINES);
        let mut rendered: Vec<String> = lines
            .into_iter()
            .map(|line| truncate_chars(&line, 68))
            .collect();
        if rendered.is_empty() {
            rendered.push("No output yet. Write a byte to $F000.".to_string());
        }
        let empty = self.system.console().text().is_empty();

        widgets::panel()
            .flex_1()
            .min_h(px(100.0))
            .child(widgets::panel_header("CONSOLE").child(widgets::tiny_button(
                "clear-console",
                "CLEAR",
                cx.listener(|studio, _: &ClickEvent, _window, cx| {
                    studio.clear_console(cx);
                }),
            )))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .bg(rgb(theme::CONSOLE_BG))
                    .p_2()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .gap_1()
                    .children(rendered.into_iter().map(|line| {
                        div()
                            .font_family(theme::MONO_FONT)
                            .text_size(px(theme::UI_FONT_SIZE))
                            .text_color(rgb(if empty { theme::MUTED } else { theme::GREEN }))
                            .whitespace_nowrap()
                            .child(line)
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(theme::BORDER))
                    .child(
                        div()
                            .text_size(px(theme::UI_FONT_SIZE))
                            .text_color(rgb(theme::MUTED))
                            .child("KEYS"),
                    )
                    .children(
                        [
                            ("a", "A", b'A'),
                            ("b", "B", b'B'),
                            ("c", "C", b'C'),
                            ("space", "SPACE", b' '),
                            ("enter", "ENTER", b'\r'),
                        ]
                        .into_iter()
                        .map(|(id, label, byte)| {
                            widgets::tiny_button(
                                id_key(id),
                                label,
                                cx.listener(move |studio, _: &ClickEvent, _window, cx| {
                                    studio.press_key(byte, label, cx);
                                }),
                            )
                        }),
                    ),
            )
    }

    fn memory_panel(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let rows = self.memory_rows.max(1);
        let end = self
            .mem_start
            .wrapping_add((rows * 16) as u16)
            .wrapping_sub(1);
        widgets::panel()
            .h(px(height))
            .child(
                widgets::panel_header("MEMORY").child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(theme::MUTED))
                                .child(format!("${:04X}-${:04X}", self.mem_start, end)),
                        )
                        .child(widgets::tiny_button(
                            "mem-follow",
                            "PC",
                            cx.listener(|studio, _: &ClickEvent, _window, cx| {
                                studio.jump_memory_to_pc(cx);
                            }),
                        ))
                        .child(widgets::tiny_button(
                            "mem-up",
                            "-100",
                            cx.listener(|studio, _: &ClickEvent, _window, cx| {
                                studio.page_memory(-1, cx);
                            }),
                        ))
                        .child(widgets::tiny_button(
                            "mem-down",
                            "+100",
                            cx.listener(|studio, _: &ClickEvent, _window, cx| {
                                studio.page_memory(1, cx);
                            }),
                        ))
                        .child(
                            div()
                                .text_size(px(theme::UI_FONT_SIZE))
                                .font_family(theme::MONO_FONT)
                                .text_color(rgb(if self.follow_pc {
                                    theme::GREEN
                                } else {
                                    theme::MUTED
                                }))
                                .child(if self.follow_pc { "FOLLOW" } else { "" }),
                        ),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .p_2()
                    .flex()
                    .flex_col()
                    .on_scroll_wheel(cx.listener(Self::on_scroll_memory))
                    .children((0..rows).map(|row| {
                        let row_address = self.mem_start.wrapping_add((row * 16) as u16);
                        let pc = self.cpu.pc;
                        let pc_row = pc >= row_address && pc < row_address.wrapping_add(16);
                        let bytes: Vec<u8> = (0..16usize)
                            .map(|column| self.system.peek(row_address.wrapping_add(column as u16)))
                            .collect();
                        let ascii: String = bytes
                            .iter()
                            .map(|byte| {
                                if (0x20..=0x7E).contains(byte) {
                                    *byte as char
                                } else {
                                    '.'
                                }
                            })
                            .collect();

                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(17.0))
                            .line_height(px(17.0))
                            .when(pc_row, |row| row.bg(rgb(theme::ACCENT_DIM)))
                            .font_family(theme::MONO_FONT)
                            .text_size(px(theme::UI_FONT_SIZE))
                            .child(
                                div()
                                    .w(px(46.0))
                                    .text_color(rgb(theme::MUTED))
                                    .child(format!("{row_address:04X}")),
                            )
                            .children((0..16usize).map(|column| {
                                let address = row_address.wrapping_add(column as u16);
                                let value = bytes[column];
                                div()
                                    .w(px(18.0))
                                    .text_color(rgb(if address == pc {
                                        theme::ACCENT
                                    } else if address == 0x0100 + self.cpu.sp as u16 {
                                        theme::YELLOW
                                    } else {
                                        theme::TEXT
                                    }))
                                    .child(format!("{value:02X}"))
                            }))
                            .child(div().w(px(8.0)).text_color(rgb(theme::BORDER)).child("|"))
                            .child(div().text_color(rgb(theme::MUTED)).child(ascii))
                    })),
            )
    }

    fn problems_strip(&self) -> impl IntoElement {
        let shown = self.problems.iter().take(3);
        let remaining = self.problems.len().saturating_sub(3);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .border_1()
            .border_color(rgb(theme::RED))
            .bg(rgb(theme::ERROR_BG))
            .p_2()
            .child(
                div()
                    .text_size(px(theme::UI_FONT_SIZE))
                    .font_family(theme::MONO_FONT)
                    .text_color(rgb(theme::RED))
                    .child(format!(
                        "ASSEMBLY FAILED  ({} error{})",
                        self.problems.len(),
                        if self.problems.len() == 1 { "" } else { "s" }
                    )),
            )
            .children(shown.map(|problem| {
                div()
                    .text_size(px(theme::UI_FONT_SIZE))
                    .font_family(theme::MONO_FONT)
                    .text_color(rgb(theme::TEXT))
                    .whitespace_nowrap()
                    .child(format!("line {}: {}", problem.line, problem.message))
            }))
            .when(remaining > 0, |strip| {
                strip.child(
                    div()
                        .text_size(px(theme::UI_FONT_SIZE))
                        .text_color(rgb(theme::MUTED))
                        .child(format!("... and {remaining} more")),
                )
            })
    }

    fn status_bar(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(layout::STATUS_HEIGHT))
            .px_2()
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::PANEL_ALT))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(theme::UI_FONT_SIZE))
                    .font_family(theme::MONO_FONT)
                    .text_color(rgb(if self.problems.is_empty() {
                        theme::TEXT
                    } else {
                        theme::RED
                    }))
                    .child(self.status.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(theme::UI_FONT_SIZE))
                    .font_family(theme::MONO_FONT)
                    .text_color(rgb(theme::MUTED))
                    .child(format!(
                        "PC ${:04X}   A ${:02X}  X ${:02X}  Y ${:02X}   SP $01{:02X}   {} cycles",
                        self.cpu.pc,
                        self.cpu.a,
                        self.cpu.x,
                        self.cpu.y,
                        self.cpu.sp,
                        format_number(self.cpu.cycles)
                    )),
            )
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let metrics = layout::resolve(
            self.panels,
            viewport.width / px(1.0),
            viewport.height / px(1.0),
        );

        self.stack_rows = (((metrics.top_height - 29.0 - 8.0) / 17.0).floor() as usize).max(1);
        self.listing_rows =
            (((metrics.listing_height - 29.0 - 17.0 - 8.0) / 17.0).floor() as usize).max(1);
        self.memory_rows = (((metrics.memory_height - 29.0 - 16.0) / 17.0).floor() as usize).max(1);

        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .gap_2()
            .p(px(layout::ROOT_PADDING))
            .bg(rgb(theme::BG))
            .text_color(rgb(theme::TEXT))
            .text_size(px(theme::UI_FONT_SIZE))
            .line_height(px(19.0))
            .font_family(theme::MONO_FONT)
            .key_context("Studio")
            .on_action(cx.listener(Self::on_assemble))
            .on_action(cx.listener(Self::on_run_pause))
            .on_action(cx.listener(Self::on_step))
            .on_action(cx.listener(Self::on_reset))
            .on_drag_move::<SplitterDrag>(cx.listener(Self::on_split_drag))
            .child(self.toolbar(cx));

        let mut left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0));
        if !self.problems.is_empty() {
            left = left.child(div().pb_2().child(self.problems_strip()));
        }
        left = left
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(self.editor_panel(cx)),
            )
            .child(self.splitter_handle("split-listing", Splitter::Listing, cx))
            .child(self.listing_panel(metrics.listing_height, cx));

        root.child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .child(left)
                .child(self.splitter_handle("split-sidebar", Splitter::Sidebar, cx))
                .child(
                    div()
                        .w(px(metrics.sidebar_width))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .min_h(px(0.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .h(px(metrics.top_height))
                                .flex_none()
                                .child(self.registers_panel())
                                .child(self.splitter_handle(
                                    "split-cpu-stack",
                                    Splitter::CpuStack,
                                    cx,
                                ))
                                .child(self.stack_panel(metrics.stack_width, cx)),
                        )
                        .child(self.splitter_handle("split-top", Splitter::TopRow, cx))
                        .child(self.display_panel(metrics.display_height))
                        .child(self.splitter_handle("split-display", Splitter::Display, cx))
                        .child(self.memory_panel(metrics.memory_height, cx))
                        .child(self.splitter_handle("split-memory", Splitter::Memory, cx))
                        .child(self.console_panel(cx)),
                ),
        )
        .child(self.status_bar())
    }
}

fn register_row(label: &'static str, value: String, color: u32) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(17.0))
        .line_height(px(17.0))
        .child(
            div()
                .text_size(px(theme::UI_FONT_SIZE))
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
        .child(
            div()
                .font_family(theme::MONO_FONT)
                .text_size(px(theme::UI_FONT_SIZE))
                .text_color(rgb(color))
                .child(value),
        )
}

fn flag_box(letter: &'static str, active: bool) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(20.0))
        .h(px(19.0))
        .line_height(px(19.0))
        .border_1()
        .border_color(rgb(if active {
            theme::ACCENT
        } else {
            theme::MUTED_DIM
        }))
        .bg(rgb(if active { theme::ACCENT } else { theme::BG }))
        .text_size(px(theme::UI_FONT_SIZE))
        .font_family(theme::MONO_FONT)
        .text_color(rgb(if active { theme::BG } else { theme::MUTED_DIM }))
        .child(letter)
}

fn format_number(value: u64) -> String {
    let text = value.to_string();
    let mut formatted = String::with_capacity(text.len() + text.len() / 3);
    for (index, character) in text.chars().enumerate() {
        if index > 0 && (text.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(character);
    }
    formatted
}

fn truncate_chars(text: &str, max: usize) -> String {
    let mut result: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        result.push('~');
    }
    result
}

/// Key-injection button ids need to be unique within the element tree.
fn id_key(id: &str) -> &'static str {
    match id {
        "a" => "key-a",
        "b" => "key-b",
        "c" => "key-c",
        "space" => "key-space",
        "enter" => "key-enter",
        _ => "key-unknown",
    }
}

fn build_listing(source: &str, program: &Program) -> Vec<ListingRow> {
    let lines: Vec<&str> = source.lines().collect();
    program
        .source_map
        .iter()
        .filter(|mapping| mapping.len > 0)
        .map(|mapping| ListingRow {
            address: mapping.address,
            bytes: gather_bytes(program, mapping.address, mapping.len),
            text: lines
                .get(mapping.line.saturating_sub(1))
                .copied()
                .unwrap_or("")
                .to_string(),
        })
        .collect()
}

fn gather_bytes(program: &Program, address: u16, len: u16) -> Vec<u8> {
    (0..len)
        .map(|offset| {
            let address = address.wrapping_add(offset);
            program
                .segments
                .iter()
                .rev()
                .find_map(|segment| {
                    let start = segment.address as u32;
                    let end = start + segment.bytes.len() as u32;
                    let current = address as u32;
                    if current >= start && current < end {
                        Some(segment.bytes[(current - start) as usize])
                    } else {
                        None
                    }
                })
                .unwrap_or(0)
        })
        .collect()
}

fn format_listing_bytes(bytes: &[u8]) -> String {
    let shown = bytes
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    if bytes.len() > 6 {
        format!("{shown} ..")
    } else {
        shown
    }
}

fn breakpoint_addresses(program: &Program, breakpoints: &BTreeSet<usize>) -> BTreeSet<u16> {
    program
        .source_map
        .iter()
        .filter(|mapping| mapping.len > 0 && breakpoints.contains(&mapping.line))
        .map(|mapping| mapping.address)
        .collect()
}

#[cfg(test)]
mod breakpoint_tests {
    use super::*;

    #[test]
    fn maps_breakpoint_lines_to_instruction_addresses() {
        let program = assemble(".org $0600\nstart:\n  lda #1\n  sta $0200\n  brk\n")
            .expect("sample should assemble");
        let breakpoints = BTreeSet::from([3, 4, 5]);

        assert_eq!(
            breakpoint_addresses(&program, &breakpoints),
            BTreeSet::from([0x0600, 0x0602, 0x0605])
        );
    }

    #[test]
    fn ignores_lines_without_machine_code() {
        let program = assemble(".org $0600\n; comment\nstart:\n  nop\n").expect("assembly");
        assert!(breakpoint_addresses(&program, &BTreeSet::from([1, 2, 3])).is_empty());
        assert_eq!(
            breakpoint_addresses(&program, &BTreeSet::from([4])),
            BTreeSet::from([0x0600])
        );
    }
}
