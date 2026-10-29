//! Edge-driven panel sizing.
//!
//! The workbench is a tree of split regions. Each splitter only changes the
//! two regions that meet at its edge; flexible siblings absorb the difference.
//! Sizes are kept in pixels and clamped to usable minimums at render time.

pub const SPLITTER_SIZE: f32 = 6.0;
pub const ROOT_PADDING: f32 = 10.0;
pub const TOOLBAR_HEIGHT: f32 = 42.0;
pub const STATUS_HEIGHT: f32 = 29.0;
pub const ROOT_GAP: f32 = 8.0;

pub const EDITOR_MIN_WIDTH: f32 = 420.0;
pub const SIDEBAR_MIN_WIDTH: f32 = 420.0;
pub const LISTING_MIN_HEIGHT: f32 = 140.0;
pub const EDITOR_MIN_HEIGHT: f32 = 220.0;
pub const CPU_MIN_WIDTH: f32 = 220.0;
pub const STACK_MIN_WIDTH: f32 = 180.0;
pub const TOP_MIN_HEIGHT: f32 = 212.0;
pub const DISPLAY_MIN_HEIGHT: f32 = 120.0;
pub const MEMORY_MIN_HEIGHT: f32 = 150.0;
pub const CONSOLE_MIN_HEIGHT: f32 = 100.0;

const DEFAULT_SIDEBAR_WIDTH: f32 = 540.0;
const DEFAULT_LISTING_HEIGHT: f32 = 260.0;
const DEFAULT_STACK_WIDTH: f32 = 270.0;
const DEFAULT_TOP_HEIGHT: f32 = 212.0;
const DEFAULT_DISPLAY_HEIGHT: f32 = 182.0;
const DEFAULT_MEMORY_HEIGHT: f32 = 270.0;

/// The edge being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Splitter {
    /// Between the editor column and the right sidebar.
    Sidebar,
    /// Between the editor and the machine-code listing.
    Listing,
    /// Between the CPU and stack panels.
    CpuStack,
    /// Between the CPU/stack row and the display.
    TopRow,
    /// Between the display and memory.
    Display,
    /// Between the memory and console.
    Memory,
}

impl Splitter {
    /// True when the divider is vertical and changes column widths.
    pub const fn resizes_columns(self) -> bool {
        matches!(self, Splitter::Sidebar | Splitter::CpuStack)
    }
}

/// User-adjustable sizes, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelSizes {
    pub sidebar_width: f32,
    pub listing_height: f32,
    pub stack_width: f32,
    pub top_height: f32,
    pub display_height: f32,
    pub memory_height: f32,
}

impl Default for PanelSizes {
    fn default() -> Self {
        Self {
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            listing_height: DEFAULT_LISTING_HEIGHT,
            stack_width: DEFAULT_STACK_WIDTH,
            top_height: DEFAULT_TOP_HEIGHT,
            display_height: DEFAULT_DISPLAY_HEIGHT,
            memory_height: DEFAULT_MEMORY_HEIGHT,
        }
    }
}

impl PanelSizes {
    /// Snapshot the currently visible sizes, after constraints have been applied.
    pub fn from_metrics(metrics: LayoutMetrics) -> Self {
        Self {
            sidebar_width: metrics.sidebar_width,
            listing_height: metrics.listing_height,
            stack_width: metrics.stack_width,
            top_height: metrics.top_height,
            display_height: metrics.display_height,
            memory_height: metrics.memory_height,
        }
    }

    pub fn reset(&mut self, splitter: Splitter) {
        match splitter {
            Splitter::Sidebar => self.sidebar_width = DEFAULT_SIDEBAR_WIDTH,
            Splitter::Listing => self.listing_height = DEFAULT_LISTING_HEIGHT,
            Splitter::CpuStack => self.stack_width = DEFAULT_STACK_WIDTH,
            Splitter::TopRow => {
                self.top_height = DEFAULT_TOP_HEIGHT;
                self.display_height = DEFAULT_DISPLAY_HEIGHT;
            }
            Splitter::Display => {
                self.display_height = DEFAULT_DISPLAY_HEIGHT;
                self.memory_height = DEFAULT_MEMORY_HEIGHT;
            }
            Splitter::Memory => self.memory_height = DEFAULT_MEMORY_HEIGHT,
        }
    }
}

/// Sizes after window constraints have been applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutMetrics {
    pub main_width: f32,
    pub main_height: f32,
    pub sidebar_width: f32,
    pub left_width: f32,
    pub listing_height: f32,
    pub editor_height: f32,
    pub stack_width: f32,
    pub cpu_width: f32,
    pub top_height: f32,
    pub display_height: f32,
    pub memory_height: f32,
    pub console_height: f32,
}

