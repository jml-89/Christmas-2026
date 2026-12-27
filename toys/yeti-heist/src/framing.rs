//! Camera framing for big air, kept apart from the renderer so it can be tested natively.
//!
//! The view is a rectangle in the plane of the slope. The yeti rides `frac` of the way across
//! it and `ahead` metres of slope show in front of the sled; the height follows from the
//! screen's shape. In the air the rectangle has to hold the whole flight still to come — the
//! sled, the top of its arc and the snow it is coming down on — or the player is dropping
//! onto a landing they cannot see.

use glam::Vec2;

/// Clear sky kept above the highest point of the flight.
const HEADROOM: f32 = 3.5;
/// Snow kept in view below the landing spot.
const FOOTROOM: f32 = 3.0;
/// The landing sits at most this far across the stretch ahead, never on the very edge.
const REACH: f32 = 0.86;
/// And 4 m of run-out always shows beyond it.
const RUN_OUT: f32 = 4.0;
/// The flight fills at most this much of the frame's height.
const FILL: f32 = 0.78;

/// The flight still to come, as the camera needs to know it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// The sled now.
    pub from: Vec2,
    /// Where it comes down.
    pub landing: Vec2,
    /// Height of the top of the arc between the two (the sled's own height if it is falling).
    pub apex: f32,
}

impl Flight {
    /// Size up a flight from the sled, its landing spot and the points along the way.
    pub fn new(from: Vec2, landing: Vec2, path: &[Vec2]) -> Self {
        let apex = path.iter().fold(from.y.max(landing.y), |top, p| top.max(p.y));
        Self { from, landing, apex }
    }

    fn top(&self) -> f32 {
        self.apex + HEADROOM
    }

    fn bottom(&self) -> f32 {
        self.landing.y.min(self.from.y) - FOOTROOM
    }

    /// Metres of slope that must show ahead of the sled for the whole flight to be in frame,
    /// on a screen `aspect` wide with the yeti `frac` of the way across.
    pub fn ahead_needed(&self, frac: f32, aspect: f32) -> f32 {
        let across = (self.landing.x - self.from.x).max(0.0) / REACH + RUN_OUT;
        let half_h = (self.top() - self.bottom()) / (2.0 * FILL);
        across.max(half_h * aspect * 2.0 * (1.0 - frac))
    }

    /// Where the camera should aim, as a height above the sled: midway between the top of
    /// the arc and the landing.
    pub fn aim(&self) -> f32 {
        (self.top() + self.bottom()) * 0.5 - self.from.y
    }
}

/// Half the width and height of the view that shows `ahead` metres in front of the yeti.
pub fn half_extent(ahead: f32, frac: f32, aspect: f32) -> Vec2 {
    let half_w = ahead / (1.0 - frac) * 0.5;
    Vec2::new(half_w, half_w / aspect)
}

/// How far ahead of the yeti the camera's aim point sits.
pub fn lead(half_w: f32, frac: f32) -> f32 {
    half_w * (1.0 - 2.0 * frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The view rectangle the renderer would use for this flight: (centre, half extent).
    fn view(f: &Flight, frac: f32, aspect: f32) -> (Vec2, Vec2) {
        let half = half_extent(f.ahead_needed(frac, aspect), frac, aspect);
        (f.from + Vec2::new(lead(half.x, frac), f.aim()), half)
    }

    fn inside(p: Vec2, (centre, half): (Vec2, Vec2), margin: f32) -> bool {
        (p.x - centre.x).abs() <= half.x * margin && (p.y - centre.y).abs() <= half.y * margin
    }

    #[test]
    fn the_whole_flight_is_in_frame_on_any_screen() {
        let from = Vec2::new(100.0, 50.0);
        let flights = [
            // A long flat floater, a plunge off a cliff, a lob up onto a higher hill, and a
            // hop that is nearly over.
            Flight::new(from, Vec2::new(190.0, 30.0), &[Vec2::new(130.0, 58.0)]),
            Flight::new(from, Vec2::new(125.0, 8.0), &[]),
            Flight::new(from, Vec2::new(140.0, 56.0), &[Vec2::new(120.0, 63.0)]),
            Flight::new(from, Vec2::new(103.0, 49.0), &[]),
        ];
        for (aspect, frac) in [(16.0 / 9.0, 0.3), (2.2, 0.25), (9.0 / 19.5, 0.16), (1.0, 0.3)] {
            for f in &flights {
                let v = view(f, frac, aspect);
                let apex = Vec2::new((f.from.x + f.landing.x) * 0.5, f.apex);
                for (what, p) in [("sled", f.from), ("landing", f.landing), ("apex", apex)] {
                    assert!(inside(p, v, 0.9), "{what} out of frame at {aspect}: {f:?} in {v:?}");
                }
                // The sled sits where the framing says it does.
                let left = v.0.x - v.1.x;
                assert!(((f.from.x - left) / (2.0 * v.1.x) - frac).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn a_longer_or_taller_flight_pulls_the_camera_further_back() {
        let from = Vec2::new(0.0, 40.0);
        let near = Flight::new(from, Vec2::new(30.0, 30.0), &[]);
        let far = Flight::new(from, Vec2::new(70.0, 30.0), &[]);
        let deep = Flight::new(from, Vec2::new(30.0, 0.0), &[]);
        let ahead = |f: &Flight| f.ahead_needed(0.3, 16.0 / 9.0);
        assert!(ahead(&far) > ahead(&near) + 30.0);
        assert!(ahead(&deep) > ahead(&near) + 10.0);
        // And it aims down at a drop, up at a lob.
        assert!(deep.aim() < near.aim());
        let lob = Flight::new(from, Vec2::new(30.0, 44.0), &[Vec2::new(15.0, 52.0)]);
        assert!(lob.aim() > near.aim());
    }
}
