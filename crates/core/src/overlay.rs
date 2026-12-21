//! Where the overlay goes, independent of how it is drawn.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Places a panel of `size` inside `target`, `margin` pixels from a corner.
pub fn place(target: Rect, size: (i32, i32), corner: Corner, margin: i32) -> Rect {
    let (width, height) = size;
    let left = target.x + margin;
    let top = target.y + margin;
    let right = target.x + target.width - width - margin;
    let bottom = target.y + target.height - height - margin;
    let (x, y) = match corner {
        Corner::TopLeft => (left, top),
        Corner::TopRight => (right, top),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
    };
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_each_corner_of_a_secondary_monitor() {
        let target = Rect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let at = |corner| {
            let r = place(target, (200, 100), corner, 10);
            (r.x, r.y)
        };
        assert_eq!(at(Corner::TopLeft), (-1910, 10));
        assert_eq!(at(Corner::TopRight), (-210, 10));
        assert_eq!(at(Corner::BottomLeft), (-1910, 970));
        assert_eq!(at(Corner::BottomRight), (-210, 970));
    }
}