/// Resolve stored sizes against the available window content area.
pub fn resolve(sizes: PanelSizes, viewport_width: f32, viewport_height: f32) -> LayoutMetrics {
    let main_width = (viewport_width - ROOT_PADDING * 2.0).max(0.0);
    let main_height =
        (viewport_height - ROOT_PADDING * 2.0 - TOOLBAR_HEIGHT - STATUS_HEIGHT - ROOT_GAP * 2.0)
            .max(0.0);

    let max_sidebar = (main_width - SPLITTER_SIZE - EDITOR_MIN_WIDTH).max(0.0);
    let sidebar_width = clamp_size(sizes.sidebar_width, SIDEBAR_MIN_WIDTH, max_sidebar);
    let left_width = (main_width - sidebar_width - SPLITTER_SIZE).max(0.0);

    let max_listing = (main_height - SPLITTER_SIZE - EDITOR_MIN_HEIGHT).max(0.0);
    let listing_height = clamp_size(sizes.listing_height, LISTING_MIN_HEIGHT, max_listing);
    let editor_height = (main_height - listing_height - SPLITTER_SIZE).max(0.0);

    let max_stack = (sidebar_width - SPLITTER_SIZE - CPU_MIN_WIDTH).max(0.0);
    let stack_width = clamp_size(sizes.stack_width, STACK_MIN_WIDTH, max_stack);
    let cpu_width = (sidebar_width - stack_width - SPLITTER_SIZE).max(0.0);

    let available_right = (main_height - SPLITTER_SIZE * 3.0).max(0.0);
    let (top_height, display_height, memory_height, console_height) = fit_right_column(
        sizes.top_height,
        sizes.display_height,
        sizes.memory_height,
        available_right,
    );

    LayoutMetrics {
        main_width,
        main_height,
        sidebar_width,
        left_width,
        listing_height,
        editor_height,
        stack_width,
        cpu_width,
        top_height,
        display_height,
        memory_height,
        console_height,
    }
}

