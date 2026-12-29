//! Bots for Yeti Surflympics: the attract-mode surfer and the cast that keeps the scoring honest.
//!
//! Every bot answers one question each step, "is the button down?", which is all a player can
//! say too. [`Surfer`] reads the wave the way a player is meant to: it looks at which section it
//! is in and how much room the curl is leaving, and picks a line for it.

use engine::sim::Rng;

use crate::sim::{Card, MAX_SPINS, Phase, SPIN_TIME, SectionKind, Stats, SurfSim, TUBE_LENGTH, WAVES_PER_HEAT};

/// What a [`Surfer`] is willing to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Reads the sections: tube in the barrels, airs off the bowls, turns on the walls.
    Complete,
    /// Turns only: never leaves the lip and never slows down for a tube.
    TurnsOnly,
    /// Airs wherever there is room, and nothing else.
    AirsOnly,
    /// Holds a safe high line to the end of the wave.
    Cruise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    /// Let go until the bottom of the face.
    Drop,
    /// Hold until the turn will top out at this share of the face.
    Climb { top: f32 },
    /// Hold through the lip.
    Launch,
}

/// A surfer that plans its line from the section it is in and the room the curl leaves.
#[derive(Clone, Debug)]
pub struct Surfer {
    style: Style,
    /// 0 for a surfer that cuts everything as fine as the wave allows, 1 for one that leaves
    /// the margins a person needs.
    caution: f32,
    line: Line,
    /// Spins wanted from this air.
    spins_wanted: u32,
    air_planned: bool,
    was_down: bool,
}

impl Default for Surfer {
    fn default() -> Self {
        Self::new(Style::Complete)
    }
}

impl Surfer {
    pub fn new(style: Style) -> Self {
        Self {
            style,
            caution: 0.0,
            line: Line::Drop,
            spins_wanted: 0,
            air_planned: false,
            was_down: false,
        }
    }

    /// A surfer that leaves room for slow hands: turns a little short of the lip, spins only
    /// with time to spare, and runs from the curl sooner.
    pub fn careful(style: Style) -> Self {
        Self {
            caution: 1.0,
            ..Self::new(style)
        }
    }

    /// Whether the button should be down this step.
    pub fn decide(&mut self, sim: &SurfSim) -> bool {
        let down = match sim.phase {
            // A fresh press drops in on the next wave.
            Phase::Ready | Phase::Lineup => !sim.hold,
            Phase::Riding if sim.in_air() => self.decide_air(sim),
            Phase::Riding => {
                self.air_planned = false;
                self.decide_face(sim)
            }
            _ => false,
        };
        self.was_down = down;
        down
    }

    fn decide_air(&mut self, sim: &SurfSim) -> bool {
        let Some(air) = sim.ride.air else { return false };
        if !self.air_planned {
            self.air_planned = true;
            self.line = Line::Drop;
            let spare = 0.1 + 0.22 * self.caution;
            let fits = ((air.time_left() - spare) / SPIN_TIME).floor().max(0.0) as u32;
            self.spins_wanted = if self.style == Style::TurnsOnly {
                0
            } else {
                fits.min(MAX_SPINS)
            };
        }
        // Each spin is a fresh press: if there are more to ask for, do the opposite of
        // whatever the button is doing now.
        air.queued < self.spins_wanted && !sim.hold
    }

