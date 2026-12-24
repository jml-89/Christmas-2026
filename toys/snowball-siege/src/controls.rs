//! Pure input model for the catapult: deliberate direct aim, no timing needles.
//!
//! [`DirectAim`] holds the current angle, power and selected ammo. It is driven either by a
//! pointer drag-back "slingshot" gesture ([`DirectAim::begin_drag`] / [`DirectAim::drag_to`] /
//! [`DirectAim::end_drag`]) or by keyboard fine adjustment ([`DirectAim::nudge_angle`] /
//! [`DirectAim::nudge_power`] then [`DirectAim::command`] to fire). The aim persists between shots.
//!
//! Screen coordinates are in CSS pixels with y pointing down, as delivered by pointer events.

use glam::Vec2;

use crate::ammo::{AmmoKind, Loadout};
use crate::sim::LaunchCommand;

/// What releasing a drag did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AimRelease {
    /// Released past the dead-zone: fire this.
    Fire(LaunchCommand),
    /// Released inside the dead-zone (a tap or a change of mind): nothing fires, aim is unchanged.
    Cancelled,
    /// There was no drag in progress.
    NotDragging,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DragState {
    start: Vec2,
    current: Vec2,
    full_pull_px: f32,
    /// Aim before the drag started, restored if the drag is cancelled.
    prev_angle_deg: f32,
    prev_power: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DirectAim {
    angle_deg: f32,
    power: f32,
    ammo: AmmoKind,
    drag: Option<DragState>,
}

impl DirectAim {
    pub const MIN_ANGLE_DEG: f32 = 5.0;
    pub const MAX_ANGLE_DEG: f32 = 80.0;
    /// Fine / coarse keyboard steps.
    pub const ANGLE_STEP_DEG: f32 = 0.5;
    pub const ANGLE_STEP_COARSE_DEG: f32 = 2.5;
    pub const POWER_STEP: f32 = 0.01;
    pub const POWER_STEP_COARSE: f32 = 0.05;
    /// A drag shorter than this fraction of the full pull is a cancel, not a shot.
    pub const DEAD_ZONE_FRACTION: f32 = 0.12;
    /// The dead-zone is never smaller than this many pixels (fat-finger taps).
    pub const DEAD_ZONE_MIN_PX: f32 = 14.0;

    pub fn new() -> Self {
        Self {
            // A deliberately short lob: it must not happen to solve a fort untouched.
            angle_deg: 40.0,
            power: 0.38,
            ammo: AmmoKind::Snowball,
            drag: None,
        }
    }

    pub fn angle_deg(&self) -> f32 {
        self.angle_deg
    }

    pub fn angle_rad(&self) -> f32 {
        self.angle_deg.to_radians()
    }

    /// Normalised catapult tension in `[0, 1]`.
    pub fn power(&self) -> f32 {
        self.power
    }

    pub fn ammo(&self) -> AmmoKind {
        self.ammo
    }

    pub fn set_ammo(&mut self, ammo: AmmoKind) {
        self.ammo = ammo;
    }

    /// Set the aim directly (clamped to the legal ranges).
    pub fn set_aim(&mut self, angle_deg: f32, power: f32) {
        self.angle_deg = angle_deg.clamp(Self::MIN_ANGLE_DEG, Self::MAX_ANGLE_DEG);
        self.power = power.clamp(0.0, 1.0);
    }

    /// The shot the current aim would fire (also what the preview should show).
    pub fn command(&self) -> LaunchCommand {
        LaunchCommand {
            angle_rad: self.angle_rad(),
            power: self.power,
            ammo: self.ammo,
        }
    }

    /// Select `kind` if the loadout has any left. Returns whether the selection changed to it.
    pub fn select_ammo(&mut self, kind: AmmoKind, loadout: &Loadout) -> bool {
        if loadout.count(kind) == 0 {
            return false;
        }
        self.ammo = kind;
        true
    }

    /// Cycle to the next ammo kind that still has shots. Returns the (possibly unchanged) selection.
    pub fn cycle_ammo(&mut self, loadout: &Loadout) -> AmmoKind {
        if let Some(next) = loadout.next_available(self.ammo) {
            self.ammo = next;
        }
        self.ammo
    }

    /// If the selected kind has run out, fall back to the first kind with shots left.
    /// Returns true if the selection changed.
    pub fn sync_ammo(&mut self, loadout: &Loadout) -> bool {
        if loadout.count(self.ammo) > 0 {
            return false;
        }
        match loadout.first_available() {
            Some(k) => {
                self.ammo = k;
                true
            }
            None => false,
        }
    }

    // ---- Keyboard fine adjust -------------------------------------------------------------

    /// Raise (positive `steps`) or lower the launch angle; `coarse` (Shift) uses the big step.
    pub fn nudge_angle(&mut self, steps: i32, coarse: bool) {
        let step = if coarse {
            Self::ANGLE_STEP_COARSE_DEG
        } else {
            Self::ANGLE_STEP_DEG
        };
        self.set_aim(self.angle_deg + step * steps as f32, self.power);
    }

    /// Increase (positive `steps`) or decrease the power; `coarse` (Shift) uses the big step.
    pub fn nudge_power(&mut self, steps: i32, coarse: bool) {
        let step = if coarse {
            Self::POWER_STEP_COARSE
        } else {
            Self::POWER_STEP
        };
        self.set_aim(self.angle_deg, self.power + step * steps as f32);
    }

    // ---- Pointer drag-back slingshot -------------------------------------------------------

    /// Begin a drag at `pos` (px). `full_pull_px` is the drag length that means full power
    /// (e.g. 30% of the smaller viewport side); the dead-zone scales with it.
    pub fn begin_drag(&mut self, pos: Vec2, full_pull_px: f32) {
        self.drag = Some(DragState {
            start: pos,
            current: pos,
            full_pull_px: full_pull_px.max(40.0),
            prev_angle_deg: self.angle_deg,
            prev_power: self.power,
        });
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    fn dead_zone_px(full_pull_px: f32) -> f32 {
        (full_pull_px * Self::DEAD_ZONE_FRACTION).max(Self::DEAD_ZONE_MIN_PX)
    }

    /// Pure slingshot maths: a drag vector (px, y down) maps to `(angle_deg, power)`, or `None`
    /// inside the dead-zone. The shot flies opposite to the pull: drag down-left to launch up-right.
    /// Power grows linearly from 0 at the dead-zone edge to 1 at `full_pull_px`.
    pub fn aim_from_drag(drag: Vec2, full_pull_px: f32) -> Option<(f32, f32)> {
        let full = full_pull_px.max(40.0);
        let dead = Self::dead_zone_px(full);
        let len = drag.length();
        if len < dead {
            return None;
        }
        // Launch direction in world axes (x right, y up) is the negated pull with screen-y flipped.
        let dir = Vec2::new(-drag.x, drag.y);
        let angle = dir.y.atan2(dir.x).to_degrees();
        // Pulls that would launch backwards/downwards clamp to the nearest legal elevation.
        let angle = if dir.x <= 0.0 && dir.y > 0.0 {
            Self::MAX_ANGLE_DEG
        } else {
            angle.clamp(Self::MIN_ANGLE_DEG, Self::MAX_ANGLE_DEG)
        };
        let power = ((len - dead) / (full - dead).max(1.0)).clamp(0.0, 1.0);
        Some((angle, power))
    }

    /// Update the drag; while outside the dead-zone the aim follows the pull live.
    pub fn drag_to(&mut self, pos: Vec2) {
        let Some(d) = &mut self.drag else {
            return;
        };
        d.current = pos;
        let d = *d;
        match Self::aim_from_drag(d.current - d.start, d.full_pull_px) {
            Some((angle, power)) => self.set_aim(angle, power),
            None => {
                // Back inside the dead-zone: show the aim the player had before.
                self.angle_deg = d.prev_angle_deg;
                self.power = d.prev_power;
            }
        }
    }

    /// Whether releasing right now would fire (false inside the dead-zone or when not dragging).
    pub fn drag_armed(&self) -> bool {
        self.drag
            .is_some_and(|d| Self::aim_from_drag(d.current - d.start, d.full_pull_px).is_some())
    }

    /// Current pull as a fraction of the full pull (0 when not dragging), for drawing the band.
    pub fn drag_pull(&self) -> f32 {
        self.drag
            .map(|d| ((d.current - d.start).length() / d.full_pull_px).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }

    /// Drag start and current positions in px (for drawing a rubber band), if dragging.
    pub fn drag_points(&self) -> Option<(Vec2, Vec2)> {
        self.drag.map(|d| (d.start, d.current))
    }

    /// Release the drag: fires if armed, otherwise cancels and restores the previous aim.
    pub fn end_drag(&mut self) -> AimRelease {
        let Some(d) = self.drag.take() else {
            return AimRelease::NotDragging;
        };
        match Self::aim_from_drag(d.current - d.start, d.full_pull_px) {
            Some((angle, power)) => {
                self.set_aim(angle, power);
                AimRelease::Fire(self.command())
            }
            None => {
                self.angle_deg = d.prev_angle_deg;
                self.power = d.prev_power;
                AimRelease::Cancelled
            }
        }
    }

    /// Abort the drag (pointer cancelled, right click, Escape): nothing fires, aim is restored.
    pub fn cancel_drag(&mut self) {
        if let Some(d) = self.drag.take() {
            self.angle_deg = d.prev_angle_deg;
            self.power = d.prev_power;
        }
    }
}

impl Default for DirectAim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: f32 = 200.0;

    #[test]
    fn drag_back_maps_direction_to_angle_and_length_to_power() {
        // Pull straight down-left at 45°: launch up-right at 45°.
        let (angle, power) = DirectAim::aim_from_drag(Vec2::new(-100.0, 100.0), FULL).unwrap();
        assert!((angle - 45.0).abs() < 0.01, "angle {angle}");
        let dead = FULL * DirectAim::DEAD_ZONE_FRACTION;
        let expect = (100.0 * 2.0_f32.sqrt() - dead) / (FULL - dead);
        assert!((power - expect).abs() < 1e-4, "power {power} vs {expect}");

        // Longer pull = more power, same angle; a full-length pull is full power.
        let (a2, p2) = DirectAim::aim_from_drag(Vec2::new(-120.0, 120.0), FULL).unwrap();
        assert!((a2 - 45.0).abs() < 0.01 && p2 > power);
        let (_, p_full) = DirectAim::aim_from_drag(Vec2::new(-FULL, 0.0), FULL).unwrap();
        assert_eq!(p_full, 1.0);
        let (_, p_over) = DirectAim::aim_from_drag(Vec2::new(-3.0 * FULL, 0.0), FULL).unwrap();
        assert_eq!(p_over, 1.0);

        // Shallow pull (mostly left) = flat shot, steep pull (mostly down) = lob.
        let (flat, _) = DirectAim::aim_from_drag(Vec2::new(-150.0, 30.0), FULL).unwrap();
        let (lob, _) = DirectAim::aim_from_drag(Vec2::new(-30.0, 150.0), FULL).unwrap();
        assert!(flat < 20.0 && lob > 70.0, "flat {flat} lob {lob}");

        // Illegal directions clamp to the legal elevation range.
        let (up, _) = DirectAim::aim_from_drag(Vec2::new(-100.0, -100.0), FULL).unwrap();
        assert_eq!(up, DirectAim::MIN_ANGLE_DEG);
        let (back, _) = DirectAim::aim_from_drag(Vec2::new(100.0, 100.0), FULL).unwrap();
        assert_eq!(back, DirectAim::MAX_ANGLE_DEG);
    }

    #[test]
    fn dead_zone_cancels_and_restores_previous_aim() {
        let mut aim = DirectAim::new();
        aim.set_aim(33.0, 0.7);
        assert!(DirectAim::aim_from_drag(Vec2::new(-5.0, 5.0), FULL).is_none());

        // A plain tap: no fire.
        aim.begin_drag(Vec2::new(400.0, 300.0), FULL);
        assert!(aim.is_dragging() && !aim.drag_armed());
        assert_eq!(aim.end_drag(), AimRelease::Cancelled);
        assert!(!aim.is_dragging());
        assert_eq!((aim.angle_deg(), aim.power()), (33.0, 0.7));

        // Drag out (aim follows), then back into the dead-zone and release: cancelled, restored.
        aim.begin_drag(Vec2::new(400.0, 300.0), FULL);
        aim.drag_to(Vec2::new(300.0, 400.0));
        assert!(aim.drag_armed());
        assert!((aim.angle_deg() - 45.0).abs() < 0.01);
        assert!(aim.drag_pull() > 0.5);
        aim.drag_to(Vec2::new(398.0, 303.0));
        assert!(!aim.drag_armed());
        assert_eq!((aim.angle_deg(), aim.power()), (33.0, 0.7));
        assert_eq!(aim.end_drag(), AimRelease::Cancelled);
        assert_eq!(aim.end_drag(), AimRelease::NotDragging);

        // Explicit cancel mid-drag also restores.
        aim.begin_drag(Vec2::new(400.0, 300.0), FULL);
        aim.drag_to(Vec2::new(250.0, 350.0));
        aim.cancel_drag();
        assert_eq!((aim.angle_deg(), aim.power()), (33.0, 0.7));
        assert_eq!(aim.drag_pull(), 0.0);
    }

    #[test]
    fn release_fires_the_dragged_aim_and_the_aim_persists() {
        let mut aim = DirectAim::new();
        aim.set_ammo(AmmoKind::Icicle);
        aim.begin_drag(Vec2::new(500.0, 200.0), FULL);
        aim.drag_to(Vec2::new(500.0 - 86.6, 250.0)); // 30° elevation, 100 px pull
        let AimRelease::Fire(cmd) = aim.end_drag() else {
            panic!("expected a shot");
        };
        assert!((cmd.angle_rad.to_degrees() - 30.0).abs() < 0.05);
        assert_eq!(cmd.ammo, AmmoKind::Icicle);
        assert!(cmd.power > 0.3 && cmd.power < 0.6);
        // Aim persists for the next shot.
        assert_eq!(aim.command(), cmd);
    }

    #[test]
    fn keyboard_nudges_are_fine_or_coarse_and_clamped() {
        let mut aim = DirectAim::new();
        aim.set_aim(40.0, 0.5);
        aim.nudge_angle(1, false);
        assert!((aim.angle_deg() - 40.5).abs() < 1e-4);
        aim.nudge_angle(-2, true);
        assert!((aim.angle_deg() - 35.5).abs() < 1e-4);
        aim.nudge_power(3, false);
        assert!((aim.power() - 0.53).abs() < 1e-4);
        aim.nudge_power(-1, true);
        assert!((aim.power() - 0.48).abs() < 1e-4);
        aim.nudge_angle(1000, true);
        assert_eq!(aim.angle_deg(), DirectAim::MAX_ANGLE_DEG);
        aim.nudge_angle(-1000, true);
        assert_eq!(aim.angle_deg(), DirectAim::MIN_ANGLE_DEG);
        aim.nudge_power(1000, true);
        assert_eq!(aim.power(), 1.0);
        aim.nudge_power(-1000, true);
        assert_eq!(aim.power(), 0.0);
    }

    #[test]
    fn ammo_selection_respects_the_loadout() {
        let mut aim = DirectAim::new();
        let mut loadout = Loadout::new(1, 0, 2, 0);
        assert!(!aim.select_ammo(AmmoKind::Splitter, &loadout));
        assert_eq!(aim.ammo(), AmmoKind::Snowball);
        assert_eq!(aim.cycle_ammo(&loadout), AmmoKind::OrnamentBomb);
        assert_eq!(aim.cycle_ammo(&loadout), AmmoKind::Snowball);
        assert!(loadout.take(AmmoKind::Snowball));
        assert!(aim.sync_ammo(&loadout));
        assert_eq!(aim.ammo(), AmmoKind::OrnamentBomb);
        assert!(!aim.sync_ammo(&loadout));
        assert!(aim.select_ammo(AmmoKind::OrnamentBomb, &loadout));
    }
}
