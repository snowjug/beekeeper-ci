//! Where windows go when the user asks for them to be arranged (`shared/hive/tools/windows/layout.ts`): snapped to a
//! part of a monitor, moved to another one, tiled, or their state changed. All in physical pixels of the virtual screen.

use crate::scroll::engine::Area;

/// A monitor: all of it, and the part that the taskbar leaves free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub bounds: Area,
    pub work: Area,
    pub dpi: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Normal,
    Minimized,
    Maximized,
}

/// A window that can be arranged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    pub id: u64,
    pub pid: u32,
    /// The program's file name, without ".exe".
    pub app: String,
    /// The frame that is seen.
    pub frame: Area,
    pub state: State,
    pub resizable: bool,
}

/// What is looked at before anything is moved: the windows, the one on top first, the monitors, and the window that was
/// in front when the bar was opened.
#[derive(Debug, Clone, Default)]
pub struct Desktop {
    pub windows: Vec<Window>,
    pub monitors: Vec<Monitor>,
    pub noted: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Place(Area),
    Maximize,
    Minimize,
    Restore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub id: u64,
    pub target: Target,
}

/// What came of the moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Arranged {
    /// Windows that ended as they were sent.
    pub fit: usize,
    /// Windows that changed, fully or in part, and can be put back.
    pub changed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NoWindows,
    NoMonitor,
    TooMany,
    OneMonitor,
    NoMonitorThatWay,
}

/// The least that a tiling gives a window.
const MIN_CELL: (i32, i32) = (100, 60);
/// The step of a cascade at 96 dpi.
const CASCADE_STEP: i64 = 32;

/// The moves for `operation` (the parsed request's) on `windows`, the one on top first. A minimized window is only
/// given a state.
pub fn plan(
    operation: &serde_json::Value,
    windows: &[Window],
    monitors: &[Monitor],
) -> Result<Vec<Move>, Failure> {
    let kind = operation["kind"].as_str().unwrap_or_default();
    let shown: Vec<&Window> = windows
        .iter()
        .filter(|window| kind == "state" || window.state != State::Minimized)
        .collect();
    let first = *shown.first().ok_or(Failure::NoWindows)?;
    if kind == "state" {
        let target = match operation["state"].as_str() {
            Some("maximize") => Target::Maximize,
            Some("minimize") => Target::Minimize,
            _ => Target::Restore,
        };
        return Ok(shown
            .iter()
            .map(|window| Move {
                id: window.id,
                target,
            })
            .collect());
    }
    if monitors.is_empty() {
        return Err(Failure::NoMonitor);
    }
    match kind {
        "snap" => {
            let place = operation["where"].as_str().unwrap_or_default();
            Ok(shown
                .iter()
                .map(|window| {
                    let work = monitor_of(window.frame, monitors).work;
                    placed(window, snap(work, place), work, true)
                })
                .collect())
        }
        "monitor" => other_monitor(&shown, monitors, operation["to"].as_str().unwrap_or("next")),
        _ => tile(
            operation["how"].as_str().unwrap_or("grid"),
            &shown,
            monitor_of(first.frame, monitors),
        ),
    }
}

/// A part of a work area: halves, quarters and thirds cover it exactly, the rest going right and down.
pub(crate) fn snap(work: Area, place: &str) -> Area {
    let Area {
        x,
        y,
        width,
        height,
    } = work;
    let (half_width, half_height, third) = (width / 2, height / 2, width / 3);
    let area = |x, y, width, height| Area {
        x,
        y,
        width,
        height,
    };
    match place {
        "left" => area(x, y, half_width, height),
        "right" => area(x + half_width, y, width - half_width, height),
        "top" => area(x, y, width, half_height),
        "bottom" => area(x, y + half_height, width, height - half_height),
        "top-left" => area(x, y, half_width, half_height),
        "top-right" => area(x + half_width, y, width - half_width, half_height),
        "bottom-left" => area(x, y + half_height, half_width, height - half_height),
        "bottom-right" => area(
            x + half_width,
            y + half_height,
            width - half_width,
            height - half_height,
        ),
        "left-third" => area(x, y, third, height),
        "middle-third" => area(x + third, y, third, height),
        "right-third" => area(x + 2 * third, y, width - 2 * third, height),
        "left-two-thirds" => area(x, y, 2 * third, height),
        "right-two-thirds" => area(x + third, y, width - third, height),
        // The middle: 60% of the width and 70% of the height.
        _ => {
            let (w, h) = (tenths(width, 6), tenths(height, 7));
            area(x + (width - w) / 2, y + (height - h) / 2, w, h)
        }
    }
}

fn tenths(size: i32, part: i32) -> i32 {
    (i64::from(size) * i64::from(part) / 10) as i32
}