    fn decide_face(&mut self, sim: &SurfSim) -> bool {
        let r = &sim.ride;
        let wave = sim.current_wave();
        let gap = r.gap();
        let face = sim.face_at(r.x).max(0.1);
        // Hold a line at `want` of the face (below zero is out on the flats, which is a brake).
        let trim = |want: f32| r.heading < ((want - r.u / face) * 3.0).clamp(-0.6, 0.6);

        if self.style == Style::Cruise {
            return trim(0.8);
        }
        // Too close for anything but running: take the high line until there is room again.
        if gap < 4.5 + 2.5 * self.caution && !sim.covered(r.x) {
            self.line = Line::Drop;
            return trim(0.85);
        }
        let barrel_near =
            wave.amount(SectionKind::Barrel, r.x) > 0.3 || wave.amount(SectionKind::Barrel, r.x + 20.0) > 0.3;
        // No tube riding: a barrel peels faster than a carve covers ground, so run through it.
        if self.style != Style::Complete && barrel_near && gap < 13.0 {
            self.line = Line::Drop;
            return trim(0.85);
        }
        if self.style == Style::Complete {
            // The barrel: sit under the lip, climbing to speed up and sinking to slow down.
            let barrel_here = wave.amount(SectionKind::Barrel, r.x) > 0.5;
            if barrel_here && gap < TUBE_LENGTH + 1.0 {
                self.line = Line::Drop;
                let want = if gap < 2.5 + 1.5 * self.caution {
                    0.8
                } else if gap > 5.0 + 1.0 * self.caution {
                    0.3
                } else {
                    0.55
                };
                return trim(want);
            }
            // Nearly there: stop turning and settle on a low line so the curl closes the last
            // of the gap before the barrel runs out.
            if barrel_here && wave.amount(SectionKind::Barrel, r.x + 12.0) > 0.5 {
                self.line = Line::Drop;
                return trim(if gap < TUBE_LENGTH + 5.0 { 0.35 } else { 0.1 });
            }
        }

        match self.line {
            Line::Drop => {
                // Start the bottom turn early enough that it rounds out near the trough.
                if r.heading > 0.0 || lowest_if_held(sim) > 0.06 + 0.08 * self.caution {
                    return false;
                }
                let launch = match self.style {
                    Style::TurnsOnly | Style::Cruise => false,
                    Style::AirsOnly => true,
                    // Airs belong on the bowls.
                    Style::Complete => wave.amount(SectionKind::Bowl, r.x + 12.0) > 0.4,
                };
                self.line = if launch && gap > 9.0 + 3.0 * self.caution {
                    Line::Launch
                } else {
                    Line::Climb {
                        top: 0.93 - 0.07 * self.caution,
                    }
                };
                true
            }
            Line::Climb { top } => {
                if r.heading > 0.0 && top_if_released(sim).is_none_or(|t| t >= top) {
                    self.line = Line::Drop;
                    return false;
                }
                true
            }
            Line::Launch => {
                // Call it off if the landing would be in the foam or there is no lift in it.
                if r.heading > 0.5 && !landing_is_clear(sim, self.caution) {
                    self.line = Line::Drop;
                    return false;
                }
                true
            }
        }
    }
}

const LOOK_DT: f32 = 1.0 / 60.0;

/// Roll a copy of the ride forward with the button fixed until `done`, for at most two seconds.
fn look_ahead(sim: &SurfSim, hold: bool, mut done: impl FnMut(&SurfSim) -> bool) -> SurfSim {
    let mut ahead = sim.clone();
    ahead.hold = hold;
    for _ in 0..120 {
        if !ahead.riding() || done(&ahead) {
            break;
        }
        ahead.step(LOOK_DT);
    }
    ahead
}

/// How low on the face (as a share) the board gets if the button goes down now.
fn lowest_if_held(sim: &SurfSim) -> f32 {
    let ahead = look_ahead(sim, true, |s| s.ride.heading >= 0.0);
    ahead.ride.u / ahead.face_at(ahead.ride.x).max(0.1)
}

/// How high the turn tops out if the button comes up now; `None` if it leaves the lip anyway.
fn top_if_released(sim: &SurfSim) -> Option<f32> {
    let ahead = look_ahead(sim, false, |s| s.in_air() || s.ride.heading <= 0.0);
    (ahead.riding() && !ahead.in_air()).then(|| ahead.face_share())
}

/// Whether holding on leads to an air with time for a spin that comes down ahead of the curl.
fn landing_is_clear(sim: &SurfSim, caution: f32) -> bool {
    let ahead = look_ahead(sim, true, |s| s.in_air());
    let Some(air) = ahead.ride.air else { return false };
    let time = air.time_left();
    let landing_gap = ahead.ride.gap() + (air.vx - ahead.current_wave().peel_at(ahead.ride.curl_x)) * time;
    time > SPIN_TIME + 0.15 + 0.2 * caution && landing_gap > 2.5 + 4.0 * caution
}

/// Strategies for the scoring tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotKind {
    /// Never touches the button after dropping in.
    Idle,
    /// Never lets go.
    Holder,
    /// Presses and releases at random.
    Masher,
    /// A steady rhythm of holds, blind to the wave.
    Metronome,
    Surfer(Style),
    /// A careful [`Style::Complete`] surfer played through a person's hands ([`Hands`]).
    Human,
}

