//! Player input helpers and the adversarial bot suite for Yeti Surflympics.
//!
//! The game is played with one button ([`Action::Affix`]): tap to lock onto a Star Rail, tap
//! in the golden lip to launch off it, tap to Water Skim and to pop off the crest. The sim
//! still understands [`Action::Trick`], but nothing here or in the front end sends it.
//! [`DemoBot`] drives the live `?demo` attract mode using the exact same discrete taps
//! available to a human player.

use engine::sim::Rng;
use glam::Vec2;

use crate::sim::{Action, MotionState, Phase, RAIL_GRACE, SKIM_CREST_START, SurfSim};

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
        let p = sim.arc_point(t);
        if p.y <= 1.0 {
            break;
        }
        if sim.rails.iter().any(|r| !r.ridden && r.capture_at(p, tol).is_some()) {
            return true;
        }
    }
    false
}

/// Seconds the skilled bot wants in hand when it hits the water with Krampus behind it.
const BANK_SLACK: f32 = 1.2;

/// With Krampus hunting, would riding the rail in reach to a Mega Lip still leave time to fall
/// to the sea afterwards? The skilled bot reads each rail before grabbing it: a dive bomb is a
/// way down, a kicker near the end of the fuse is a pot handed over.
fn rail_is_affordable(sim: &SurfSim) -> bool {
    if !sim.krampus.hunting {
        return true;
    }
    let Some((rail, s)) = sim.rail_catch() else {
        return true;
    };
    let speed = sim.speed().max(20.0);
    let ride = (rail.len() - s) / speed;
    let fall = SurfSim::lip_fall_time(rail, speed + 24.0);
    sim.krampus.fuse - ride - fall > BANK_SLACK
}

fn choose_skilled_action(sim: &SurfSim) -> Option<Action> {
    match sim.motion {
        MotionState::Water => None,
        MotionState::Air => {
            // Krampus sets the deadline. With him hunting, only grab a rail that still leaves
            // time to get down afterwards; otherwise keep hands off and fall for the bank.
            let snap = sim.can_snap_rail_now().is_some();
            if snap && rail_is_affordable(sim) {
                return Some(Action::Affix);
            }

            // If a Star Rail sits right along our upcoming arc, wait for it.
            if !sim.krampus.hunting && rail_along_arc(sim, 0.70) {
                return None;
            }

            // 3. Descending to the sea: push our luck with a high-speed Water Skim -> Crest Launch
            //    when building speed/multiplier (or chasing a fresh skim boost before banking),
            //    otherwise dive cleanly to SAFE BANK when the pot is hot.
            if sim.can_snap_skim_now() {
                // Never with Krampus on the clock: a crest launch is a long way back up.
                let want_skim = sim.time_left > 14.0 && sim.consecutive_skims < 2 && !sim.krampus.hunting;
                if want_skim {
                    return Some(Action::Affix);
                }
            }
            None
        }
        MotionState::Rail { .. } => {
            // Ride every loop, then hang on for the white-hot tip and a Mega Lip. If the tip is
            // too short to hit at this speed, settle for the gold.
            let rail = sim.current_rail()?;
            // Krampus is too close to finish the ride: let go wherever the rail is not
            // throwing us upward.
            let left = (rail.len() - sim.rail_s) / sim.rail_speed.max(1.0);
            // Nor is there any point hanging on for a lip that throws us higher than he
            // gives us time to fall back from (he may have woken mid-ride).
            let lip_fall = SurfSim::lip_fall_time(rail, sim.rail_speed + 20.0);
            let must_bail = sim.krampus.hunting
                && (sim.dive_margin().is_some_and(|m| m < BANK_SLACK)
                    || sim.krampus.fuse - left - lip_fall < BANK_SLACK);
            let lets_go_downward = rail.angle_at(sim.rail_s).sin() < 0.15;
            if must_bail && sim.rail_time >= RAIL_GRACE && lets_go_downward {
                return Some(Action::Affix);
            }
            let tip_time = (rail.len() - rail.tip_s_at(sim.rail_speed)) / sim.rail_speed.max(1.0);
            let go = if tip_time >= 0.07 {
                sim.in_rail_tip_zone() && left <= tip_time * 0.75
            } else {
                sim.in_rail_lip_zone() && left <= 0.12
            };
            go.then_some(Action::Affix)
        }
        MotionState::Skim => {
            // Hold into the golden Crest Sweet Spot, then launch cleanly into Star Rails!
            (sim.skim_time >= SKIM_CREST_START + 0.06).then_some(Action::Affix)
        }
    }
}

/// Strategy identifier for the adversarial verification suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotKind {
    HandsOff,
    Spammer,
    MicroSkimLooper,
    NoisyHuman,
    Skilled,
}