/// The monitor that holds the frame's centre, else the one with the most of it, else the nearest.
pub fn monitor_of(frame: Area, monitors: &[Monitor]) -> &Monitor {
    let (cx, cy) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    let holds = |m: &&Monitor| {
        let b = m.bounds;
        b.x <= cx && cx < b.x + b.width && b.y <= cy && cy < b.y + b.height
    };
    if let Some(found) = monitors.iter().find(holds) {
        return found;
    }
    let overlap = |m: &Monitor| {
        let b = m.bounds;
        let width = (b.x + b.width).min(frame.x + frame.width) - b.x.max(frame.x);
        let height = (b.y + b.height).min(frame.y + frame.height) - b.y.max(frame.y);
        i64::from(width.max(0)) * i64::from(height.max(0))
    };
    let distance = |m: &Monitor| {
        let gap = |p: i32, start: i32, size: i32| {
            i64::from(if p < start {
                start - p
            } else {
                (p - (start + size - 1)).max(0)
            })
        };
        let across = gap(cx, m.bounds.x, m.bounds.width);
        let down = gap(cy, m.bounds.y, m.bounds.height);
        across * across + down * down
    };
    // The first of those that are as good.
    let most = monitors.iter().rev().max_by_key(|m| overlap(m));
    match most {
        Some(most) if overlap(most) > 0 => most,
        _ => monitors
            .iter()
            .min_by_key(|m| distance(m))
            .unwrap_or(&monitors[0]),
    }
}

/// A window takes its region; one that cannot be sized keeps its size, in the middle of the region or at its top-left,
/// inside the work area.
fn placed(window: &Window, region: Area, work: Area, centred: bool) -> Move {
    let area = if window.resizable {
        region
    } else {
        let size = window.frame;
        let fits = size.width <= region.width && size.height <= region.height;
        let at = if centred && fits {
            (
                region.x + (region.width - size.width) / 2,
                region.y + (region.height - size.height) / 2,
            )
        } else {
            (region.x, region.y)
        };
        inside(
            Area {
                x: at.0,
                y: at.1,
                ..size
            },
            work,
        )
    };
    Move {
        id: window.id,
        target: Target::Place(area),
    }
}

fn inside(area: Area, work: Area) -> Area {
    let start = |at: i32, size: i32, from: i32, room: i32| at.min(from + room - size).max(from);
    Area {
        x: start(area.x, area.width, work.x, work.width),
        y: start(area.y, area.height, work.y, work.height),
        ..area
    }
}

/// To the next, previous, second or last monitor (ordered from the left), or the one at a side; the window keeps its
/// share of the work area.
fn other_monitor(
    windows: &[&Window],
    monitors: &[Monitor],
    to: &str,
) -> Result<Vec<Move>, Failure> {
    if monitors.len() < 2 {
        return Err(Failure::OneMonitor);
    }
    let mut order: Vec<&Monitor> = monitors.iter().collect();
    order.sort_by_key(|m| (m.bounds.x, m.bounds.y));
    let mut moves = Vec::new();
    for window in windows {
        let from = monitor_of(window.frame, monitors);
        let at = order.iter().position(|m| *m == from).unwrap_or(0);
        let destination = match to {
            "previous" => Some(order[(at + order.len() - 1) % order.len()]),
            "second" => order.get(1).copied(),
            "last" => order.last().copied(),
            "left" | "right" => at_side(&order, from, to == "right"),
            _ => Some(order[(at + 1) % order.len()]),
        }
        .ok_or(Failure::NoMonitorThatWay)?;
        // One already there is left as it is: placing a maximized window would restore it.
        if destination != from {
            let area = carried(window, from.work, destination.work);
            let target = Target::Place(area);
            moves.push(Move {
                id: window.id,
                target,
            });
        }
    }
    Ok(moves)
}

/// The monitor whose centre is beyond that edge of `from`, the nearest.
fn at_side<'a>(order: &[&'a Monitor], from: &Monitor, right: bool) -> Option<&'a Monitor> {
    let apart = |m: &Monitor| {
        let across = 2 * i64::from(m.bounds.x - from.bounds.x)
            + i64::from(m.bounds.width - from.bounds.width);
        let down = 2 * i64::from(m.bounds.y - from.bounds.y)
            + i64::from(m.bounds.height - from.bounds.height);
        across * across + down * down
    };
    order
        .iter()
        .copied()
        .filter(|m| {
            let centre = 2 * m.bounds.x + m.bounds.width;
            if right {
                centre > 2 * (from.bounds.x + from.bounds.width)
            } else {
                centre < 2 * from.bounds.x
            }
        })
        .min_by_key(|m| apart(m))
}

