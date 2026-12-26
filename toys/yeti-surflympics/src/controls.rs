//! Player input helpers and the 9-bot adversarial test suite for Yeti Surflympics V2.
//!
//! V2 uses two unified split-screen actions ([`Action::Trick`] on the left,
//! [`Action::Affix`] on the right) sharing the same **Read → Wait for Gold → Commit**
//! cadence, with zero manual underwater steering.
//! [`DemoBot`] drives the live `?demo` attract mode using the exact same discrete taps
//! available to a human player.

use engine::sim::Rng;

use crate::sim::{Action, FLIP_TIME, GRAVITY, MAX_TRICK_SPINS, MotionState, Phase, SKIM_CREST_START, SurfSim};

/// Human-paced skilled surfer that drives `?demo` mode and verifies the high-skill ceiling.
#[derive(Clone, Debug)]
pub struct DemoBot {
    cooldown: f32,
}

impl Default for DemoBot {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoBot {
    /// Minimum spacing between discrete taps, seconds.
    pub const TAP_GAP: f32 = 0.16;

    pub fn new() -> Self {
        Self { cooldown: 0.0 }
    }

    /// Inspect the live simulation and return at most one discrete [`Action`] tap this step.
    pub fn decide(&mut self, dt: f32, sim: &SurfSim) -> Option<Action> {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !sim.running() || self.cooldown > 0.0 {
            return None;
        }
        let act = choose_skilled_action(sim);
        if act.is_some() {
            self.cooldown = Self::TAP_GAP;
        }
        act
    }
}

/// Checks if the current ballistic arc passes near any un-ridden Star Rail within `horizon` s.
fn rail_along_arc(sim: &SurfSim, horizon: f32) -> bool {
    if sim.motion != MotionState::Air {
        return false;
    }
    let tol = sim.rail_capture_tol() + 1.2;
    let steps = (horizon / 0.04).ceil() as i32;
    for i in 1..=steps {
        let t = i as f32 * 0.04;
        let px = sim.pos.x + sim.vel.x * t;
        let py = sim.pos.y + sim.vel.y * t - 0.5 * GRAVITY * t * t;
        if py <= 1.0 {
            break;
        }
        for rail in &sim.rails {
            if rail.ridden {
                continue;
            }
            if px >= rail.x0 - 1.5 && px <= rail.x1 - 3.0 && (py - rail.y_at(px)).abs() <= tol {
                return true;
            }
        }
    }
    false
}

fn choose_skilled_action(sim: &SurfSim) -> Option<Action> {
    match sim.motion {
        MotionState::Water => {
            if sim.in_breach_window() && !sim.breach_flip_queued && sim.trick_lockout <= 0.0 {
                // Skip breach spin if a low Band 0 rail sits immediately ahead of the exit.
                let low_rail_ahead = sim.rails.iter().any(|r| {
                    !r.ridden && r.tier == 0 && r.x0 <= sim.pos.x + 14.0 && r.x1 >= sim.pos.x + 4.0 && r.y0 <= 8.5
                });
                if !low_rail_ahead {
                    return Some(Action::Trick);
                }
            }
            None
        }
        MotionState::Air => {
            // Strategic push-your-luck banking:
            // - After a Water Skim chain (consecutive_skims >= 1) with a juicy pot, dive cleanly
            //   to lock in the boosted score and build the Clean Bank Streak!
            // - Without a skim yet, push toward max multiplier / a big pot before banking; if we
            //   descend to the sea while still building speed & multiplier, Water Skim naturally!
            let ready_to_bank = ((sim.consecutive_skims >= 1 && sim.unbanked_value() >= 15_000)
                || (sim.unbanked_value() >= 36_000 && sim.combo_mult >= 7.0)
                || (sim.unbanked_value() >= 22_000 && sim.streak < 2 && sim.combo_mult >= 6.0))
                && sim.vel.y < -2.0;

            let splash_t = sim.time_to_splash();

            // 0. If currently in a Spin & Stick, read the Gold window: either push to 720°/1080°
            //    when sky and rails are clear, or stick cleanly on Perfect!
            if sim.flipping {
                if let Some((spins, perfect)) = sim.trick_stick_zone() {
                    let rail_soon = !ready_to_bank && rail_along_arc(sim, FLIP_TIME + 0.55);
                    let can_push_higher = spins < MAX_TRICK_SPINS && splash_t > FLIP_TIME + 0.65 && !rail_soon;
                    if !can_push_higher && (perfect || sim.spin_turns() >= spins as f32 + 0.05) {
                        return Some(Action::Trick);
                    }
                }
                return None;
            }

            // 1. Snap onto reachable Star Rails unless intentionally diving to bank.
            if !ready_to_bank && sim.can_snap_rail_now().is_some() {
                return Some(Action::Affix);
            }

            // 2. If a Star Rail sits right along our upcoming arc, stay level to catch it.
            if !ready_to_bank && rail_along_arc(sim, 0.70) {
                return None;
            }

            // 3. Descending to the sea: push our luck with a high-speed Water Skim -> Crest Launch
            //    when building speed/multiplier (or chasing a fresh skim boost before banking),
            //    otherwise dive cleanly to SAFE BANK when the pot is hot.
            if sim.can_snap_skim_now() {
                let want_skim = sim.time_left > 14.0
                    && sim.consecutive_skims < 2
                    && (!ready_to_bank || (sim.consecutive_skims == 0 && sim.combo_mult < 7.5));
                if want_skim {
                    return Some(Action::Affix);
                }
                return None;
            }

            // 4. Discretion on Spin & Stick: one fresh, measured trick per arc (wait for Apex
            //    zenith when climbing steeply; never spam stale tricks or start right before a rail).
            if sim.arc_tricks == 0 && sim.trick_lockout <= 0.0 && sim.trick_poise <= 0.0 && splash_t > FLIP_TIME + 0.55
            {
                let rail_blocks_spin = !ready_to_bank && rail_along_arc(sim, FLIP_TIME + 0.50);
                // On tall climbs, wait until approaching Apex so the spin sweeps through Zenith!
                let near_apex_or_ready = sim.can_claim_apex() || sim.vel.y <= 11.0;
                if !rail_blocks_spin && near_apex_or_ready {
                    return Some(Action::Trick);
                }
            }
            None
        }
        MotionState::Rail { .. } => {
            // Wait for the golden Super Lip zone (u >= 0.68) for a Super Lip Launch!
            if sim.in_rail_lip_zone() && sim.rail_progress() >= 0.72 {
                return Some(Action::Affix);
            }
            // On Band 4 Santa's Starway, throw a flashy mid-rail Star Pop at the u=0.50 crystal.
            if let Some(r) = sim.current_rail()
                && r.tier == 4
                && sim.in_rail_star_pop_zone()
                && sim.rail_progress() >= 0.48
            {
                return Some(Action::Trick);
            }
            None
        }
        MotionState::Skim => {
            // Hold into the golden Crest Sweet Spot, then launch cleanly into Star Rails!
            if sim.skim_time >= SKIM_CREST_START + 0.06 {
                return Some(Action::Affix);
            }
            None
        }
    }
}

/// Strategy identifier for the adversarial verification suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotKind {
    HandsOff,
    LeftSpammer,
    RightSpammer,
    BothSpammer,
    MicroSkimLooper,
    CautiousSurfer,
    FlipOnlySurfer,
    NoisyHuman,
    SkilledTrickRailSkim,
}

