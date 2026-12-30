use engine::sim::Rng;

use crate::perks::{PerkId, PerkLoadout};
use crate::stages::{OVERKILL_MAX_LEVEL, StageId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMode {
    /// 10-round North Pole Championship with 3 hearts, stage clear quotas, Pro Shop drafts, the Armored
    /// Kingpin at half-time and the Colossus at the end!
    Championship,
    /// Infinite escalating SMB chaos with 3 hearts, rising quotas, faster hazards, and Pro Shop stacking!
    Endless,
    /// The rack and the ball grow every round (10 elves to 210), perks stack without limit, and
    /// clearing the last rack breaks the lane.
    Overkill,
    /// Practice any specific stage directly with 2 rolls per rack.
    Practice(StageId),
}

impl GameMode {
    pub fn label(self) -> &'static str {
        match self {
            GameMode::Championship => "Championship",
            GameMode::Endless => "Endless Chaos",
            GameMode::Overkill => "OVERKILL",
            GameMode::Practice(s) => s.name(),
        }
    }

    pub fn cycle_next(self) -> Self {
        match self {
            GameMode::Championship => GameMode::Endless,
            GameMode::Endless => GameMode::Overkill,
            GameMode::Overkill => GameMode::Practice(StageId::WorkshopKickoff),
            GameMode::Practice(s) => {
                let idx = s.index();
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
            GameMode::Practice(StageId::JumboJamboree) => "elf_bowling_2_best_p7",
            GameMode::Practice(StageId::TinselTwister) => "elf_bowling_2_best_p8",
            GameMode::Practice(StageId::ElfpocalypseArena) => "elf_bowling_2_best_p9",
            GameMode::Practice(StageId::ColossusColiseum) => "elf_bowling_2_best_p10",
            GameMode::Overkill | GameMode::Practice(StageId::Overkill(_)) => "elf_bowling_2_best_overkill",
        }
    }
}

/// Rounds in a Championship: every hand-built stage once.
pub const CHAMPIONSHIP_ROUNDS: usize = StageId::ALL.len();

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
    pub kingpins_down: u32,
    pub colossus_down: bool,
    /// The boss this stage is named for is still up (always `false` on boss-less stages).
    pub boss_still_standing: bool,
    pub fell_out: bool,
    pub golden_down: u32,
}

