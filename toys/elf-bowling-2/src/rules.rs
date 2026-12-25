use engine::sim::Rng;

use crate::perks::{PerkId, PerkLoadout};
use crate::stages::StageId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMode {
    /// 6-round North Pole Championship with Pro Shop drafts between rounds and the Giant Kingpin finale!
    Championship,
    /// Infinite escalating chaos with 3 hearts and unlimited Pro Shop stacking!
    Endless,
    /// Practice any specific stage directly with 2 rolls per rack.
    Practice(StageId),
}

impl GameMode {
    pub fn label(self) -> &'static str {
        match self {
            GameMode::Championship => "Championship",
            GameMode::Endless => "Endless Chaos",
            GameMode::Practice(s) => s.name(),
        }
    }

    pub fn cycle_next(self) -> Self {
        match self {
            GameMode::Championship => GameMode::Endless,
            GameMode::Endless => GameMode::Practice(StageId::WorkshopKickoff),
            GameMode::Practice(s) => {
                let idx = s as usize;
                if idx + 1 < StageId::ALL.len() {
                    GameMode::Practice(StageId::ALL[idx + 1])
                } else {
                    GameMode::Championship
                }
            }
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            GameMode::Championship => "elf_bowling_2_best_championship",
            GameMode::Endless => "elf_bowling_2_best_endless",
            GameMode::Practice(StageId::WorkshopKickoff) => "elf_bowling_2_best_p1",
            GameMode::Practice(StageId::GingerbreadPinball) => "elf_bowling_2_best_p2",
            GameMode::Practice(StageId::FrostyTwinSplit) => "elf_bowling_2_best_p3",
            GameMode::Practice(StageId::CandyLaunchCarnival) => "elf_bowling_2_best_p4",
            GameMode::Practice(StageId::AvalancheAlpine) => "elf_bowling_2_best_p5",
            GameMode::Practice(StageId::KingpinCitadel) => "elf_bowling_2_best_p6",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunPhase {
    Playing,
    ProShop,
    Victory,
    GameOver,
}

#[derive(Clone, Debug, Default)]
pub struct RollStyleStats {
    pub elf_points: u32,
    pub knocked: usize,
    pub remaining: usize,
    pub cracker_chains: u32,
    pub bank_shots: u32,
    pub multi_ball_hits: u32,
    pub avalanche_crushes: u32,
    pub mid_air_power: bool,
    pub kingpin_down: bool,
    pub golden_down: u32,
}

#[derive(Clone, Debug)]
pub struct RollReport {
    pub knocked: usize,
    pub remaining: usize,
    pub is_strike: bool,
    pub is_spare: bool,
    pub is_gutter: bool,
    pub round_finished: bool,
    pub points_earned: u32,
    pub callouts: Vec<&'static str>,
    pub lost_heart: bool,
    pub next_phase: RunPhase,
}

#[derive(Clone, Debug)]
pub struct RoundHistory {
    pub round: usize,
    pub stage: StageId,
    pub cleared: bool,
    pub is_strike: bool,
    pub is_spare: bool,
    pub knocked: usize,
    pub total_elves: usize,
    pub score_earned: u32,
}

#[derive(Clone, Debug)]
pub struct RunState {
    pub mode: GameMode,
    pub phase: RunPhase,
    pub round: usize, // 1-based
    pub roll_in_round: u8, // 1-based
    pub score: u32,
    pub strike_streak: u32,
    pub hearts: u8,
    pub perks: PerkLoadout,
    pub shop_choices: Vec<PerkId>,
    pub history: Vec<RoundHistory>,
    round_score_accum: u32,
    round_knocked_accum: usize,
    round_total_elves: usize,
    rng: Rng,
}

impl RunState {
    pub fn new(mode: GameMode, seed: u64) -> Self {
        Self {
            mode,
            phase: RunPhase::Playing,
            round: 1,
            roll_in_round: 1,
            score: 0,
            strike_streak: 0,
            hearts: 3,
            perks: PerkLoadout::new(),
            shop_choices: Vec::new(),
            history: Vec::new(),
            round_score_accum: 0,
            round_knocked_accum: 0,
            round_total_elves: 10,
            rng: Rng::new(seed ^ 0x51F0_9E37_79B9_7F4A),
        }
    }

    pub fn current_stage(&self) -> StageId {
        match self.mode {
            GameMode::Championship => StageId::from_index((self.round - 1).min(5)),
            GameMode::Endless => StageId::from_index(self.round - 1),
            GameMode::Practice(s) => s,
        }
    }

    pub fn total_rounds(&self) -> Option<usize> {
        match self.mode {
            GameMode::Championship => Some(6),
            GameMode::Endless | GameMode::Practice(_) => None,
        }
    }

    pub fn max_rolls(&self) -> u8 {
        match self.mode {
            GameMode::Practice(_) => 2,
            _ => self.perks.max_rolls_per_round(),
        }
    }

    pub fn begin_round_with_elf_count(&mut self, total_elves: usize) {
        self.roll_in_round = 1;
        self.round_score_accum = 0;
        self.round_knocked_accum = 0;
        self.round_total_elves = total_elves.max(1);
    }

    pub fn record_roll(&mut self, stats: &RollStyleStats) -> RollReport {
        let is_strike = self.roll_in_round == 1 && stats.remaining == 0;
        let is_spare = self.roll_in_round > 1 && stats.remaining == 0;
        let is_gutter = stats.knocked == 0;

        let mut callouts: Vec<&'static str> = Vec::new();
        let mut bonus_pts: f32 = 0.0;

        if stats.kingpin_down {
            callouts.push("👑 KINGPIN DOWN! +100");
            bonus_pts += 100.0;
        }
        if stats.golden_down > 0 {
            callouts.push("⭐ GOLDEN ELF! +50");
            bonus_pts += 50.0 * (stats.golden_down as f32);
        }
        if stats.cracker_chains > 0 {
            callouts.push("💥 CRACKER CHAIN!");
            bonus_pts += 25.0 * (stats.cracker_chains as f32);
        }
        if stats.bank_shots > 0 {
            callouts.push("🎯 BANK SHOT!");
            bonus_pts += 20.0 * (stats.bank_shots.min(3) as f32);
        }
        if stats.multi_ball_hits >= 2 {
            callouts.push("✨ MULTI-BALL SMASH!");
            bonus_pts += 25.0;
        }
        if stats.avalanche_crushes > 0 {
            callouts.push("🏔️ AVALANCHE CRUSH!");
            bonus_pts += 25.0;
        }
        if stats.mid_air_power {
            callouts.push("⚡ MID-AIR POWER!");
            bonus_pts += 25.0;
        }

        let round_factor = self.round as u32;
        if is_strike {
            self.strike_streak += 1;
            let streak_bonus = (self.strike_streak.saturating_sub(1)) * 25;
            bonus_pts += (60 * round_factor + streak_bonus) as f32;
        } else if is_spare {
            self.strike_streak = 0;
            bonus_pts += (30 * round_factor) as f32;
        } else if self.roll_in_round >= self.max_rolls() {
            self.strike_streak = 0;
        }

        let mult = self.perks.bonus_score_mult();
        let points_earned = stats.elf_points + (bonus_pts * mult).round() as u32;
        self.score += points_earned;
        self.round_score_accum += points_earned;
        self.round_knocked_accum += stats.knocked;

        let round_finished = is_strike || is_spare || self.roll_in_round >= self.max_rolls();
        let mut lost_heart = false;

        if round_finished {
            let cleared = stats.remaining == 0;
            let stage = self.current_stage();
            self.history.push(RoundHistory {
                round: self.round,
                stage,
                cleared,
                is_strike,
                is_spare,
                knocked: self.round_knocked_accum,
                total_elves: self.round_total_elves,
                score_earned: self.round_score_accum,
            });

            match self.mode {
                GameMode::Championship => {
                    if self.round >= 6 {
                        self.phase = RunPhase::Victory;
                    } else {
                        self.shop_choices = self.perks.roll_shop_choices(&mut self.rng);
                        self.phase = RunPhase::ProShop;
                    }
                }
                GameMode::Endless => {
                    // Require at least 60% of the rack knocked down to keep all hearts!
                    let ratio = (self.round_knocked_accum as f32) / (self.round_total_elves as f32);
                    if ratio < 0.60 {
                        lost_heart = true;
                        self.hearts = self.hearts.saturating_sub(1);
                    }
                    if self.hearts == 0 {
                        self.phase = RunPhase::GameOver;
                    } else {
                        self.shop_choices = self.perks.roll_shop_choices(&mut self.rng);
                        self.phase = RunPhase::ProShop;
                    }
                }
                GameMode::Practice(_) => {
                    self.round += 1;
                    self.roll_in_round = 1;
                    self.phase = RunPhase::Playing;
                }
            }
        } else {
            self.roll_in_round += 1;
            self.phase = RunPhase::Playing;
        }

        RollReport {
            knocked: stats.knocked,
            remaining: stats.remaining,
            is_strike,
            is_spare,
            is_gutter,
            round_finished,
            points_earned,
            callouts,
            lost_heart,
            next_phase: self.phase,
        }
    }

    /// Pick one of the 3 offered Pro Shop upgrades and advance to the next round.
    pub fn pick_shop_perk(&mut self, choice_idx: usize) -> Option<PerkId> {
        if self.phase != RunPhase::ProShop {
            return None;
        }
        let perk = *self.shop_choices.get(choice_idx)?;
        self.perks.add(perk);
        self.shop_choices.clear();
        self.round += 1;
        self.roll_in_round = 1;
        self.phase = RunPhase::Playing;
        Some(perk)
    }

    pub fn needs_full_rack(&self) -> bool {
        self.roll_in_round == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn championship_progresses_through_six_rounds_and_pro_shop_to_victory() {
        let mut run = RunState::new(GameMode::Championship, 99);
        for expected_round in 1..=6 {
            assert_eq!(run.round, expected_round);
            assert_eq!(run.phase, RunPhase::Playing);
            run.begin_round_with_elf_count(10);
            let rep = run.record_roll(&RollStyleStats {
                elf_points: 120,
                knocked: 10,
                remaining: 0,
                ..Default::default()
            });
            assert!(rep.is_strike);
            assert!(rep.round_finished);
            if expected_round < 6 {
                assert_eq!(run.phase, RunPhase::ProShop);
                assert_eq!(run.shop_choices.len(), 3);
                assert!(run.pick_shop_perk(0).is_some());
            } else {
                assert_eq!(run.phase, RunPhase::Victory);
            }
        }
        assert_eq!(run.perks.total_perks(), 5);
        assert!(run.score > 1000);
    }

    #[test]
    fn endless_loses_hearts_on_low_clears_and_ends() {
        let mut run = RunState::new(GameMode::Endless, 7);
        assert_eq!(run.hearts, 3);
        for i in 0..3 {
            run.begin_round_with_elf_count(10);
            let rolls = run.max_rolls();
            let mut last_rep = None;
            for r in 0..rolls {
                let rep = run.record_roll(&RollStyleStats {
                    elf_points: 10,
                    knocked: 1,
                    remaining: 10 - (r as usize + 1),
                    ..Default::default()
                });
                last_rep = Some(rep);
            }
            let final_rep = last_rep.unwrap();
            assert!(final_rep.round_finished);
            assert!(final_rep.lost_heart);
            if i < 2 {
                assert_eq!(run.phase, RunPhase::ProShop);
                run.pick_shop_perk(0);
            } else {
                assert_eq!(run.phase, RunPhase::GameOver);
            }
        }
        assert_eq!(run.hearts, 0);
    }
}