#[derive(Clone, Debug)]
pub struct BotTelemetry {
    pub kind: BotKind,
    pub score: u32,
    pub jumps: u32,
    pub clean: u32,
    pub flops: u32,
    pub flips: u32,
    pub rails: u32,
    pub skims: u32,
    pub super_lips: u32,
    pub crest_launches: u32,
    pub max_apex: f32,
    pub top_speed: f32,
    pub landmarks: usize,
    pub taps: u32,
    pub taps_per_sec: f32,
}

/// Realistic imperfect human player model: reacts strictly to instantaneous on-screen visual cues
/// (no ballistic `rail_along_arc` oracle!) with 150 ms visual reaction latency + ±60 ms jitter.
struct NoisyHumanBot {
    rng: Rng,
    pending: Option<(f32, Action)>,
    cooldown: f32,
}

impl NoisyHumanBot {
    fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0xA5A5_5A5A),
            pending: None,
            cooldown: 0.0,
        }
    }

    fn reaction_delay(&mut self) -> f32 {
        (0.15 + self.rng.range_f32(-0.06, 0.06)).max(0.08)
    }

    fn schedule(&mut self, action: Action) {
        if self.pending.is_none() && self.cooldown <= 0.0 {
            let delay = self.reaction_delay();
            self.pending = Some((delay, action));
        }
    }

    fn decide(&mut self, dt: f32, sim: &SurfSim) -> Option<Action> {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !sim.running() {
            self.pending = None;
            return None;
        }
        if let Some((mut rem, act)) = self.pending {
            rem -= dt;
            if rem <= 0.0 {
                self.pending = None;
                self.cooldown = 0.22;
                return Some(act);
            } else {
                self.pending = Some((rem, act));
                return None;
            }
        }
        if self.cooldown > 0.0 {
            return None;
        }

        match sim.motion {
            MotionState::Water => None,
            MotionState::Air => {
                // Visual cue 0: While spinning, watch for the Gold Stick ring -> react 150 ± 60 ms later!
                if sim.flipping {
                    if sim.trick_stick_zone().is_some() {
                        self.schedule(Action::Trick);
                    }
                    return None;
                }

                let want_bank = sim.unbanked_value() >= 14_000 && sim.vel.y < -2.0;

                // Visual cue 1: Star Rail reticle enters near-approach / lock-on sightline (no oracle!).
                if !want_bank && sim.phase == Phase::Heat && sim.affix_lockout <= 0.0 && !sim.is_mid_flip_blocked() {
                    let lead_x = (sim.vel.x * 0.16).clamp(3.0, 12.0);
                    let tol = sim.rail_capture_tol() + 1.8;
                    let sees_rail = sim.rails.iter().any(|r| {
                        !r.ridden
                            && sim.pos.x + lead_x >= r.x0
                            && sim.pos.x <= r.x1 - 3.5
                            && (sim.pos.y - r.y_at((sim.pos.x + lead_x).clamp(r.x0, r.x1))).abs() <= tol
                    });
                    if sees_rail {
                        self.schedule(Action::Affix);
                        return None;
                    }
                }

                // Visual cue 2: Water approach ring tightens on descent -> react to Water Skim.
                if !want_bank
                    && sim.phase == Phase::Heat
                    && sim.affix_lockout <= 0.0
                    && !sim.is_mid_flip_blocked()
                    && sim.vel.y < -3.0
                    && sim.arc_apex >= 3.5
                    && sim.consecutive_skims == 0
                    && sim.time_left > 12.0
                {
                    let tts = sim.time_to_splash();
                    if tts > 0.14 && tts <= 0.36 {
                        self.schedule(Action::Affix);
                        return None;
                    }
                }

                // Visual cue 3: Start one fresh Spin & Stick when visibly high & clear of rails.
                if sim.arc_tricks == 0
                    && sim.trick_lockout <= 0.0
                    && sim.trick_poise <= 0.0
                    && sim.pos.y > 4.0
                    && sim.vel.y > -2.5
                {
                    let rail_in_front = sim.rails.iter().any(|r| {
                        !r.ridden
                            && r.x0 <= sim.pos.x + 28.0
                            && r.x1 >= sim.pos.x - 1.0
                            && (r.y_at(sim.pos.x.clamp(r.x0, r.x1)) - sim.pos.y).abs() <= 9.0
                    });
                    if !rail_in_front && sim.time_to_splash() > 1.45 {
                        self.schedule(Action::Trick);
                    }
                }
                None
            }
            MotionState::Rail { .. } => {
                // Visual cue: golden lip beacon approaching/reached.
                if sim.rail_progress() >= 0.60 {
                    self.schedule(Action::Affix);
                }
                None
            }
            MotionState::Skim => {
                // Visual cue: skim ring turns gold at SKIM_CREST_START (0.45 s) -> reacts 150 ± 60 ms later.
                if sim.skim_time >= SKIM_CREST_START {
                    self.schedule(Action::Affix);
                }
                None
            }
        }
    }
}