#[derive(Clone, Debug)]
pub struct RollReport {
    pub knocked: usize,
    pub remaining: usize,
    pub is_strike: bool,
    pub is_spare: bool,
    pub is_gutter: bool,
    pub is_fall_out: bool,
    pub round_finished: bool,
    pub quota_met: bool,
    pub retrying_boss: bool,
    /// Points taken back because the round is being replayed (see `retrying_boss`).
    pub points_forfeited: u32,
    /// Overkill's last rack is cleared: the lane gives way.
    pub lane_broken: bool,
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
    pub quota_met: bool,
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
    pub round: usize,      // 1-based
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
            perks: if mode == GameMode::Overkill {
                PerkLoadout::uncapped()
            } else {
                PerkLoadout::new()
            },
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
            GameMode::Championship => StageId::from_index((self.round - 1).min(CHAMPIONSHIP_ROUNDS - 1)),
            GameMode::Endless => StageId::from_index(self.round - 1),
            GameMode::Overkill => StageId::Overkill(self.round.clamp(1, OVERKILL_MAX_LEVEL as usize) as u8),
            GameMode::Practice(s) => s,
        }
    }

    pub fn total_rounds(&self) -> Option<usize> {
        match self.mode {
            GameMode::Championship => Some(CHAMPIONSHIP_ROUNDS),
            GameMode::Overkill => Some(OVERKILL_MAX_LEVEL as usize),
            GameMode::Endless | GameMode::Practice(_) => None,
        }
    }

    /// The round that ends the run when it is cleared (and is replayed, a heart down, when it is not).
    pub fn is_final_round(&self) -> bool {
        self.total_rounds().is_some_and(|n| self.round >= n)
    }

    pub fn max_rolls(&self) -> u8 {
        match self.mode {
            GameMode::Practice(_) => 2,
            // Three rolls a rack: nobody clears 200 elves with two.
            GameMode::Overkill => self.perks.max_rolls_per_round() + 1,
            _ => self.perks.max_rolls_per_round(),
        }
    }

    pub fn endless_loop(&self) -> usize {
        if self.mode == GameMode::Endless {
            (self.round.saturating_sub(1)) / StageId::ALL.len()
        } else {
            0
        }
    }

    /// Hazard animation speed multiplier (scales upward on Endless Loop 2+).
    pub fn hazard_speed_mult(&self) -> f32 {
        (1.0 + 0.14 * (self.endless_loop() as f32)).min(1.55)
    }

    /// 4-tap timing meter speed multiplier (scales with stage difficulty and Endless loops).
    pub fn meter_speed_mult(&self) -> f32 {
        let base = self.current_stage().meter_speed_mult();
        let endless_bump = 0.08 * (self.endless_loop() as f32);
        (base + endless_bump).min(1.52)
    }

    /// Minimum elves that must be knocked in the current round to keep all hearts.
    pub fn required_clears(&self) -> usize {
        let ratio = match self.mode {
            GameMode::Championship | GameMode::Overkill => self.current_stage().clear_quota_ratio(),
            GameMode::Endless => {
                (self.current_stage().clear_quota_ratio() + 0.04 * (self.endless_loop() as f32)).min(0.86)
            }
            GameMode::Practice(_) => return 0,
        };
        ((self.round_total_elves as f32) * ratio).ceil() as usize
    }

    pub fn round_knocked_so_far(&self) -> usize {
        self.round_knocked_accum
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
        let is_fall_out = stats.fell_out;
        let is_gutter = stats.knocked == 0 && !is_fall_out;

        let mut callouts: Vec<&'static str> = Vec::new();
        let mut bonus_pts: f32 = 0.0;

        if stats.colossus_down {
            callouts.push("🗿 COLOSSUS DOWN! +500");
            bonus_pts += 500.0;
        }
        if stats.kingpins_down > 0 {
            callouts.push("👑 KINGPIN DOWN! +120");
            bonus_pts += 120.0 * (stats.kingpins_down as f32);
        }
        // The bigger the heap from one roll, the bigger the bonus per elf in it.
        let (heap_callout, per_elf) = match stats.knocked {
            100.. => (Some("☄️ EXTINCTION EVENT!"), 12.0),
            40..=99 => (Some("🌋 ELFPOCALYPSE!"), 8.0),
            15..=39 => (Some("🌊 ELF-VALANCHE!"), 5.0),
            _ => (None, 0.0),
        };
        if let Some(callout) = heap_callout {
            callouts.push(callout);
            bonus_pts += per_elf * (stats.knocked as f32);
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
            bonus_pts += 25.0 * (stats.bank_shots.min(3) as f32);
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
            bonus_pts += 35.0;
        }

        let round_factor = self.round as u32;
        if is_strike {
            self.strike_streak += 1;
            let streak_bonus = (self.strike_streak.saturating_sub(1)) * 30;
            bonus_pts += (65 * round_factor + streak_bonus) as f32;
        } else if is_spare {
            self.strike_streak = 0;
            bonus_pts += (35 * round_factor) as f32;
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
        let mut quota_met = true;
        let mut retrying_boss = false;
        let mut points_forfeited = 0;
        let mut lane_broken = false;

        if round_finished {
            let cleared = stats.remaining == 0;
            let stage = self.current_stage();
            let req = self.required_clears();
            let boss_requirement_missed = self.mode == GameMode::Championship && stats.boss_still_standing;
            quota_met = self.round_knocked_accum >= req && !boss_requirement_missed;

            self.history.push(RoundHistory {
                round: self.round,
                stage,
                cleared,
                quota_met,
                is_strike,
                is_spare,
                knocked: self.round_knocked_accum,
                total_elves: self.round_total_elves,
                score_earned: self.round_score_accum,
            });

            match self.mode {
                GameMode::Championship | GameMode::Overkill => {
                    if !quota_met {
                        lost_heart = true;
                        self.hearts = self.hearts.saturating_sub(1);
                        if boss_requirement_missed {
                            callouts.push("👑 THE BOSS STANDS! -1 ❤️");
                        } else {
                            callouts.push("💔 QUOTA MISSED! -1 ❤️");
                        }
                    }
                    if self.hearts == 0 {
                        self.phase = RunPhase::GameOver;
                    } else if boss_requirement_missed || (self.is_final_round() && !quota_met) {
                        // Still alive: a boss has to fall, and the last round has to be won, before moving on.
                        // The replay starts from the score the round started with: otherwise failing
                        // the richest rack in the game on purpose, twice, is the best-paying line.
                        retrying_boss = true;
                        points_forfeited = self.round_score_accum;
                        self.score -= points_forfeited;
                        callouts.push("↩️ ROUND REPLAYED: ITS POINTS ARE BACK ON THE TABLE");
                        self.roll_in_round = 1;
                        self.phase = RunPhase::Playing;
                    } else if self.is_final_round() {
                        lane_broken = self.mode == GameMode::Overkill;
                        if lane_broken {
                            callouts.push("💥 YOU BROKE THE LANE!");
                        }
                        self.phase = RunPhase::Victory;
                    } else {
                        self.shop_choices = self.perks.roll_shop_choices(&mut self.rng);
                        self.phase = RunPhase::ProShop;
                    }
                }
                GameMode::Endless => {
                    if !quota_met {
                        lost_heart = true;
                        self.hearts = self.hearts.saturating_sub(1);
                        callouts.push("💔 QUOTA MISSED! -1 ❤️");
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
            is_fall_out,
            round_finished,
            quota_met,
            retrying_boss,
            points_forfeited,
            lane_broken,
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

    /// The score to hold against the saved best: everything the run can no longer lose. A round
    /// that may yet be replayed (a boss round, or the last one) takes its points back if it is, so
    /// they only count once it is over.
    pub fn banked_score(&self) -> u32 {
        let replayable = match self.mode {
            GameMode::Championship => self.current_stage().boss_kind().is_some() || self.is_final_round(),
            GameMode::Overkill => self.is_final_round(),
            GameMode::Endless | GameMode::Practice(_) => false,
        };
        let mid_round = self.phase == RunPhase::Playing && self.roll_in_round > 1;
        if replayable && mid_round {
            self.score - self.round_score_accum
        } else {
            self.score
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn championship_progresses_through_ten_rounds_and_pro_shop_to_victory() {
        let mut run = RunState::new(GameMode::Championship, 99);
        for expected_round in 1..=CHAMPIONSHIP_ROUNDS {
            assert_eq!(run.round, expected_round);
            assert_eq!(run.phase, RunPhase::Playing);
            assert_eq!(run.current_stage(), StageId::ALL[expected_round - 1]);
            run.begin_round_with_elf_count(10);
            let rep = run.record_roll(&RollStyleStats {
                elf_points: 120,
                knocked: 10,
                remaining: 0,
                kingpins_down: u32::from(expected_round == 6),
                colossus_down: expected_round == 10,
                ..Default::default()
            });
            assert!(rep.is_strike);
            assert!(rep.round_finished);
            assert!(rep.quota_met);
            assert!(!rep.lane_broken);
            if expected_round < CHAMPIONSHIP_ROUNDS {
                assert_eq!(run.phase, RunPhase::ProShop);
                assert_eq!(run.shop_choices.len(), 3);
                assert!(run.pick_shop_perk(0).is_some());
            } else {
                assert_eq!(run.phase, RunPhase::Victory);
            }
        }
        assert_eq!(run.perks.total_perks(), 9);
        assert_eq!(run.hearts, 3);
        assert!(run.score > 3000);
    }

    #[test]
    fn championship_can_now_be_lost_when_missing_three_quotas() {
        let mut run = RunState::new(GameMode::Championship, 42);
        assert_eq!(run.hearts, 3);
        for i in 0..3 {
            run.begin_round_with_elf_count(10);
            for _ in 0..run.max_rolls() {
                let rep = run.record_roll(&RollStyleStats {
                    elf_points: 0,
                    knocked: 0,
                    remaining: 10,
                    fell_out: true,
                    ..Default::default()
                });
                if rep.round_finished {
                    assert!(rep.lost_heart);
                    assert!(!rep.quota_met);
                }
            }
            if i < 2 {
                assert_eq!(run.phase, RunPhase::ProShop);
                run.pick_shop_perk(0);
            } else {
                assert_eq!(run.phase, RunPhase::GameOver);
            }
        }
        assert_eq!(run.hearts, 0);
    }

    /// Both bosses block the way: the Kingpin at round 6 and the Colossus at round 10.
    #[test]
    fn championship_boss_rounds_are_replayed_until_the_boss_falls() {
        for boss_round in [6, 10] {
            let mut run = RunState::new(GameMode::Championship, 11);
            run.round = boss_round;
            assert!(run.current_stage().boss_kind().is_some());
            run.begin_round_with_elf_count(16);
            // Clear 15/16 elves, leaving ONLY the boss standing -> lose 1 heart and replay the round!
            let _ = run.record_roll(&RollStyleStats {
                elf_points: 100,
                knocked: 8,
                remaining: 8,
                boss_still_standing: true,
                ..Default::default()
            });
            let rep2 = run.record_roll(&RollStyleStats {
                elf_points: 100,
                knocked: 7,
                remaining: 1,
                boss_still_standing: true,
                ..Default::default()
            });
            assert!(rep2.lost_heart);
            assert!(rep2.retrying_boss);
            // The failed attempt pays nothing: there is no farming a boss rack with spare hearts.
            assert!(rep2.points_forfeited > 0);
            assert_eq!(run.score, 0);
            assert_eq!(run.hearts, 2);
            assert_eq!(run.round, boss_round);
            assert_eq!(run.phase, RunPhase::Playing);
        }
    }

    /// A best score is a score the run really had: points a replayed round takes back never count.
    #[test]
    fn points_a_replay_can_take_back_are_not_banked_as_a_best_score() {
        for (mode, round) in [
            (GameMode::Championship, 6),
            (GameMode::Championship, 10),
            (GameMode::Overkill, OVERKILL_MAX_LEVEL as usize),
        ] {
            let mut run = RunState::new(mode, 3);
            run.round = round;
            run.score = 1000;
            run.begin_round_with_elf_count(40);
            let mut best = run.banked_score();
            // Every roll flattens a few elves, but the boss stands and the quota is missed.
            let rolls = run.max_rolls();
            for roll in 1..=rolls {
                let rep = run.record_roll(&RollStyleStats {
                    elf_points: 150,
                    knocked: 2,
                    remaining: 40 - 2 * roll as usize,
                    boss_still_standing: true,
                    ..Default::default()
                });
                best = best.max(run.banked_score());
                assert_eq!(rep.retrying_boss, roll == rolls, "{mode:?} round {round}");
            }
            assert_eq!(run.score, 1000);
            assert_eq!(
                best, 1000,
                "{mode:?} round {round}: the best score kept forfeited points"
            );

            // Won on the replay, the round's points are the run's for good.
            run.begin_round_with_elf_count(40);
            let _ = run.record_roll(&RollStyleStats {
                elf_points: 400,
                knocked: 40,
                remaining: 0,
                ..Default::default()
            });
            assert!(run.score > 1400);
            assert_eq!(run.banked_score(), run.score);
        }

        // Rounds that are never replayed bank every roll as it lands.
        let mut run = RunState::new(GameMode::Endless, 3);
        run.begin_round_with_elf_count(10);
        let _ = run.record_roll(&RollStyleStats {
            elf_points: 30,
            knocked: 3,
            remaining: 7,
            ..Default::default()
        });
        assert_eq!((run.score, run.banked_score()), (30, 30));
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

    #[test]
    fn overkill_grows_the_rack_every_round_and_breaks_the_lane_at_the_end() {
        let mut run = RunState::new(GameMode::Overkill, 5);
        assert_eq!(run.max_rolls(), 3);
        let mut last_size = 0;
        for level in 1..=OVERKILL_MAX_LEVEL {
            let stage = run.current_stage();
            assert_eq!(stage, StageId::Overkill(level));
            let size = stage.formation().len();
            assert!(size > last_size, "level {level} rack ({size}) must outgrow {last_size}");
            last_size = size;
            run.begin_round_with_elf_count(size);
            // The quota climbs from half the rack towards nine in ten, and never asks for a strike.
            let need = run.required_clears();
            assert!(
                need >= size.div_ceil(2) && need < size,
                "level {level}: need {need} of {size}"
            );

            if level == OVERKILL_MAX_LEVEL {
                // Falling short on the last rack costs a heart and replays it, for no points.
                let score_before_last_rack = run.score;
                for _ in 0..run.max_rolls() {
                    let rep = run.record_roll(&RollStyleStats {
                        elf_points: 30,
                        knocked: 3,
                        remaining: size - 3,
                        ..Default::default()
                    });
                    assert!(!rep.lane_broken);
                }
                assert_eq!(
                    (run.hearts, run.round, run.phase),
                    (2, level as usize, RunPhase::Playing)
                );
                assert_eq!(run.score, score_before_last_rack);
                run.begin_round_with_elf_count(size);
            }

            let rep = run.record_roll(&RollStyleStats {
                elf_points: 10 * size as u32,
                knocked: size,
                remaining: 0,
                ..Default::default()
            });
            assert!(rep.is_strike && rep.quota_met);
            if level < OVERKILL_MAX_LEVEL {
                assert_eq!(run.phase, RunPhase::ProShop);
                // No perk ever runs out in Overkill: always take the first card.
                assert!(run.pick_shop_perk(0).is_some());
            } else {
                assert!(rep.lane_broken);
                assert_eq!(run.phase, RunPhase::Victory);
            }
        }
        assert_eq!(last_size, 200);
        assert_eq!(run.perks.total_perks(), OVERKILL_MAX_LEVEL as usize - 1);
    }

    #[test]
    fn one_roll_heaps_pay_more_per_elf_the_bigger_they_get() {
        let score_for = |knocked: usize| {
            let mut run = RunState::new(GameMode::Practice(StageId::ElfpocalypseArena), 1);
            run.begin_round_with_elf_count(300);
            run.record_roll(&RollStyleStats {
                knocked,
                remaining: 300 - knocked,
                ..Default::default()
            })
            .points_earned
        };
        assert_eq!(score_for(14), 0);
        assert_eq!(score_for(15), 75);
        assert_eq!(score_for(40), 320);
        assert_eq!(score_for(100), 1200);
    }
}
