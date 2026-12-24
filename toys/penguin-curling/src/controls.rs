//! Two-tap delivery meter: an aim needle that swings across the sheet, then a weight needle
//! that climbs and falls. The curl handle is picked with the on-screen curl pads (or arrow keys) at any point before the throw.

use glam::Vec2;

use crate::sim::{AIM_MAX, Shot, Team};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterStage {
    Aim,
    Weight,
}

const AIM_PERIOD: f32 = 2.6;
const WEIGHT_PERIOD: f32 = 2.6;

/// Duration (seconds) of the quick hack crouch/push-off beat before the curler lunges forward.
pub const DELIVERY_PUSH_END: f32 = 0.14;
/// Elapsed time (seconds) when the stone crosses `y = 0` and enters live physics.
pub const DELIVERY_RELEASE_T: f32 = 0.62;
/// Elapsed time (seconds) when the thrower finishes their follow-through glide and salute.
pub const DELIVERY_FOLLOW_END: f32 = 1.65;

/// Sheet-space distances behind `y = 0` when ready in the hack.
const READY_STONE_DIST: f32 = 0.42;
const READY_THROWER_GAP: f32 = 0.66;
const BACKSWING_MAX_PULL: f32 = 0.48;

fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ready-in-hack sheet positions `(thrower_pos, stone_pos, stone_angle)` while aiming or
/// drawing back for weight (`backswing` in `0..=1`).
pub fn hack_ready_pose(aim: f32, backswing: f32, handle: f32) -> (Vec2, Vec2, f32) {
    let dir = Vec2::new(aim.sin(), aim.cos());
    let pull = backswing.clamp(0.0, 1.0) * BACKSWING_MAX_PULL;
    let stone_d = READY_STONE_DIST + pull;
    let stone_pos = -dir * stone_d;
    let thrower_pos = -dir * (stone_d + READY_THROWER_GAP);
    // Slightly pre-cock the stone opposite the curl direction so the release twist reads crisply.
    let pre_cock = -handle.signum() * (0.16 + 0.26 * backswing.clamp(0.0, 1.0));
    (thrower_pos, stone_pos, pre_cock)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DeliveryStep {
    /// Fires once when the curler kicks off the hack blocks.
    pub push_off: bool,
    /// Fires once at `DELIVERY_RELEASE_T` when the stone leaves the curler's flipper at `y = 0`.
    pub release: Option<Shot>,
}

#[derive(Clone, Copy, Debug)]
pub struct DeliveryPose {
    pub team: Team,
    pub shot: Shot,
    pub thrower_pos: Vec2,
    pub thrower_yaw: f32,
    /// `0.0` upright, `1.0` full low one-leg curling lunge.
    pub lunge: f32,
    /// `0.0..=1.0` crouch dip during hack push-off.
    pub crouch: f32,
    /// `0.0..=1.0` post-release cheer/salute phase.
    pub salute: f32,
    /// Stone `(pos, angle)` while still held before release; `None` once released to `CurlingSim`.
    pub held_stone: Option<(Vec2, f32)>,
    /// Normalized `0.0..=1.0` progress from start of ceremony to release.
    pub release_progress: f32,
    /// True while the stone is still being delivered out of the hack.
    pub pre_release: bool,
}

#[derive(Clone, Copy, Debug)]
struct ActiveDelivery {
    team: Team,
    shot: Shot,
    t: f32,
    pushed: bool,
    released: bool,
}

/// Manages the brief curling delivery ceremony (hack push-off, one-leg lunge glide,
/// handle curl-twist release at `y = 0`, and follow-through salute).
#[derive(Clone, Debug, Default)]
pub struct DeliveryCeremony {
    active: Option<ActiveDelivery>,
}

impl DeliveryCeremony {
    pub fn new() -> Self {
        Self { active: None }
    }

    pub fn clear(&mut self) {
        self.active = None;
    }

    pub fn start(&mut self, team: Team, shot: Shot) {
        self.active = Some(ActiveDelivery {
            team,
            shot,
            t: 0.0,
            pushed: false,
            released: false,
        });
    }

    /// True while the curler is lunging out of the hack prior to releasing the stone.
    pub fn is_delivering(&self) -> bool {
        self.active.is_some_and(|a| !a.released)
    }

    /// True during either the delivery lunge or the post-release follow-through.
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn update(&mut self, dt: f32) -> DeliveryStep {
        let Some(a) = self.active.as_mut() else {
            return DeliveryStep::default();
        };
        a.t += dt.max(0.0);
        let mut step = DeliveryStep::default();

        if !a.pushed && a.t >= DELIVERY_PUSH_END * 0.55 {
            a.pushed = true;
            step.push_off = true;
        }
        if !a.released && a.t >= DELIVERY_RELEASE_T {
            a.released = true;
            step.release = Some(a.shot);
        }
        if a.t >= DELIVERY_FOLLOW_END {
            self.active = None;
        }
        step
    }

    pub fn pose(&self) -> Option<DeliveryPose> {
        let a = self.active?;
        let dir = Vec2::new(a.shot.aim.sin(), a.shot.aim.cos());
        let start_stone_d = READY_STONE_DIST + a.shot.power.clamp(0.0, 1.0) * BACKSWING_MAX_PULL;
        let pre_cock = -a.shot.handle.signum() * (0.16 + 0.26 * a.shot.power.clamp(0.0, 1.0));
        let release_progress = (a.t / DELIVERY_RELEASE_T).clamp(0.0, 1.0);

        if !a.released {
            if a.t < DELIVERY_PUSH_END {
                let u = (a.t / DELIVERY_PUSH_END).clamp(0.0, 1.0);
                let dip = (u * std::f32::consts::PI).sin();
                let stone_d = start_stone_d + 0.06 * dip;
                let stone_pos = -dir * stone_d;
                let thrower_pos = -dir * (stone_d + READY_THROWER_GAP);
                Some(DeliveryPose {
                    team: a.team,
                    shot: a.shot,
                    thrower_pos,
                    thrower_yaw: a.shot.aim,
                    lunge: 0.22 + 0.35 * smoothstep01(u),
                    crouch: dip,
                    salute: 0.0,
                    held_stone: Some((stone_pos, pre_cock)),
                    release_progress,
                    pre_release: true,
                })
            } else {
                let u = ((a.t - DELIVERY_PUSH_END) / (DELIVERY_RELEASE_T - DELIVERY_PUSH_END))
                    .clamp(0.0, 1.0);
                // Smooth acceleration from hack push-off to brisk release speed at y = 0.
                let glide = u * u * (1.6 - 0.6 * u);
                let stone_d = start_stone_d * (1.0 - glide);
                let stone_pos = -dir * stone_d;
                let thrower_gap = READY_THROWER_GAP - 0.06 * smoothstep01(u);
                let thrower_pos = -dir * (stone_d + thrower_gap);
                // Twist the stone smoothly to angle 0.0 at release so handoff to sim.throw has zero pop.
                let twist_u = smoothstep01((u - 0.30) / 0.70);
                let stone_angle = pre_cock * (1.0 - twist_u);
                Some(DeliveryPose {
                    team: a.team,
                    shot: a.shot,
                    thrower_pos,
                    thrower_yaw: a.shot.aim + a.shot.handle.signum() * 0.08 * twist_u,
                    lunge: 0.57 + 0.43 * smoothstep01(u * 1.4),
                    crouch: 0.0,
                    salute: 0.0,
                    held_stone: Some((stone_pos, stone_angle)),
                    release_progress,
                    pre_release: true,
                })
            }
        } else {
            let u = ((a.t - DELIVERY_RELEASE_T) / (DELIVERY_FOLLOW_END - DELIVERY_RELEASE_T))
                .clamp(0.0, 1.0);
            let coast = 1.0 - (1.0 - u) * (1.0 - u);
            let start_y = -(READY_THROWER_GAP - 0.06);
            let end_y = 0.45 + a.shot.power.clamp(0.0, 1.0) * 0.55;
            let along = start_y + (end_y - start_y) * coast;
            let thrower_pos = dir * along;
            let lunge = 1.0 - smoothstep01((u - 0.22) / 0.50);
            let salute = smoothstep01((u - 0.45) / 0.40);
            Some(DeliveryPose {
                team: a.team,
                shot: a.shot,
                thrower_pos,
                thrower_yaw: a.shot.aim,
                lunge,
                crouch: 0.0,
                salute,
                held_stone: None,
                release_progress: 1.0,
                pre_release: false,
            })
        }
    }
}

#[derive(Clone, Debug)]
pub struct ThrowMeter {
    stage: MeterStage,
    t: f32,
    locked_aim: f32,
    pub handle: f32,
}

impl Default for ThrowMeter {
    fn default() -> Self {
        Self::new()
    }
}

fn triangle(phase: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    if p < 0.5 { p * 2.0 } else { 2.0 - p * 2.0 }
}

impl ThrowMeter {
    pub fn new() -> Self {
        Self {
            stage: MeterStage::Aim,
            t: 0.0,
            locked_aim: 0.0,
            handle: 1.0,
        }
    }

    /// Start a fresh delivery, keeping the chosen curl handle.
    pub fn reset(&mut self) {
        self.stage = MeterStage::Aim;
        self.t = 0.0;
        self.locked_aim = 0.0;
    }

    pub fn stage(&self) -> MeterStage {
        self.stage
    }

    pub fn update(&mut self, dt: f32) {
        self.t += dt;
    }

    pub fn flip_handle(&mut self) {
        self.handle = -self.handle;
    }

    /// Needle position across the meter track in 0..=1.
    pub fn needle(&self) -> f32 {
        match self.stage {
            // Starts dead centre and swings right first.
            MeterStage::Aim => triangle(self.t / AIM_PERIOD + 0.25),
            MeterStage::Weight => triangle(self.t / WEIGHT_PERIOD),
        }
    }

    pub fn aim(&self) -> f32 {
        match self.stage {
            MeterStage::Aim => (self.needle() * 2.0 - 1.0) * AIM_MAX,
            MeterStage::Weight => self.locked_aim,
        }
    }

    pub fn power(&self) -> f32 {
        match self.stage {
            MeterStage::Aim => crate::sim::DRAW_POWER,
            MeterStage::Weight => self.needle(),
        }
    }

    /// The shot the needle currently describes (used for the live path preview).
    pub fn current_shot(&self) -> Shot {
        Shot {
            aim: self.aim(),
            power: self.power(),
            handle: self.handle,
            sweep_until: None,
        }
    }

    /// Lock the current stage. Returns the finished shot on the second tap.
    pub fn tap(&mut self) -> Option<Shot> {
        match self.stage {
            MeterStage::Aim => {
                self.locked_aim = self.aim();
                self.stage = MeterStage::Weight;
                self.t = 0.0;
                None
            }
            MeterStage::Weight => {
                let shot = self.current_shot();
                self.reset();
                Some(shot)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_starts_centred_then_two_taps_make_a_shot() {
        let mut m = ThrowMeter::new();
        assert!(m.aim().abs() < 1e-4);
        m.update(AIM_PERIOD * 0.25);
        assert!((m.aim() - AIM_MAX).abs() < 1e-3, "quarter period reaches full right");
        assert_eq!(m.tap(), None);
        assert_eq!(m.stage(), MeterStage::Weight);
        assert!(m.power() < 1e-4, "weight needle starts empty");
        m.update(WEIGHT_PERIOD * 0.25);
        let shot = m.tap().expect("second tap throws");
        assert!((shot.aim - AIM_MAX).abs() < 1e-3);
        assert!((shot.power - 0.5).abs() < 1e-3);
        assert_eq!(m.stage(), MeterStage::Aim);
    }

    #[test]
    fn handle_flip_persists_across_throws() {
        let mut m = ThrowMeter::new();
        m.flip_handle();
        m.tap();
        let shot = m.tap().unwrap();
        assert_eq!(shot.handle, -1.0);
        assert_eq!(m.current_shot().handle, -1.0);
    }

    #[test]
    fn delivery_ceremony_glides_to_zero_and_releases_once() {
        let shot = Shot {
            aim: 0.05,
            power: 0.65,
            handle: -1.0,
            sweep_until: None,
        };
        let (ready_thrower, ready_stone, ready_angle) =
            hack_ready_pose(shot.aim, shot.power, shot.handle);

        let mut ceremony = DeliveryCeremony::new();
        ceremony.start(Team::Red, shot);
        assert!(ceremony.is_delivering());

        // Initial pose matches hack_ready_pose seamlessly.
        let p0 = ceremony.pose().unwrap();
        assert!((p0.thrower_pos - ready_thrower).length() < 1e-4);
        let (s0, a0) = p0.held_stone.unwrap();
        assert!((s0 - ready_stone).length() < 1e-4);
        assert!((a0 - ready_angle).abs() < 1e-4);

        let mut pushes = 0;
        let mut releases = 0;
        let mut last_pre_stone = s0;
        let mut last_pre_angle = a0;
        for _ in 0..200 {
            let step = ceremony.update(0.01);
            if step.push_off {
                pushes += 1;
            }
            if let Some(rel) = step.release {
                releases += 1;
                assert_eq!(rel, shot);
            }
            if let Some(p) = ceremony.pose() {
                if let Some((sp, ang)) = p.held_stone {
                    last_pre_stone = sp;
                    last_pre_angle = ang;
                }
            }
        }
        assert_eq!(pushes, 1, "push-off fires exactly once");
        assert_eq!(releases, 1, "release fires exactly once");
        assert!(
            last_pre_stone.length() < 0.08,
            "stone reaches release line y=0 smoothly, got {last_pre_stone:?}"
        );
        assert!(
            last_pre_angle.abs() < 0.08,
            "curl twist finishes at 0 rad for clean handoff, got {last_pre_angle}"
        );
        assert!(!ceremony.is_active(), "ceremony finishes cleanly after follow-through");
    }
}