/// A person's thumb: it acts a moment after the decision is made, and once it has moved it
/// cannot move again straight away.
#[derive(Clone, Debug)]
pub struct Hands {
    rng: Rng,
    down: bool,
    /// Seconds since the button last changed.
    since: f32,
    /// Seconds the thumb must rest before its next move.
    dwell: f32,
    /// A change on its way: the new state and the seconds until it lands.
    pending: Option<(bool, f32)>,
}

impl Hands {
    /// Seconds from decision to action, and from one action to the next.
    pub const REACTION: (f32, f32) = (0.05, 0.13);
    pub const DWELL: (f32, f32) = (0.11, 0.2);

    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            down: false,
            since: 1.0,
            dwell: 0.0,
            pending: None,
        }
    }

    /// Pass what the surfer `wants` through the thumb; returns what the button does.
    pub fn play(&mut self, wants: bool, dt: f32) -> bool {
        self.since += dt;
        match &mut self.pending {
            Some((state, left)) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.down = *state;
                    self.pending = None;
                    self.since = 0.0;
                    self.dwell = self.rng.range_f32(Self::DWELL.0, Self::DWELL.1);
                }
            }
            None if wants != self.down && self.since >= self.dwell => {
                let wait = self.rng.range_f32(Self::REACTION.0, Self::REACTION.1);
                self.pending = Some((wants, wait));
            }
            None => {}
        }
        self.down
    }
}

#[derive(Clone, Debug, Default)]
pub struct Telemetry {
    pub total: u32,
    pub cards: Vec<Card>,
    pub stats: Stats,
    pub seconds: f32,
}

