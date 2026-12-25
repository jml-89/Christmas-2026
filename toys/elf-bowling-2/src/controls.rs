use crate::sim::ThrowCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapStage {
    Position = 0,
    Direction = 1,
    Spin = 2,
    Power = 3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TapResult {
    Locked { stage: TapStage },
    Launch(ThrowCommand),
}

/// 4-tap arcade timing controller inherited from Elf Bowling 1, now tightened with
/// stage-scaled meter speed and a wider power range so every tap matters on SMB sky-courses:
/// 1) Position (lane X) -> 2) Direction (aim angle) -> 3) Spin (hook) -> 4) Power (launch!).
/// Once launched, a 5th tap triggers the active ball's Mid-Roll Super Power in `Bowling2Sim`.
#[derive(Clone, Debug)]
pub struct FourTapMeter {
    stage: TapStage,
    phase: f32,
    locked_x: f32,
    locked_angle: f32,
    locked_spin: f32,
}

impl FourTapMeter {
    pub const MAX_X: f32 = 0.64;
    pub const MAX_ANGLE: f32 = 0.27; // ~15.5 degrees for bank shots, doglegs & S-curves
    pub const MAX_SPIN: f32 = 1.00;
    pub const MIN_POWER: f32 = 0.22;

    pub fn new() -> Self {
        Self {
            stage: TapStage::Position,
            phase: 0.0,
            locked_x: 0.0,
            locked_angle: 0.0,
            locked_spin: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.stage = TapStage::Position;
        self.phase = 0.0;
        self.locked_x = 0.0;
        self.locked_angle = 0.0;
        self.locked_spin = 0.0;
    }

    /// Step back one tap stage (Escape / right-click) if player wants to re-time.
    pub fn step_back(&mut self) -> bool {
        match self.stage {
            TapStage::Position => false,
            TapStage::Direction => {
                self.stage = TapStage::Position;
                self.phase = 0.0;
                true
            }
            TapStage::Spin => {
                self.stage = TapStage::Direction;
                self.phase = 0.0;
                true
            }
            TapStage::Power => {
                self.stage = TapStage::Spin;
                self.phase = 0.0;
                true
            }
        }
    }

    pub fn stage(&self) -> TapStage {
        self.stage
    }

    pub fn advance(&mut self, dt: f32) {
        self.advance_with_speed(dt, 1.0);
    }

    pub fn advance_with_speed(&mut self, dt: f32, speed_mult: f32) {
        let base_rate = match self.stage {
            TapStage::Position => 1.78,
            TapStage::Direction => 2.48,
            TapStage::Spin => 3.05,
            TapStage::Power => 3.85,
        };
        self.phase += dt * base_rate * speed_mult.clamp(0.75, 1.65);
    }

    fn osc_signed(&self) -> f32 {
        self.phase.sin()
    }

    fn osc_unit(&self) -> f32 {
        0.5 - 0.5 * self.phase.cos()
    }

    pub fn normalized_needle(&self) -> f32 {
        match self.stage {
            TapStage::Position | TapStage::Direction | TapStage::Spin => {
                self.osc_signed() * 0.5 + 0.5
            }
            TapStage::Power => self.osc_unit(),
        }
    }

    pub fn current_x(&self) -> f32 {
        match self.stage {
            TapStage::Position => self.osc_signed() * Self::MAX_X,
            _ => self.locked_x,
        }
    }

    pub fn current_angle(&self) -> f32 {
        match self.stage {
            TapStage::Position => 0.0,
            TapStage::Direction => self.osc_signed() * Self::MAX_ANGLE,
            _ => self.locked_angle,
        }
    }

    pub fn current_spin(&self) -> f32 {
        match self.stage {
            TapStage::Position | TapStage::Direction => 0.0,
            TapStage::Spin => self.osc_signed() * Self::MAX_SPIN,
            TapStage::Power => self.locked_spin,
        }
    }

    pub fn current_power(&self) -> f32 {
        match self.stage {
            TapStage::Power => Self::MIN_POWER + self.osc_unit() * (1.0 - Self::MIN_POWER),
            _ => 0.78,
        }
    }

    pub fn preview_command(&self) -> ThrowCommand {
        ThrowCommand {
            start_x: self.current_x(),
            aim_angle: self.current_angle(),
            spin: self.current_spin(),
            power: self.current_power(),
        }
    }

    pub fn tap(&mut self) -> TapResult {
        match self.stage {
            TapStage::Position => {
                self.locked_x = self.current_x();
                self.stage = TapStage::Direction;
                self.phase = 0.0;
                TapResult::Locked {
                    stage: TapStage::Position,
                }
            }
            TapStage::Direction => {
                self.locked_angle = self.current_angle();
                self.stage = TapStage::Spin;
                self.phase = 0.0;
                TapResult::Locked {
                    stage: TapStage::Direction,
                }
            }
            TapStage::Spin => {
                self.locked_spin = self.current_spin();
                self.stage = TapStage::Power;
                self.phase = 0.0;
                TapResult::Locked {
                    stage: TapStage::Spin,
                }
            }
            TapStage::Power => {
                let cmd = self.preview_command();
                self.reset();
                TapResult::Launch(cmd)
            }
        }
    }
}

impl Default for FourTapMeter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_taps_progress_and_launch() {
        let mut meter = FourTapMeter::new();
        assert_eq!(meter.stage(), TapStage::Position);
        meter.advance_with_speed(0.4, 1.2);
        assert_eq!(
            meter.tap(),
            TapResult::Locked {
                stage: TapStage::Position
            }
        );
        meter.advance(0.3);
        assert_eq!(
            meter.tap(),
            TapResult::Locked {
                stage: TapStage::Direction
            }
        );
        meter.advance(0.5);
        assert_eq!(
            meter.tap(),
            TapResult::Locked {
                stage: TapStage::Spin
            }
        );
        meter.advance(0.7);
        match meter.tap() {
            TapResult::Launch(cmd) => {
                assert!(cmd.start_x.abs() <= FourTapMeter::MAX_X + 1e-5);
                assert!(cmd.aim_angle.abs() <= FourTapMeter::MAX_ANGLE + 1e-5);
                assert!(cmd.spin.abs() <= FourTapMeter::MAX_SPIN + 1e-5);
                assert!(cmd.power >= FourTapMeter::MIN_POWER && cmd.power <= 1.0);
            }
            other => panic!("expected Launch, got {other:?}"),
        }
        assert_eq!(meter.stage(), TapStage::Position);
    }

    #[test]
    fn step_back_undoes_lock() {
        let mut meter = FourTapMeter::new();
        assert!(!meter.step_back());
        meter.tap();
        assert_eq!(meter.stage(), TapStage::Direction);
        assert!(meter.step_back());
        assert_eq!(meter.stage(), TapStage::Position);
    }
}
