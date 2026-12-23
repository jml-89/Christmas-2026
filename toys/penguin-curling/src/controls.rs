//! Two-tap delivery meter: an aim needle that swings across the sheet, then a weight needle
//! that climbs and falls. The curl handle is picked with the on-screen curl pads (or arrow keys) at any point before the throw.

use crate::sim::{AIM_MAX, Shot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterStage {
    Aim,
    Weight,
}

const AIM_PERIOD: f32 = 2.6;
const WEIGHT_PERIOD: f32 = 2.6;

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
}
