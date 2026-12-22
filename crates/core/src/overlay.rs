//! Where the overlay goes, independent of how it is drawn.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Places a panel of `size` inside `target`, `margin` (x, y) pixels in from the
/// anchored edges. Horizontal margin does not apply to centred anchors.
pub fn place(target: Rect, size: (i32, i32), anchor: Anchor, margin: (i32, i32)) -> Rect {
    let (width, height) = size;
    let left = target.x + margin.0;
    let center = target.x + (target.width - width) / 2;
    let right = target.x + target.width - width - margin.0;
    let top = target.y + margin.1;
    let bottom = target.y + target.height - height - margin.1;
    let (x, y) = match anchor {
        Anchor::TopLeft => (left, top),
        Anchor::TopCenter => (center, top),
        Anchor::TopRight => (right, top),
        Anchor::BottomLeft => (left, bottom),
        Anchor::BottomCenter => (center, bottom),
        Anchor::BottomRight => (right, bottom),
    };
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Places a panel of `size` anywhere inside `target`: `spot` is how far along
/// the free space it sits, in thousandths.
pub fn place_free(target: Rect, size: (i32, i32), spot: (u16, u16)) -> Rect {
    let (width, height) = size;
    let along = |room: i32, part: u16| room.max(0) * i32::from(part.min(1000)) / 1000;
    Rect {
        x: target.x + along(target.width - width, spot.0),
        y: target.y + along(target.height - height, spot.1),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_freely_without_leaving_the_screen() {
        let target = Rect {
            x: 100,
            y: 0,
            width: 1000,
            height: 500,
        };
        let at = |spot| {
            let r = place_free(target, (200, 100), spot);
            (r.x, r.y)
        };
        assert_eq!(at((0, 0)), (100, 0));
        assert_eq!(at((500, 500)), (500, 200));
        assert_eq!(at((1000, 5000)), (900, 400));
    }

    #[test]
    fn places_at_each_anchor_of_a_secondary_monitor() {
        let target = Rect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let at = |anchor| {
            let r = place(target, (200, 100), anchor, (10, 20));
            (r.x, r.y)
        };
        assert_eq!(at(Anchor::TopLeft), (-1910, 20));
        assert_eq!(at(Anchor::TopCenter), (-1060, 20));
        assert_eq!(at(Anchor::TopRight), (-210, 20));
        assert_eq!(at(Anchor::BottomLeft), (-1910, 960));
        assert_eq!(at(Anchor::BottomCenter), (-1060, 960));
        assert_eq!(at(Anchor::BottomRight), (-210, 960));
    }
}
