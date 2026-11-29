//! Drag-to-reorder over a column of rows: where a drop would land, the outline position it
//! means, the insertion line, and the scroll near the edges. The outline view and the Navigator
//! share it, so the same pointer lands in the same gap in both.

use egui::{Id, Painter, Pos2, Rect, Stroke, pos2};

/// Egui temp-data id of the Navigator's rows of the last frame: `Vec<(outline position, Rect)>`.
pub fn navigator_rows_id() -> Id {
    Id::new("navigator-rows")
}

/// Egui temp-data id of the scene index the Navigator drew as selected last frame: `Option<usize>`.
pub fn navigator_current_id() -> Id {
    Id::new("navigator-current")
}

/// The gap a pointer at height `y` is nearest: 0 is before the first row, `rows.len()` after the last.
pub fn gap_at(rows: &[Rect], y: f32) -> usize {
    rows.iter().position(|r| y < r.center().y).unwrap_or(rows.len())
}

/// The outline position item `from` ends up at when dropped in `gap`; `None` when that is where it already is.
pub fn target(from: usize, gap: usize) -> Option<usize> {
    let to = if gap > from { gap - 1 } else { gap };
    (to != from).then_some(to)
}

/// Draw the insertion line of `gap` from `left` to the right edge of the first row.
pub fn paint_line(painter: &Painter, rows: &[Rect], gap: usize, left: Option<f32>, color: egui::Color32) {
    let Some(first) = rows.first() else { return };
    let y = rows.get(gap).map_or_else(|| rows.last().map_or(0.0, |r| r.bottom() + 2.0), |r| r.top() - 2.0);
    painter.line_segment([pos2(left.unwrap_or(first.left()), y), pos2(first.right(), y)], Stroke::new(2.5, color));
}

/// Points scrolled per frame while the pointer is within [`EDGE`] of a list's top or bottom edge:
/// positive scrolls towards the start, negative towards the end, zero away from the edges.
pub fn edge_scroll(list: Rect, pointer: Pos2) -> f32 {
    const EDGE: f32 = 28.0;
    const MAX_STEP: f32 = 14.0;
    if !list.x_range().contains(pointer.x) {
        return 0.0;
    }
    let (above, below) = (list.top() + EDGE - pointer.y, pointer.y - (list.bottom() - EDGE));
    if above > 0.0 {
        (above / EDGE).min(1.0) * MAX_STEP
    } else if below > 0.0 {
        -(below / EDGE).min(1.0) * MAX_STEP
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use egui::vec2;

    use super::*;

    fn column(n: usize) -> Vec<Rect> {
        (0..n).map(|i| Rect::from_min_size(pos2(0.0, i as f32 * 30.0), vec2(100.0, 26.0))).collect()
    }

    #[test]
    fn a_pointer_picks_the_gap_by_the_row_centres() {
        let rows = column(3);
        assert_eq!(gap_at(&rows, -5.0), 0);
        assert_eq!(gap_at(&rows, 12.9), 0);
        assert_eq!(gap_at(&rows, 13.1), 1);
        assert_eq!(gap_at(&rows, 200.0), 3, "past the last row");
        assert_eq!(gap_at(&[], 5.0), 0);
    }

    #[test]
    fn dropping_in_the_gap_above_or_below_itself_moves_nothing() {
        assert_eq!(target(2, 2), None);
        assert_eq!(target(2, 3), None);
        assert_eq!(target(2, 1), Some(1));
        assert_eq!(target(2, 4), Some(3));
        assert_eq!(target(0, 0), None);
        assert_eq!(target(0, 3), Some(2));
    }

    #[test]
    fn the_list_scrolls_only_near_its_edges() {
        let list = Rect::from_min_max(pos2(0.0, 100.0), pos2(200.0, 400.0));
        assert_eq!(edge_scroll(list, pos2(50.0, 250.0)), 0.0);
        assert!(edge_scroll(list, pos2(50.0, 101.0)) > 0.0, "top edge scrolls up");
        assert!(edge_scroll(list, pos2(50.0, 399.0)) < 0.0, "bottom edge scrolls down");
        assert_eq!(edge_scroll(list, pos2(250.0, 101.0)), 0.0, "beside the list");
        assert_eq!(edge_scroll(list, pos2(50.0, 128.1)), 0.0, "min of the zone");
        assert!(edge_scroll(list, pos2(50.0, 127.9)) > 0.0, "max of the zone");
    }
}
