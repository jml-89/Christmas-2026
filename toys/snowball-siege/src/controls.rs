use crate::sim::{AmmoKind, LaunchCommand};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimStage {
    Angle = 0,
    Power = 1,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AimTapResult {
    LockedAngle,
    Fire(LaunchCommand),
}

/// Crisp 2-tap arcade catapult controller:
/// 1) Tap to lock launch elevation angle (15° flat cannonball -> 64° high mortar lob)
/// 2) Tap to lock catapult tension power (25% -> 100%) and FIRE!
#[derive(Clone, Debug)]
pub struct TwoTapCatapult {
    stage: AimStage,
    phase: f32,
    locked_angle: f32,
    ammo: AmmoKind,
}

impl TwoTapCatapult {
    pub const MIN_ANGLE_DEG: f32 = 15.0;
    pub const MAX_ANGLE_DEG: f32 = 64.0;

    pub fn new() -> Self {
        Self {
            stage: AimStage::Angle,
            phase: 0.35, // Start sweeping near a natural ~38° arc
            locked_angle: 36.0_f32.to_radians(),
            ammo: AmmoKind::Snowball,
        }
    }

    pub fn reset(&mut self) {
        self.stage = AimStage::Angle;
        self.phase = 0.35;
    }

    pub fn stage(&self) -> AimStage {
        self.stage
    }

    pub fn ammo(&self) -> AmmoKind {
        self.ammo
    }

    pub fn set_ammo(&mut self, ammo: AmmoKind) {
        self.ammo = ammo;
    }

    pub fn toggle_ammo(&mut self) -> AmmoKind {
        self.ammo = match self.ammo {
            AmmoKind::Snowball => AmmoKind::OrnamentBomb,
            AmmoKind::OrnamentBomb => AmmoKind::Snowball,
        };
        self.ammo
    }

    pub fn advance(&mut self, dt: f32) {
        let speed = match self.stage {
            AimStage::Angle => 1.55,
            AimStage::Power => 2.15,
        };
        self.phase += dt * speed;
    }

    /// Smooth triangle-like oscillation in `[0.0, 1.0]`.
    pub fn normalized_needle(&self) -> f32 {
        let s = (self.phase * std::f32::consts::FRAC_PI_2).sin();
        (s * 0.5 + 0.5).clamp(0.0, 1.0)
    }

    pub fn current_angle_rad(&self) -> f32 {
        match self.stage {
            AimStage::Angle => {
                let deg = Self::MIN_ANGLE_DEG
                    + self.normalized_needle() * (Self::MAX_ANGLE_DEG - Self::MIN_ANGLE_DEG);
                deg.to_radians()
            }
            AimStage::Power => self.locked_angle,
        }
    }

    pub fn current_power(&self) -> f32 {
        match self.stage {
            AimStage::Angle => 0.62,
            AimStage::Power => (0.20 + self.normalized_needle() * 0.80).clamp(0.20, 1.0),
        }
    }

    pub fn preview_command(&self) -> LaunchCommand {
        LaunchCommand {
            angle_rad: self.current_angle_rad(),
            power: self.current_power(),
            ammo: self.ammo,
        }
    }

    pub fn tap(&mut self) -> AimTapResult {
        match self.stage {
            AimStage::Angle => {
                self.locked_angle = self.current_angle_rad();
                self.stage = AimStage::Power;
                self.phase = 0.0;
                AimTapResult::LockedAngle
            }
            AimStage::Power => {
                let cmd = LaunchCommand {
                    angle_rad: self.locked_angle,
                    power: self.current_power(),
                    ammo: self.ammo,
                };
                self.reset();
                AimTapResult::Fire(cmd)
            }
        }
    }

    pub fn step_back(&mut self) {
        if self.stage == AimStage::Power {
            self.stage = AimStage::Angle;
        }
    }
}

impl Default for TwoTapCatapult {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_taps_lock_angle_then_fire_bounded_command() {
        let mut c = TwoTapCatapult::new();
        c.advance(0.4);
        assert_eq!(c.tap(), AimTapResult::LockedAngle);
        assert_eq!(c.stage(), AimStage::Power);
        c.advance(0.35);
        match c.tap() {
            AimTapResult::Fire(cmd) => {
                let deg = cmd.angle_rad.to_degrees();
                assert!((TwoTapCatapult::MIN_ANGLE_DEG..=TwoTapCatapult::MAX_ANGLE_DEG).contains(&deg));
                assert!((0.20..=1.0).contains(&cmd.power));
            }
            other => panic!("expected Fire, got {other:?}"),
        }
        assert_eq!(c.stage(), AimStage::Angle);
    }
}