/// Play one whole heat with `kind` on `seed`.
pub fn run_bot_heat(kind: BotKind, seed: u64) -> Telemetry {
    const DT: f32 = 1.0 / 120.0;
    let mut sim = SurfSim::with_seed(seed);
    let mut rng = Rng::new(seed ^ 0x5EA_F0A4);
    let mut surfer = match kind {
        BotKind::Surfer(style) => Surfer::new(style),
        _ => Surfer::careful(Style::Complete),
    };
    let mut hands = Hands::new(seed ^ 0x7B0B);
    let (mut mash, mut seconds) = (false, 0.0f32);
    while sim.phase != Phase::Done && seconds < 400.0 {
        let between = matches!(sim.phase, Phase::Ready | Phase::Lineup);
        let down = match kind {
            BotKind::Human => hands.play(surfer.decide(&sim), DT),
            _ if between => surfer.decide(&sim),
            BotKind::Idle => false,
            BotKind::Holder => true,
            BotKind::Masher => {
                if rng.next_f32() < 3.0 * DT {
                    mash = !mash;
                }
                mash
            }
            BotKind::Metronome => (sim.ride.time % 2.2) < 1.0,
            BotKind::Surfer(_) => surfer.decide(&sim),
        };
        sim.set_hold(down);
        sim.step(DT);
        seconds += DT;
        sim.drain_events();
    }
    assert_eq!(
        sim.cards.len(),
        WAVES_PER_HEAT,
        "{kind:?} on seed {seed} never finished"
    );
    Telemetry {
        total: sim.total(),
        cards: sim.cards.clone(),
        stats: sim.stats,
        seconds,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::sim::{MEDAL_TENTHS, Medal, medal_for};

    const SEEDS: std::ops::RangeInclusive<u64> = 1..=24;
    const KINDS: [BotKind; 9] = [
        BotKind::Idle,
        BotKind::Holder,
        BotKind::Masher,
        BotKind::Metronome,
        BotKind::Surfer(Style::Cruise),
        BotKind::Surfer(Style::TurnsOnly),
        BotKind::Surfer(Style::AirsOnly),
        BotKind::Surfer(Style::Complete),
        BotKind::Human,
    ];

    /// Every bot's heat on every seed, played once (in parallel) and shared by the tests.
    fn survey() -> &'static Vec<Vec<Telemetry>> {
        static SURVEY: OnceLock<Vec<Vec<Telemetry>>> = OnceLock::new();
        SURVEY.get_or_init(|| {
            std::thread::scope(|scope| {
                let handles: Vec<_> = KINDS
                    .iter()
                    .map(|&kind| scope.spawn(move || SEEDS.map(|seed| run_bot_heat(kind, seed)).collect::<Vec<_>>()))
                    .collect();
                handles.into_iter().map(|h| h.join().expect("bot heat")).collect()
            })
        })
    }

    fn heats(kind: BotKind) -> &'static [Telemetry] {
        &survey()[KINDS.iter().position(|&k| k == kind).expect("surveyed")]
    }

    fn mean(kind: BotKind) -> f32 {
        let h = heats(kind);
        h.iter().map(|t| t.total as f32).sum::<f32>() / h.len() as f32
    }

    #[test]
    fn play_that_does_not_look_at_the_wave_never_medals() {
        for kind in [BotKind::Idle, BotKind::Holder, BotKind::Masher, BotKind::Metronome] {
            for (t, seed) in heats(kind).iter().zip(SEEDS) {
                assert_eq!(medal_for(t.total), Medal::None, "{kind:?} seed {seed}: {}", t.total);
            }
        }
    }

    #[test]
    fn a_safe_high_line_finishes_every_wave_and_scores_next_to_nothing() {
        for (t, seed) in heats(BotKind::Surfer(Style::Cruise)).iter().zip(SEEDS) {
            assert_eq!(t.stats.wipeouts, 0, "seed {seed}");
            assert!(t.total < MEDAL_TENTHS[0] / 2, "seed {seed}: {}", t.total);
        }
    }

    #[test]
    fn one_trick_surfing_is_beaten_by_reading_the_sections() {
        let complete = mean(BotKind::Surfer(Style::Complete));
        for style in [Style::TurnsOnly, Style::AirsOnly] {
            let one = mean(BotKind::Surfer(style));
            assert!(one < MEDAL_TENTHS[2] as f32, "{style:?} averages {one:.0}");
            assert!(complete > one + 8.0, "complete {complete:.0} vs {style:?} {one:.0}");
        }
    }

    #[test]
    fn complete_surfing_averages_gold_and_pleases_all_three_judges() {
        assert!(mean(BotKind::Surfer(Style::Complete)) >= MEDAL_TENTHS[2] as f32);
        for (t, seed) in heats(BotKind::Surfer(Style::Complete)).iter().zip(SEEDS) {
            assert!(medal_for(t.total) >= Medal::Silver, "seed {seed}: {}", t.total);
        }
        // Over the survey its best waves please every judge, not one of them three times over.
        let heats = heats(BotKind::Surfer(Style::Complete));
        for judge in 0..3 {
            let sum: f32 = heats
                .iter()
                .map(|t| t.cards.iter().max_by_key(|c| c.tenths).expect("three cards").judges[judge])
                .sum();
            let mean = sum / heats.len() as f32;
            assert!(mean > 5.0, "judge {judge} averages {mean:.1} on the best waves");
        }
    }

    #[test]
    fn slow_hands_still_medal_but_trail_the_clean_run() {
        let (human, clean) = (mean(BotKind::Human), mean(BotKind::Surfer(Style::Complete)));
        assert!(human > MEDAL_TENTHS[1] as f32, "human averages {human:.0}");
        assert!(human < clean - 5.0, "human {human:.0} vs clean {clean:.0}");
        let medals = heats(BotKind::Human)
            .iter()
            .filter(|t| medal_for(t.total) >= Medal::Bronze)
            .count();
        assert!(medals * 10 >= heats(BotKind::Human).len() * 9, "{medals} medals");
    }

    #[test]
    fn a_heat_lasts_about_two_minutes() {
        for (t, seed) in heats(BotKind::Surfer(Style::Complete)).iter().zip(SEEDS) {
            assert!((90.0..170.0).contains(&t.seconds), "seed {seed}: {:.0} s", t.seconds);
        }
    }

    #[test]
    #[ignore = "prints the scoring survey for tuning: cargo test -p yeti-surflympics -- --ignored --nocapture"]
    fn print_survey() {
        for kind in KINDS {
            let h = heats(kind);
            let totals: Vec<u32> = h.iter().map(|t| t.total).collect();
            let falls: u32 = h.iter().map(|t| t.stats.wipeouts).sum();
            let j = |i: usize| h.iter().flat_map(|t| &t.cards).map(|c| c.judges[i]).sum::<f32>() / (3 * h.len()) as f32;
            println!(
                "{:<22} mean {:>5.1} min {:>3} max {:>3} falls/heat {:.1} judges {:.1}/{:.1}/{:.1} secs {:.0}",
                format!("{kind:?}"),
                mean(kind),
                totals.iter().min().unwrap(),
                totals.iter().max().unwrap(),
                falls as f32 / h.len() as f32,
                j(0),
                j(1),
                j(2),
                h.iter().map(|t| t.seconds).sum::<f32>() / h.len() as f32,
            );
        }
    }
}