/// Apply a drag to the original sizes. `dx`/`dy` are total movement since the
/// drag began.
pub fn resize(
    start: PanelSizes,
    splitter: Splitter,
    dx: f32,
    dy: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> PanelSizes {
    let metrics = resolve(start, viewport_width, viewport_height);
    let mut next = PanelSizes::from_metrics(metrics);

    match splitter {
        Splitter::Sidebar => {
            let max = (metrics.main_width - SPLITTER_SIZE - EDITOR_MIN_WIDTH).max(0.0);
            next.sidebar_width = clamp_size(metrics.sidebar_width - dx, SIDEBAR_MIN_WIDTH, max);
        }
        Splitter::Listing => {
            let max = (metrics.main_height - SPLITTER_SIZE - EDITOR_MIN_HEIGHT).max(0.0);
            next.listing_height = clamp_size(metrics.listing_height - dy, LISTING_MIN_HEIGHT, max);
        }
        Splitter::CpuStack => {
            let max = (metrics.sidebar_width - SPLITTER_SIZE - CPU_MIN_WIDTH).max(0.0);
            next.stack_width = clamp_size(metrics.stack_width - dx, STACK_MIN_WIDTH, max);
        }
        Splitter::TopRow => {
            let (top, display) = resize_pair(
                metrics.top_height,
                metrics.display_height,
                dy,
                TOP_MIN_HEIGHT,
                DISPLAY_MIN_HEIGHT,
            );
            next.top_height = top;
            next.display_height = display;
        }
        Splitter::Display => {
            let (display, memory) = resize_pair(
                metrics.display_height,
                metrics.memory_height,
                dy,
                DISPLAY_MIN_HEIGHT,
                MEMORY_MIN_HEIGHT,
            );
            next.display_height = display;
            next.memory_height = memory;
        }
        Splitter::Memory => {
            let max = (metrics.main_height
                - SPLITTER_SIZE * 3.0
                - metrics.top_height
                - metrics.display_height
                - CONSOLE_MIN_HEIGHT)
                .max(0.0);
            next.memory_height = clamp_size(metrics.memory_height + dy, MEMORY_MIN_HEIGHT, max);
        }
    }

    next
}

fn resize_pair(a: f32, b: f32, delta: f32, a_min: f32, b_min: f32) -> (f32, f32) {
    let total = a + b;
    let max_a = (total - b_min).max(a_min);
    let a = clamp_size(a + delta, a_min, max_a);
    (a, total - a)
}

fn clamp_size(value: f32, min: f32, max: f32) -> f32 {
    if max <= min {
        max.max(0.0)
    } else {
        value.clamp(min, max)
    }
}

fn fit_right_column(top: f32, display: f32, memory: f32, available: f32) -> (f32, f32, f32, f32) {
    let mins = [TOP_MIN_HEIGHT, DISPLAY_MIN_HEIGHT, MEMORY_MIN_HEIGHT];
    let mut heights = [top.max(mins[0]), display.max(mins[1]), memory.max(mins[2])];

    let max_fixed = (available - CONSOLE_MIN_HEIGHT).max(0.0);
    let sum = heights.iter().sum::<f32>();
    if sum > max_fixed {
        let excess = [
            (heights[0] - mins[0]).max(0.0),
            (heights[1] - mins[1]).max(0.0),
            (heights[2] - mins[2]).max(0.0),
        ];
        let total_excess = excess.iter().sum::<f32>();
        if total_excess > 0.0 {
            let reduce = (sum - max_fixed).min(total_excess);
            for index in 0..heights.len() {
                heights[index] -= excess[index] / total_excess * reduce;
            }
        }
    }

    let sum = heights.iter().sum::<f32>();
    let mut console = (available - sum).max(0.0);
    if sum > available && sum > 0.0 {
        let scale = available / sum;
        for height in &mut heights {
            *height *= scale;
        }
        console = 0.0;
    }

    (heights[0], heights[1], heights[2], console)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 0.01, "{a} != {b}");
    }

    #[test]
    fn defaults_at_900px() {
        let metrics = resolve(PanelSizes::default(), 1440.0, 900.0);
        approx(metrics.main_width, 1420.0);
        approx(metrics.main_height, 793.0);
        approx(metrics.sidebar_width, 540.0);
        approx(metrics.left_width, 874.0);
        approx(metrics.listing_height, 260.0);
        approx(metrics.editor_height, 527.0);
        approx(metrics.stack_width, 270.0);
        approx(metrics.cpu_width, 264.0);
        approx(metrics.top_height, 212.0);
        approx(metrics.display_height, 182.0);
        approx(metrics.memory_height, 270.0);
        approx(metrics.console_height, 111.0);
    }

    #[test]
    fn tiny_window_still_fits() {
        let metrics = resolve(PanelSizes::default(), 1000.0, 760.0);
        assert!(metrics.editor_height >= EDITOR_MIN_HEIGHT);
        assert!(metrics.cpu_width >= CPU_MIN_WIDTH);
        assert!(metrics.top_height >= TOP_MIN_HEIGHT);
        assert!(metrics.display_height >= DISPLAY_MIN_HEIGHT);
        assert!(metrics.memory_height >= MEMORY_MIN_HEIGHT);
        assert!(metrics.console_height >= CONSOLE_MIN_HEIGHT);
        approx(
            metrics.top_height
                + metrics.display_height
                + metrics.memory_height
                + metrics.console_height
                + SPLITTER_SIZE * 3.0,
            metrics.main_height,
        );
    }

    #[test]
    fn sidebar_drag_preserves_total_width() {
        let start = PanelSizes::default();
        let next = resize(start, Splitter::Sidebar, 100.0, 0.0, 1440.0, 900.0);
        approx(next.sidebar_width, 440.0);
        let before = resolve(start, 1440.0, 900.0);
        let after = resolve(next, 1440.0, 900.0);
        approx(
            before.left_width + before.sidebar_width,
            after.left_width + after.sidebar_width,
        );
    }

    #[test]
    fn sidebar_clamps_at_minimum() {
        let start = PanelSizes::default();
        let next = resize(start, Splitter::Sidebar, 1000.0, 0.0, 1440.0, 900.0);
        assert_eq!(next.sidebar_width, SIDEBAR_MIN_WIDTH);
    }

    #[test]
    fn listing_drag_grows_editor_when_moved_down() {
        let start = PanelSizes::default();
        let next = resize(start, Splitter::Listing, 0.0, 50.0, 1440.0, 900.0);
        approx(next.listing_height, 210.0);
        let after = resolve(next, 1440.0, 900.0);
        approx(after.editor_height, 577.0);
    }

    #[test]
    fn top_row_drag_exchanges_with_display() {
        let start = PanelSizes::default();
        let next = resize(start, Splitter::TopRow, 0.0, 20.0, 1440.0, 900.0);
        approx(next.top_height, 232.0);
        approx(next.display_height, 162.0);
        let after = resolve(next, 1440.0, 900.0);
        approx(after.console_height, 111.0);
    }

    #[test]
    fn display_drag_exchanges_with_memory() {
        let start = PanelSizes::default();
        let next = resize(start, Splitter::Display, 0.0, 20.0, 1440.0, 900.0);
        approx(next.display_height, 202.0);
        approx(next.memory_height, 250.0);
    }

    #[test]
    fn memory_drag_shrinks_console() {
        let start = PanelSizes::default();
        let next = resize(start, Splitter::Memory, 0.0, 20.0, 1440.0, 900.0);
        approx(next.memory_height, 281.0);
        let after = resolve(next, 1440.0, 900.0);
        approx(after.console_height, 100.0);
    }

    #[test]
    fn reset_restores_split_defaults() {
        let mut sizes = PanelSizes {
            sidebar_width: 600.0,
            listing_height: 300.0,
            stack_width: 300.0,
            top_height: 240.0,
            display_height: 200.0,
            memory_height: 300.0,
        };
        sizes.reset(Splitter::Sidebar);
        approx(sizes.sidebar_width, DEFAULT_SIDEBAR_WIDTH);
        sizes.reset(Splitter::TopRow);
        approx(sizes.top_height, DEFAULT_TOP_HEIGHT);
        approx(sizes.display_height, DEFAULT_DISPLAY_HEIGHT);
    }
}