#[derive(Clone, Debug)]
pub struct BotTelemetry {
    pub kind: BotKind,
    pub score: u32,
    pub jumps: u32,
    pub clean: u32,
    pub flops: u32,
    pub rails: u32,
    pub loops: u32,
    pub megas: u32,
    pub derails: u32,
    pub thunderclaps: u32,
    pub escapes: u32,
    pub snatches: u32,
    pub best_bank: u32,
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
    pending: Option<f32>,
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

    fn schedule(&mut self) {
        if self.pending.is_none() && self.cooldown <= 0.0 {
            self.pending = Some((0.15 + self.rng.range_f32(-0.06, 0.06)).max(0.08));
        }
    }

    fn decide(&mut self, dt: f32, sim: &SurfSim) -> Option<Action> {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !sim.running() {
            self.pending = None;
            return None;
        }
        if let Some(rem) = self.pending {
            if rem - dt <= 0.0 {
                self.pending = None;
                self.cooldown = 0.22;
                return Some(Action::Affix);
            }
            self.pending = Some(rem - dt);
            return None;
        }
        if self.cooldown > 0.0 {
            return None;
        }

        match sim.motion {
            MotionState::Water => {}
            MotionState::Air => {
                // A cautious human: dives as soon as Krampus is in sight behind.
                let want_bank = sim.dive_margin().is_some_and(|m| m < 4.5);
                if want_bank || sim.phase != Phase::Heat || sim.affix_lockout > 0.0 {
                    return None;
                }

                // Visual cue 1: Star Rail reticle enters near-approach / lock-on sightline (no oracle!).
                let lead = Vec2::new((sim.vel.x * 0.16).clamp(3.0, 12.0), sim.vel.y * 0.16);
                let tol = sim.rail_capture_tol() + 1.8;
                if sim
                    .rails
                    .iter()
                    .any(|r| !r.ridden && r.capture_at(sim.pos + lead, tol).is_some())
                {
                    self.schedule();
                    return None;
                }

                // Visual cue 2: Water approach ring tightens on descent -> react to Water Skim.
                if sim.vel.y < -3.0 && sim.arc_apex >= 3.5 && sim.consecutive_skims == 0 && sim.time_left > 12.0 {
                    let tts = sim.time_to_splash();
                    if tts > 0.14 && tts <= 0.36 {
                        self.schedule();
                    }
                }
            }
            MotionState::Rail { .. } => {
                // Visual cue: the white-hot tip rushing up. Start the tap early enough that an
                // average reaction lands just inside it; a slow one derails.
                if sim
                    .current_rail()
                    .is_some_and(|r| sim.rail_s >= r.tip_s_at(sim.rail_speed) - sim.rail_speed * 0.11)
                {
                    self.schedule();
                }
            }
            MotionState::Skim => {
                // Visual cue: skim ring turns gold at SKIM_CREST_START (0.45 s) -> reacts 150 ± 60 ms later.
                if sim.skim_time >= SKIM_CREST_START {
                    self.schedule();
                }
            }
        }
        None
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
    let mut taps = 0_u32;

    for _ in 0..((crate::sim::HEAT_SECONDS + 45.0) / DT) as usize {
        if sim.phase == Phase::Done {
            break;
        }
        let tap = match kind {
            BotKind::HandsOff => false,
            BotKind::Spammer => {
                spam_timer += DT;
                let fire = spam_timer >= 0.13;
                if fire {
                    spam_timer = 0.0;
                }
                fire
            }
            BotKind::MicroSkimLooper => {
                // Skims every landing and pops straight off after the grace window, never
                // waiting for the crest or riding a rail.
                spam_timer = (spam_timer - DT).max(0.0);
                let fire =
                    spam_timer <= 0.0 && (sim.can_snap_skim_now() || (sim.is_skimming() && sim.skim_time >= 0.20));
                if fire {
                    spam_timer = 0.12;
                }
                fire
            }
            BotKind::NoisyHuman => noisy_human.decide(DT, &sim).is_some(),
            BotKind::Skilled => demo_bot.decide(DT, &sim).is_some(),
        };

        if tap {
            sim.tap(Action::Affix);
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
        rails: sim.total_rails,
        loops: sim.total_loops,
        megas: sim.mega_lips,
        derails: sim.derails,
        thunderclaps: sim.thunderclaps,
        escapes: sim.krampus_escapes,
        snatches: sim.krampus_snatches,
        best_bank: sim.best_bank,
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
    use crate::sim::{DEFAULT_SEED, LANDMARKS, Medal, medal_for};

    const SEEDS: [u64; 6] = [DEFAULT_SEED, 42, 999_001, 7_777_777, 31_337, 8_675_309];

    fn print_telemetry(seed: u64, t: &BotTelemetry) {
        println!(
            "seed={seed:<9} {:<16} score={:<8} medal={:<8?} jumps={:<3} rails={:<2} loops={:<2} skims={:<2} lips={:<2} megas={:<2} derails={:<2} claps={:<2} esc={:<2} snatch={:<2} best={:<7} apex={:<5.1} top={:<4.1} lm={}/{} taps={:.2}/s",
            format!("{:?}", t.kind),
            t.score,
            medal_for(t.score),
            t.jumps,
            t.rails,
            t.loops,
            t.skims,
            t.super_lips,
            t.megas,
            t.derails,
            t.thunderclaps,
            t.escapes,
            t.snatches,
            t.best_bank,
            t.max_apex,
            t.top_speed,
            t.landmarks,
            LANDMARKS.len(),
            t.taps_per_sec,
        );
    }

    /// Every bot on every seed, each heat on its own thread.
    fn survey(kinds: &[BotKind]) -> Vec<(u64, BotTelemetry)> {
        let runs: Vec<_> = SEEDS
            .iter()
            .flat_map(|&seed| kinds.iter().map(move |&kind| (seed, kind)))
            .map(|(seed, kind)| std::thread::spawn(move || (seed, run_bot_heat(kind, seed))))
            .collect();
        let out: Vec<_> = runs.into_iter().map(|h| h.join().expect("bot heat panicked")).collect();
        for (seed, t) in &out {
            print_telemetry(*seed, t);
        }
        out
    }

    #[test]
    fn lazy_and_mashing_play_never_medals() {
        for (seed, t) in survey(&[BotKind::HandsOff, BotKind::Spammer, BotKind::MicroSkimLooper]) {
            assert_eq!(
                medal_for(t.score),
                Medal::None,
                "{:?} medaled on seed {seed}: {}",
                t.kind,
                t.score
            );
        }
    }

    #[test]
    fn skilled_one_button_play_earns_gold_on_every_seed() {
        let runs = survey(&[BotKind::Skilled]);
        for (seed, t) in &runs {
            assert!(medal_for(t.score) >= Medal::Gold, "seed {seed} scored {}", t.score);
            assert!(t.clean >= 4, "seed {seed} clean banks {}", t.clean);
            assert!(t.rails >= 4, "seed {seed} rode only {} rails", t.rails);
            assert!(t.landmarks >= 3, "seed {seed} reached {} landmarks", t.landmarks);
            assert!(t.taps_per_sec < 1.8, "seed {seed} taps/s {:.2}", t.taps_per_sec);
        }
        assert!(
            runs.iter().any(|(_, t)| t.landmarks == LANDMARKS.len()),
            "nobody reached the comet belt"
        );
        let skims: u32 = runs.iter().map(|(_, t)| t.skims).sum();
        // It only skims while Krampus is asleep, so less than once a heat.
        assert!(skims >= 2, "skilled play should Water Skim, got {skims}");
        let megas: u32 = runs.iter().map(|(_, t)| t.megas).sum();
        assert!(
            megas >= 6 * SEEDS.len() as u32,
            "skilled play should Mega Lip, got {megas}"
        );
        let (escapes, snatches) = runs
            .iter()
            .fold((0, 0), |(e, s), (_, t)| (e + t.escapes, s + t.snatches));
        assert!(
            escapes >= 3 * SEEDS.len() as u32,
            "skilled play should wake Krampus and get away, got {escapes}"
        );
        assert!(
            snatches * 8 <= escapes,
            "skilled play lost {snatches} pots of {escapes}"
        );
        let loops: u32 = runs.iter().map(|(_, t)| t.loops).sum();
        assert!(
            loops >= SEEDS.len() as u32,
            "skilled play should ride loops, got {loops}"
        );
    }

    #[test]
    fn noisy_human_medals_but_trails_the_skilled_bot() {
        let runs = survey(&[BotKind::NoisyHuman, BotKind::Skilled]);
        let total = |kind| -> u32 { runs.iter().filter(|(_, t)| t.kind == kind).map(|(_, t)| t.score).sum() };
        for (seed, t) in runs.iter().filter(|(_, t)| t.kind == BotKind::NoisyHuman) {
            assert!(
                medal_for(t.score) >= Medal::Silver,
                "NoisyHuman (150ms delay ± 60ms jitter, no oracle) missed the podium on seed {seed}: {}",
                t.score
            );
            assert!(t.rails >= 2, "seed {seed}: NoisyHuman hit only {} rails", t.rails);
            assert!(t.taps_per_sec < 1.8, "seed {seed} taps/s {:.2}", t.taps_per_sec);
        }
        assert!(total(BotKind::NoisyHuman) < total(BotKind::Skilled));
    }
}
