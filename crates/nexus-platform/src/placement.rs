//! Coordinates in the native windowing system's units. The caller converts
//! logical sizes and offsets to the same units as the monitor work area.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl WorkArea {
    /// Center the capsule within the usable monitor width and attach its top to
    /// the work-area edge, not to the global desktop origin.
    pub fn top_center(self, window_width: i32, inset: i32) -> Option<(i32, i32)> {
        if self.width <= 0 || self.height <= 0 {
            return None;
        }
        let horizontal = (self.width - window_width.clamp(0, self.width)) / 2;
        Some((
            self.x.saturating_add(horizontal),
            self.y.saturating_add(inset.clamp(0, self.height - 1)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_on_the_usable_edge_of_a_monitor_left_of_primary() {
        let area = WorkArea {
            x: -1920,
            y: 32,
            width: 1920,
            height: 1048,
        };
        assert_eq!(area.top_center(180, 0), Some((-1050, 32)));
        assert_eq!(area.top_center(468, 0), Some((-1194, 32)));
        assert_eq!(area.top_center(420, 8), Some((-1170, 40)));
    }

    #[test]
    fn handles_rotated_and_disconnected_monitors() {
        let area = WorkArea {
            x: 40,
            y: -1200,
            width: 420,
            height: 1200,
        };
        assert_eq!(area.top_center(468, 0), Some((40, -1200)));
        assert_eq!(WorkArea::default().top_center(188, 0), None);
    }
}