/// Runs a full 120-second heat with the chosen adversarial bot strategy.
pub fn run_bot_heat(kind: BotKind, seed: u64) -> BotTelemetry {
    const DT: f32 = 1.0 / 120.0;
    let mut sim = SurfSim::with_seed(seed);
    sim.start();
    sim.drain_events();

    let mut demo_bot = DemoBot::new();
    let mut noisy_human = NoisyHumanBot::new(seed);
    let mut spam_timer = 0.0_f32;
    let mut toggle = false;
    let mut taps = 0_u32;

    for _ in 0..((crate::sim::HEAT_SECONDS + 45.0) / DT) as usize {
        if sim.phase == Phase::Done {
            break;
        }
        let action: Option<Action> = match kind {
            BotKind::HandsOff => None,
            BotKind::LeftSpammer => {
                spam_timer += DT;
                if spam_timer >= 0.13 {
                    spam_timer = 0.0;
                    Some(Action::Trick)
                } else {
                    None
                }
            }
            BotKind::RightSpammer => {
                spam_timer += DT;
                if spam_timer >= 0.13 {
                    spam_timer = 0.0;
                    Some(Action::Affix)
                } else {
                    None
                }
            }
            BotKind::BothSpammer => {
                spam_timer += DT;
                if spam_timer >= 0.11 {
                    spam_timer = 0.0;
                    toggle = !toggle;
                    Some(if toggle { Action::Trick } else { Action::Affix })
                } else {
                    None
                }
            }
            BotKind::MicroSkimLooper => {
                spam_timer = (spam_timer - DT).max(0.0);
                if spam_timer > 0.0 {
                    None
                } else if sim.can_snap_skim_now() {
                    spam_timer = 0.12;
                    Some(Action::Affix)
                } else if sim.is_skimming() && sim.skim_time >= 0.20 {
                    // Always early-pop right after the grace window without hitting Crest or diving.
                    spam_timer = 0.12;
                    Some(Action::Affix)
                } else {
                    None
                }
            }
            BotKind::CautiousSurfer => {
                // Conservative single 360° Spin & Stick per jump with huge safety margin; no rails/skims.
                spam_timer = (spam_timer - DT).max(0.0);
                if spam_timer > 0.0 {
                    None
                } else if sim.in_air() {
                    if sim.flipping {
                        if let Some((1, _)) = sim.trick_stick_zone() {
                            spam_timer = 0.20;
                            Some(Action::Trick)
                        } else {
                            None
                        }
                    } else if sim.arc_tricks == 0
                        && sim.trick_lockout <= 0.0
                        && sim.trick_poise <= 0.0
                        && sim.time_to_splash() > FLIP_TIME + 0.65
                    {
                        spam_timer = 0.20;
                        Some(Action::Trick)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            BotKind::FlipOnlySurfer => {
                // Aggressive trick-only surfer: Breach Spin + 720°/1080° Apex Spin & Sticks, zero rails/skims.
                spam_timer = (spam_timer - DT).max(0.0);
                if spam_timer > 0.0 {
                    None
                } else if sim.in_breach_window() && !sim.breach_flip_queued && sim.trick_lockout <= 0.0 {
                    spam_timer = 0.16;
                    Some(Action::Trick)
                } else if sim.in_air() {
                    let splash_t = sim.time_to_splash();
                    if sim.flipping {
                        if let Some((spins, perfect)) = sim.trick_stick_zone() {
                            let can_push = spins < MAX_TRICK_SPINS && splash_t > FLIP_TIME + 0.60;
                            if !can_push && (perfect || sim.spin_turns() >= spins as f32 + 0.05) {
                                spam_timer = 0.16;
                                Some(Action::Trick)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else if sim.arc_tricks == 0
                        && sim.trick_lockout <= 0.0
                        && sim.trick_poise <= 0.0
                        && splash_t > FLIP_TIME + 0.45
                    {
                        spam_timer = 0.16;
                        Some(Action::Trick)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            BotKind::NoisyHuman => noisy_human.decide(DT, &sim),
            BotKind::SkilledTrickRailSkim => demo_bot.decide(DT, &sim),
        };

        if let Some(a) = action {
            sim.tap(a);
            taps += 1;
        }
        sim.step(DT);
    }

    assert_eq!(sim.phase, Phase::Done, "{kind:?} heat never finished");

    let landmarks = sim.landmarks.iter().filter(|&&b| b).count();
    BotTelemetry {
        kind,
        score: sim.score,
        jumps: sim.jumps,
        clean: sim.clean_entries,
        flops: sim.flops,
        flips: sim.total_flips,
        rails: sim.total_rails,
        skims: sim.total_skims,
        super_lips: sim.super_lips,
        crest_launches: sim.crest_launches,
        max_apex: sim.max_apex,
        top_speed: sim.top_speed,
        landmarks,
        taps,
        taps_per_sec: taps as f32 / crate::sim::HEAT_SECONDS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{DEFAULT_SEED, HEAT_SECONDS, LANDMARKS, Medal, medal_for};

    fn print_telemetry(t: &BotTelemetry) {
        println!(
            "{:<22} score={:<7} medal={:<8?} jumps={:<3} clean={:<3} flops={:<3} flips={:<3} rails={:<2} skims={:<2} lips={:<2} crests={:<2} apex={:<5.1} top={:<4.1} lm={}/{} taps={} ({:.2}/s)",
            format!("{:?}", t.kind),
            t.score,
            medal_for(t.score),
            t.jumps,
            t.clean,
            t.flops,
            t.flips,
            t.rails,
            t.skims,
            t.super_lips,
            t.crest_launches,
            t.max_apex,
            t.top_speed,
            t.landmarks,
            LANDMARKS.len(),
            t.taps,
            t.taps_per_sec,
        );
    }

    #[test]
    fn seven_bot_adversarial_separation_suite() {
        let hands_off = run_bot_heat(BotKind::HandsOff, DEFAULT_SEED);
        let left_spam = run_bot_heat(BotKind::LeftSpammer, DEFAULT_SEED);
        let right_spam = run_bot_heat(BotKind::RightSpammer, DEFAULT_SEED);
        let both_spam = run_bot_heat(BotKind::BothSpammer, DEFAULT_SEED);
        let micro_skim = run_bot_heat(BotKind::MicroSkimLooper, DEFAULT_SEED);
        let cautious = run_bot_heat(BotKind::CautiousSurfer, DEFAULT_SEED);
        let skilled = run_bot_heat(BotKind::SkilledTrickRailSkim, DEFAULT_SEED);

        println!("\n=== Yeti Surflympics V2 — 7-Bot Adversarial Suite (120s Heats) ===");
        for t in [
            &hands_off,
            &left_spam,
            &right_spam,
            &both_spam,
            &micro_skim,
            &cautious,
            &skilled,
        ] {
            print_telemetry(t);
        }

        // 1. Hands-off and spammers must NOT earn any medal, and LeftSpammer sticks zero tricks.
        assert_eq!(
            medal_for(hands_off.score),
            Medal::None,
            "HandsOff medaled: {}",
            hands_off.score
        );
        assert_eq!(
            medal_for(left_spam.score),
            Medal::None,
            "LeftSpammer medaled: {}",
            left_spam.score
        );
        assert_eq!(
            left_spam.flips, 0,
            "LeftSpammer must fumble instead of sticking tricks: {}",
            left_spam.flips
        );
        assert_eq!(
            medal_for(right_spam.score),
            Medal::None,
            "RightSpammer medaled: {}",
            right_spam.score
        );
        assert_eq!(
            medal_for(both_spam.score),
            Medal::None,
            "BothSpammer medaled: {}",
            both_spam.score
        );

        // 2. Micro-skim looper cannot farm high medals or beat real play.
        assert_eq!(
            medal_for(micro_skim.score),
            Medal::None,
            "MicroSkimLooper medaled: {}",
            micro_skim.score
        );
        assert!(
            micro_skim.score < cautious.score,
            "MicroSkimLooper exploited scoring: {} vs cautious {}",
            micro_skim.score,
            cautious.score
        );

        // 3. Cautious surfer earns Bronze or Silver (strictly below Gold).
        let cm = medal_for(cautious.score);
        assert!(
            cm >= Medal::Bronze && cm < Medal::Gold,
            "CautiousSurfer expected Bronze/Silver (< Gold), got {cm:?} ({})",
            cautious.score
        );

        // 4. Skilled Trick+Rail+Skim surfer achieves Gold/Platinum, hits all 4 landmarks,
        // banks cleanly >= 4 times, beats Cautious by > 2x, and stays calm (< 1.8 taps/s).
        let sm = medal_for(skilled.score);
        assert!(
            sm >= Medal::Gold,
            "Skilled expected Gold/Platinum, got {sm:?} ({})",
            skilled.score
        );
        assert_eq!(
            skilled.landmarks,
            LANDMARKS.len(),
            "Skilled only reached {}/{} landmarks (apex {:.1})",
            skilled.landmarks,
            LANDMARKS.len(),
            skilled.max_apex
        );
        assert!(
            skilled.clean >= 4,
            "Skilled should bank multiple clean dives (>= 4), got {}",
            skilled.clean
        );
        assert!(
            skilled.score > cautious.score * 2,
            "Skilled ({}) must beat Cautious ({}) by > 2x",
            skilled.score,
            cautious.score
        );
        assert!(
            (skilled.taps as f32) < HEAT_SECONDS * 1.8,
            "Skilled tapped too fast: {} ({:.2}/s)",
            skilled.taps,
            skilled.taps_per_sec
        );
        assert!(
            skilled.rails >= 4,
            "Skilled should actively ride Star Rails: {}",
            skilled.rails
        );
        assert!(
            skilled.skims >= 2,
            "Skilled should actively Water Skim: {}",
            skilled.skims
        );
    }

    #[test]
    fn skilled_bot_is_consistent_across_multiple_seeds() {
        for seed in [2026_1225_u64, 42, 999_001, 7_777_777] {
            let skilled = run_bot_heat(BotKind::SkilledTrickRailSkim, seed);
            let cautious = run_bot_heat(BotKind::CautiousSurfer, seed);
            println!(
                "seed={seed}: skilled={} ({:?}, clean={}, rails={}, skims={}, lm={}/4, apex={:.0}m, taps={:.2}/s) | cautious={} ({:?})",
                skilled.score,
                medal_for(skilled.score),
                skilled.clean,
                skilled.rails,
                skilled.skims,
                skilled.landmarks,
                skilled.max_apex,
                skilled.taps_per_sec,
                cautious.score,
                medal_for(cautious.score),
            );
            assert!(
                medal_for(skilled.score) >= Medal::Gold,
                "seed {seed} scored {}",
                skilled.score
            );
            assert!(skilled.clean >= 4, "seed {seed} clean banks {}", skilled.clean);
            assert!(skilled.score > cautious.score * 2, "seed {seed} separation failed");
            assert!(
                skilled.taps_per_sec < 1.8,
                "seed {seed} taps/s {:.2}",
                skilled.taps_per_sec
            );
        }
    }

    #[test]
    fn bot_noisy_human_medals() {
        let human = run_bot_heat(BotKind::NoisyHuman, DEFAULT_SEED);
        print_telemetry(&human);
        let hm = medal_for(human.score);
        assert!(
            hm >= Medal::Silver,
            "NoisyHuman (150ms delay ± 60ms jitter, no oracle) expected >= Silver, got {hm:?} ({})",
            human.score
        );
        assert!(
            human.rails >= 2,
            "NoisyHuman should genuinely hit Star Rails, got {}",
            human.rails
        );
        assert!(
            human.taps_per_sec < 1.8,
            "NoisyHuman tapped too fast: {:.2}/s",
            human.taps_per_sec
        );
    }

    #[test]
    fn bot_flip_only_surfer_below_gold() {
        let flip_only = run_bot_heat(BotKind::FlipOnlySurfer, DEFAULT_SEED);
        let skilled = run_bot_heat(BotKind::SkilledTrickRailSkim, DEFAULT_SEED);
        print_telemetry(&flip_only);
        let fm = medal_for(flip_only.score);
        assert_eq!(flip_only.rails, 0);
        assert_eq!(flip_only.skims, 0);
        assert!(
            fm >= Medal::Bronze && fm < Medal::Gold,
            "FlipOnlySurfer expected Bronze/Silver (< Gold), got {fm:?} ({})",
            flip_only.score
        );
        assert!(
            flip_only.score < skilled.score,
            "FlipOnlySurfer ({}) must score strictly below Skilled ({})",
            flip_only.score,
            skilled.score
        );
    }
}