fn carried(window: &Window, from: Area, to: Area) -> Area {
    if window.state == State::Maximized {
        return to;
    }
    let scaled = |value: i32, from: i32, to: i32| {
        // Rounded, a half going up.
        let from = i64::from(from.max(1));
        ((2 * i64::from(value) * i64::from(to) + from).div_euclid(2 * from)) as i32
    };
    let frame = window.frame;
    let x = to.x + scaled(frame.x - from.x, from.width, to.width);
    let y = to.y + scaled(frame.y - from.y, from.height, to.height);
    let (width, height) = if window.resizable {
        (
            scaled(frame.width, from.width, to.width).clamp(1, to.width.max(1)),
            scaled(frame.height, from.height, to.height).clamp(1, to.height.max(1)),
        )
    } else {
        (frame.width, frame.height)
    };
    inside(
        Area {
            x,
            y,
            width,
            height,
        },
        to,
    )
}

fn tile(how: &str, windows: &[&Window], monitor: &Monitor) -> Result<Vec<Move>, Failure> {
    let most = match how {
        "grid" => 9,
        "cascade" => 8,
        _ => 4,
    };
    let count = windows.len();
    if count > most {
        return Err(Failure::TooMany);
    }
    let work = monitor.work;
    let count = i32::try_from(count).map_err(|_| Failure::TooMany)?;
    // The `index`th of `parts` of a span, the last taking what is left over.
    let share = |start: i32, size: i32, parts: i32, index: i32| {
        let each = size / parts;
        let taken = if index == parts - 1 {
            size - index * each
        } else {
            each
        };
        (start + index * each, taken)
    };
    let cell = |index: i32| match how {
        "side-by-side" => {
            let (x, width) = share(work.x, work.width, count, index);
            Area { x, width, ..work }
        }
        "stacked" => {
            let (y, height) = share(work.y, work.height, count, index);
            Area { y, height, ..work }
        }
        "cascade" => {
            let (width, height) = (tenths(work.width, 7), tenths(work.height, 7));
            let step = (CASCADE_STEP * i64::from(monitor.dpi) + 48) / 96;
            let offset = index * i32::try_from(step.max(1)).unwrap_or(32);
            Area {
                x: work.x + offset.min(work.width - width),
                y: work.y + offset.min(work.height - height),
                width,
                height,
            }
        }
        _ => {
            let columns = (1..=count).find(|c| c * c >= count).unwrap_or(1);
            let rows = (count + columns - 1) / columns;
            let row = index / columns;
            let (y, height) = share(work.y, work.height, rows, row);
            let in_row = columns.min(count - row * columns);
            let (x, width) = share(work.x, work.width, in_row, index % columns);
            Area {
                x,
                y,
                width,
                height,
            }
        }
    };
    let cells: Vec<Area> = (0..count).map(cell).collect();
    if cells
        .iter()
        .any(|c| c.width < MIN_CELL.0 || c.height < MIN_CELL.1)
    {
        return Err(Failure::TooMany);
    }
    Ok(windows
        .iter()
        .zip(cells)
        .map(|(window, cell)| placed(window, cell, work, how != "cascade"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn halves_thirds_tiles_and_the_next_monitor_cover_the_work_area_exactly() {
        let left = Monitor {
            bounds: area(0, 0, 1921, 1080),
            work: area(0, 0, 1921, 1040),
            dpi: 96,
        };
        let right = Monitor {
            bounds: area(1921, 0, 1280, 720),
            work: area(1921, 0, 1280, 680),
            dpi: 96,
        };
        let window = |id| Window {
            id,
            frame: area(10, 10, 800, 600),
            resizable: true,
            ..Window::default()
        };
        let places = |moves: Vec<Move>| -> Vec<Area> {
            moves
                .iter()
                .filter_map(|m| match m.target {
                    Target::Place(a) => Some(a),
                    _ => None,
                })
                .collect()
        };
        let snap = |place: &str| {
            places(
                plan(
                    &json!({ "kind": "snap", "where": place }),
                    &[window(1)],
                    &[left],
                )
                .unwrap(),
            )
        };
        assert_eq!(snap("right"), [area(960, 0, 961, 1040)]);
        assert_eq!(snap("right-third"), [area(1280, 0, 641, 1040)]);
        let three = [window(1), window(2), window(3)];
        let grid = plan(&json!({ "kind": "tile", "how": "grid" }), &three, &[left]).unwrap();
        assert_eq!(
            places(grid),
            [
                area(0, 0, 960, 520),
                area(960, 0, 961, 520),
                area(0, 520, 1921, 520)
            ]
        );
        let next = json!({ "kind": "monitor", "to": "next" });
        let moved = plan(&next, &[window(1)], &[right, left]).unwrap();
        assert_eq!(places(moved), [area(1928, 7, 533, 392)]);
        assert_eq!(plan(&next, &[window(1)], &[left]), Err(Failure::OneMonitor));
        let way = json!({ "kind": "monitor", "to": "left" });
        assert_eq!(
            plan(&way, &[window(1)], &[left, right]),
            Err(Failure::NoMonitorThatWay)
        );
    }
}
