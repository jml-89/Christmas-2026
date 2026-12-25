//! One parade: draft toys off the shelf with the claw, line them up, watch them fight a wave of
//! mice, repeat until the Mouse King falls (and then for as long as the toys can hold out).
//!
//! The whole thing is driven by one button. In the workshop the claw glides from toy to toy and
//! a tap grabs whatever it is over; then it glides along the line and a tap drops the toy in.
//! In battle the same tap rolls the drum.

use engine::sim::Rng;

use crate::battle::{Battle, BattleEvent, Roll, Side};
use crate::units::{LINE_CAP, MAX_COPIES, Mouse, MouseKind, Toy, ToyKind};

pub const START_HEARTS: u8 = 3;
pub const SHELF: usize = 5;
pub const KING_WAVE: u32 = 10;
/// Picks before the first wave, and between waves after that.
pub const FIRST_PICKS: u8 = 3;
pub const WAVE_PICKS: u8 = 2;
/// A lost wave is replayed with a bigger haul, so a line that hit a wall can be rebuilt.
pub const RETRY_PICKS: u8 = 3;
/// Taps this soon after the claw starts a new sweep are ignored (they were meant for the last screen).
pub const TAP_GUARD: f32 = 0.3;
/// Seconds the claw takes to lift a toy off the shelf / set it down on the line.
pub const GRAB_TIME: f32 = 0.55;
pub const DROP_TIME: f32 = 0.5;
pub const MARCH_TIME: f32 = 1.0;
/// A tap is ignored for this long after a wave ends so a late drum roll can't skip the result.
pub const AFTERMATH_GUARD: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub kind: ToyKind,
    /// 2 = a gilded toy that counts as two copies.
    pub copies: u8,
}

impl Offer {
    pub fn toy(self) -> Toy {
        Toy { kind: self.kind, copies: self.copies }
    }
}

/// Somewhere the claw can set a toy down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Squeeze in so the toy ends up at this slot (0 = front).
    Insert(usize),
    /// Merge into the same kind of toy standing at this slot.
    Merge(usize),
    /// The line is full: swap out the toy at this slot.
    Replace(usize),
    /// The line is full: back in the toy chest it goes.
    Discard,
}

impl Stop {
    /// Where the stop sits along the line, in slot units (inserts sit between slots).
    pub fn slot_pos(self, line_len: usize) -> f32 {
        match self {
            Stop::Insert(g) => g as f32 - 0.5,
            Stop::Merge(i) | Stop::Replace(i) => i as f32,
            Stop::Discard => line_len as f32 + 0.2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Title,
    /// The claw glides over the shelf.
    Browse,
    Grab { t: f32, shelf: usize },
    /// The claw glides over the line with a toy in its grip.
    Place,
    Drop { t: f32, stop: Stop },
    March { t: f32 },
    Battle,
    Aftermath { t: f32, won: bool },
    GameOver { t: f32 },
}

/// The claw's stop-and-go glide back and forth over `n` stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub n: usize,
    pub t: f32,
    pub dwell: f32,
    pub travel: f32,
}

impl Sweep {
    pub fn new(n: usize, dwell: f32) -> Self {
        Self { n, t: 0.0, dwell, travel: 0.17 }
    }

    fn stop_at(&self, k: usize) -> usize {
        if self.n <= 1 {
            return 0;
        }
        let cycle = 2 * (self.n - 1);
        let k = k % cycle;
        if k < self.n { k } else { cycle - k }
    }

    /// (stop it left, stop it is heading to, progress 0..1 between them).
    pub fn state(&self) -> (usize, usize, f32) {
        if self.n <= 1 {
            return (0, 0, 0.0);
        }
        let leg = self.dwell + self.travel;
        let k = (self.t / leg).floor().max(0.0);
        let within = self.t - k * leg;
        let from = self.stop_at(k as usize);
        let to = self.stop_at(k as usize + 1);
        let u = ((within - self.dwell) / self.travel).clamp(0.0, 1.0);
        (from, to, u)
    }

    /// The stop a tap would pick right now.
    pub fn index(&self) -> usize {
        let (from, to, u) = self.state();
        if u < 0.5 { from } else { to }
    }

    /// Continuous position in stop units, eased so the claw settles on each stop.
    pub fn pos(&self) -> f32 {
        let (from, to, u) = self.state();
        let e = u * u * (3.0 - 2.0 * u);
        from as f32 + (to as f32 - from as f32) * e
    }

    /// True while the claw is parked on a stop (as opposed to gliding between two).
    pub fn settled(&self) -> bool {
        self.state().2 <= 0.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaveReport {
    pub wave: u32,
    pub won: bool,
    pub points: u32,
    pub flawless: bool,
    pub perfect: u32,
    pub good: u32,
    pub drum_bonus: i32,
    pub toys_lost: u32,
    /// This win toppled the Mouse King for the first time this run.
    pub crowned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunEvent {
    DraftOpened { picks: u8 },
    /// The claw moved over a new stop.
    ClawTick,
    Grabbed { shelf: usize, offer: Offer },
    Placed { stop: Stop, toy: Toy, slot: Option<usize> },
    MarchStarted,
    BattleStarted,
    Battle(BattleEvent),
    WaveEnded(WaveReport),
    GameOver,
}

#[derive(Clone, Debug)]
pub struct Run {
    rng: Rng,
    pub wave: u32,
    pub hearts: u8,
    pub score: u32,
    pub line: Vec<Toy>,
    pub enemy: Vec<Mouse>,
    pub phase: Phase,
    pub shelf: [Option<Offer>; SHELF],
    pub picks_left: u8,
    pub sweep: Sweep,
    pub held: Option<Offer>,
    pub stops: Vec<Stop>,
    pub battle: Option<Battle>,
    pub crowned: bool,
    /// Highest wave beaten this run.
    pub cleared: u32,
    pub perfects: u32,
    pub last: Option<WaveReport>,
    pub elapsed: f32,
    last_index: usize,
    /// Seconds since the claw began its current sweep.
    sweep_age: f32,
    events: Vec<RunEvent>,
}

/// Seconds per beat: the march quickens as the parade goes on.
pub fn beat_period(wave: u32) -> f32 {
    (0.68 - 0.012 * wave.saturating_sub(1) as f32).max(0.52)
}

/// How long the claw rests on each stop.
pub fn claw_dwell(wave: u32) -> f32 {
    (0.68 - 0.015 * wave.saturating_sub(1) as f32).max(0.54)
}

/// The toys the workshop has unpacked by a given wave.
pub fn pool(wave: u32) -> &'static [ToyKind] {
    use ToyKind::*;
    match wave {
        0 | 1 => &[Soldier, Teddy, Cannon, Nutcracker],
        2 => &[Soldier, Teddy, Cannon, Nutcracker, Jack, Drummer],
        _ => &[Soldier, Teddy, Cannon, Nutcracker, Jack, Drummer, Ballerina, Angel],
    }
}

/// The mice of a wave, front first.
pub fn wave_mice(wave: u32) -> Vec<Mouse> {
    use MouseKind::*;
    let build = |tier: u8, kinds: &[MouseKind]| kinds.iter().map(|k| crate::units::Mouse::new(*k, tier)).collect::<Vec<_>>();
    match wave {
        0 | 1 => build(0, &[Mouse, Mouse, Mouse]),
        2 => build(0, &[Mouse, Pip, Pip, Pip, Mouse]),
        3 => build(1, &[Shield, Mouse, Mouse, Slinger]),
        4 => build(1, &[Shield, Shield, Pip, Pip, Slinger, Slinger]),
        5 => build(3, &[Mouse, Brute, Mouse, Slinger]),
        6 => build(5, &[Pip, Pip, Shield, Shield, Pip, Slinger, Slinger]),
        7 => build(5, &[Shield, Brute, Mouse, Mouse, Slinger, Slinger]),
        8 => build(5, &[Pip, Pip, Brute, Shield, Brute, Slinger, Slinger]),
        9 => build(7, &[Shield, Shield, Brute, Mouse, Mouse, Slinger, Slinger]),
        10 => build(8, &[King, Pip, Pip, Slinger, Slinger]),
        _ => {
            // The endless parade: the same shapes come round again, tougher every lap.
            let tier = (8 + (wave - 11) * 2 / 3).min(60) as u8;
            match (wave - 11) % 5 {
                0 => build(tier, &[Pip, Pip, Shield, Shield, Pip, Slinger, Slinger]),
                1 => build(tier, &[Shield, Brute, Mouse, Mouse, Slinger, Slinger]),
                2 => build(tier, &[Pip, Pip, Brute, Shield, Brute, Slinger, Slinger]),
                3 => build(tier, &[Shield, Shield, Brute, Mouse, Slinger, Slinger]),
                // The King comes back every fifth wave, a little grander each time.
                _ => build((8 + 2 * ((wave - 10) / 5)).min(60) as u8, &[King, Pip, Pip, Slinger, Slinger]),
            }
        }
    }
}

/// A name for the wave, shown while the player plans.
pub fn wave_title(wave: u32) -> &'static str {
    match wave {
        0 | 1 => "Scouting party",
        2 => "Pip-squeak rush",
        3 => "Thimbles and cheese",
        4 => "The pantry raid",
        5 => "The Sewer Rat",
        6 => "Nibblers in armor",
        7 => "Rat and retinue",
        8 => "Twin rats",
        9 => "The King's guard",
        10 => "THE MOUSE KING",
        w if (w - 11) % 5 == 4 => "The King returns",
        _ => "The endless parade",
    }
}

/// Every way the held toy can go down on the line, front to back.
pub fn stops_for(line: &[Toy], offer: Offer) -> Vec<Stop> {
    let mergeable = |i: usize| line[i].kind == offer.kind && line[i].copies < MAX_COPIES;
    let mut stops = Vec::new();
    if line.len() < LINE_CAP {
        for g in 0..=line.len() {
            stops.push(Stop::Insert(g));
            if g < line.len() && mergeable(g) {
                stops.push(Stop::Merge(g));
            }
        }
    } else if (0..line.len()).any(mergeable) {
        stops.extend((0..line.len()).filter(|i| mergeable(*i)).map(Stop::Merge));
    } else {
        stops.extend((0..line.len()).map(Stop::Replace));
        stops.push(Stop::Discard);
    }
    stops
}

impl Run {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0x6E75_7463_7261_636B),
            wave: 1,
            hearts: START_HEARTS,
            score: 0,
            line: Vec::new(),
            enemy: wave_mice(1),
            phase: Phase::Title,
            shelf: [None; SHELF],
            picks_left: 0,
            sweep: Sweep::new(1, claw_dwell(1)),
            held: None,
            stops: Vec::new(),
            battle: None,
            crowned: false,
            cleared: 0,
            perfects: 0,
            last: None,
            elapsed: 0.0,
            last_index: 0,
            sweep_age: 0.0,
            events: Vec::new(),
        }
    }

    pub fn drain_events(&mut self) -> Vec<RunEvent> {
        std::mem::take(&mut self.events)
    }

    /// Shelf slots that still have a toy on them, left to right.
    pub fn shelf_stops(&self) -> Vec<usize> {
        (0..SHELF).filter(|i| self.shelf[*i].is_some()).collect()
    }

    /// The shelf slot the claw would grab right now.
    pub fn selected_shelf(&self) -> Option<usize> {
        match self.phase {
            Phase::Browse => self.shelf_stops().get(self.sweep.index()).copied(),
            _ => None,
        }
    }

    /// The stop the claw would drop on right now.
    pub fn selected_stop(&self) -> Option<Stop> {
        match self.phase {
            Phase::Place => self.stops.get(self.sweep.index()).copied(),
            _ => None,
        }
    }

    fn roll_shelf(&mut self) {
        let pool = pool(self.wave);
        let gild = match self.wave {
            0..=4 => 0.0,
            5..=8 => 0.12,
            _ => 0.2,
        };
        let mut offers: Vec<Offer> = Vec::with_capacity(SHELF);
        while offers.len() < SHELF {
            let kind = pool[(self.rng.next_u64() % pool.len() as u64) as usize];
            if offers.iter().filter(|o| o.kind == kind).count() >= 2 {
                continue;
            }
            let copies = if self.rng.next_f32() < gild { 2 } else { 1 };
            offers.push(Offer { kind, copies });
        }
        // Always something to build on: one toy the player already owns and can still grow.
        let owned: Vec<ToyKind> = self.line.iter().filter(|t| t.copies < MAX_COPIES).map(|t| t.kind).collect();
        if !owned.is_empty() && !offers.iter().any(|o| owned.contains(&o.kind)) {
            let kind = owned[(self.rng.next_u64() % owned.len() as u64) as usize];
            let slot = (self.rng.next_u64() % SHELF as u64) as usize;
            offers[slot] = Offer { kind, copies: 1 };
        }
        for (slot, offer) in offers.into_iter().enumerate() {
            self.shelf[slot] = Some(offer);
        }
    }

    fn open_draft(&mut self, picks: u8) {
        self.roll_shelf();
        self.picks_left = picks;
        self.held = None;
        self.stops.clear();
        self.battle = None;
        self.browse();
        self.events.push(RunEvent::DraftOpened { picks });
    }

    fn browse(&mut self) {
        self.phase = Phase::Browse;
        self.sweep = Sweep::new(self.shelf_stops().len(), claw_dwell(self.wave));
        self.last_index = 0;
        self.sweep_age = 0.0;
    }

    /// Grab the toy in a shelf slot (the tap does this with whatever the claw is over).
    pub fn grab(&mut self, shelf: usize) -> bool {
        if self.phase != Phase::Browse || self.picks_left == 0 {
            return false;
        }
        let Some(offer) = self.shelf.get(shelf).copied().flatten() else { return false };
        self.shelf[shelf] = None;
        self.held = Some(offer);
        self.picks_left -= 1;
        self.phase = Phase::Grab { t: 0.0, shelf };
        self.events.push(RunEvent::Grabbed { shelf, offer });
        true
    }

    /// Set the held toy down on one of the current stops.
    pub fn place(&mut self, stop_idx: usize) -> bool {
        if self.phase != Phase::Place {
            return false;
        }
        let (Some(stop), Some(offer)) = (self.stops.get(stop_idx).copied(), self.held) else { return false };
        let (toy, slot) = match stop {
            Stop::Insert(g) => {
                self.line.insert(g, offer.toy());
                (offer.toy(), Some(g))
            }
            Stop::Merge(i) => {
                self.line[i].copies = (self.line[i].copies + offer.copies).min(MAX_COPIES);
                (self.line[i], Some(i))
            }
            Stop::Replace(i) => {
                self.line[i] = offer.toy();
                (offer.toy(), Some(i))
            }
            Stop::Discard => {
                self.score += 20;
                (offer.toy(), None)
            }
        };
        self.held = None;
        self.stops.clear();
        self.phase = Phase::Drop { t: 0.0, stop };
        self.events.push(RunEvent::Placed { stop, toy, slot });
        true
    }

    /// The one button. `ahead` is how far past the last `step` the press really happened.
    pub fn tap(&mut self, ahead: f32) -> Option<Roll> {
        match self.phase {
            Phase::Title => {
                self.open_draft(FIRST_PICKS);
            }
            Phase::Browse if self.sweep_age >= TAP_GUARD => {
                if let Some(shelf) = self.selected_shelf() {
                    self.grab(shelf);
                }
            }
            Phase::Place if self.sweep_age >= TAP_GUARD => {
                self.place(self.sweep.index());
            }
            Phase::Battle => {
                let roll = self.battle.as_mut().map(|b| b.tap(ahead));
                self.pump_battle();
                return roll;
            }
            Phase::Aftermath { t, .. } if t >= AFTERMATH_GUARD => self.leave_aftermath(),
            _ => {}
        }
        None
    }

    fn pump_battle(&mut self) {
        let Some(battle) = &mut self.battle else { return };
        for ev in battle.drain_events() {
            self.events.push(RunEvent::Battle(ev));
        }
    }

    fn finish_battle(&mut self, won: bool) {
        let Some(battle) = &self.battle else { return };
        let stats = battle.stats;
        let flawless = won && battle.toys_lost == 0;
        let crowned = won && self.wave == KING_WAVE && !self.crowned;
        let mut points = stats.perfect * 10 + stats.good * 5;
        if won {
            points += 100 * self.wave + if flawless { 50 } else { 0 };
            self.cleared = self.cleared.max(self.wave);
        }
        if crowned {
            points += 500 + 250 * self.hearts as u32;
            self.crowned = true;
        }
        if !won {
            self.hearts = self.hearts.saturating_sub(1);
        }
        self.score += points;
        self.perfects += stats.perfect;
        let report = WaveReport {
            wave: self.wave,
            won,
            points,
            flawless,
            perfect: stats.perfect,
            good: stats.good,
            drum_bonus: stats.bonus,
            toys_lost: battle.toys_lost,
            crowned,
        };
        self.last = Some(report);
        self.phase = Phase::Aftermath { t: 0.0, won };
        self.events.push(RunEvent::WaveEnded(report));
    }

    fn leave_aftermath(&mut self) {
        let Phase::Aftermath { won, .. } = self.phase else { return };
        if won {
            self.wave += 1;
            self.enemy = wave_mice(self.wave);
        } else if self.hearts == 0 {
            self.phase = Phase::GameOver { t: 0.0 };
            self.events.push(RunEvent::GameOver);
            return;
        }
        self.open_draft(if won { WAVE_PICKS } else { RETRY_PICKS });
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        match &mut self.phase {
            Phase::Title => {}
            Phase::Browse | Phase::Place => {
                // The claw waits on its first stop until taps count.
                if self.sweep_age >= TAP_GUARD {
                    self.sweep.t += dt;
                }
                self.sweep_age += dt;
                let idx = self.sweep.index();
                if idx != self.last_index {
                    self.last_index = idx;
                    self.events.push(RunEvent::ClawTick);
                }
            }
            Phase::Grab { t, .. } => {
                *t += dt;
                if *t >= GRAB_TIME {
                    if let Some(offer) = self.held {
                        self.stops = stops_for(&self.line, offer);
                        self.phase = Phase::Place;
                        self.sweep = Sweep::new(self.stops.len(), claw_dwell(self.wave));
                        // Start the claw over the back of the line, where a new toy is safest.
                        if self.sweep.n > 1 {
                            self.sweep.t = (self.sweep.n - 1) as f32 * (self.sweep.dwell + self.sweep.travel);
                        }
                        self.last_index = self.sweep.index();
                        self.sweep_age = 0.0;
                    }
                }
            }
            Phase::Drop { t, .. } => {
                *t += dt;
                if *t >= DROP_TIME {
                    if self.picks_left > 0 && !self.shelf_stops().is_empty() {
                        self.browse();
                    } else {
                        self.shelf = [None; SHELF];
                        self.phase = Phase::March { t: 0.0 };
                        self.events.push(RunEvent::MarchStarted);
                    }
                }
            }
            Phase::March { t } => {
                *t += dt;
                if *t >= MARCH_TIME {
                    self.battle = Some(Battle::new(&self.line, &self.enemy, beat_period(self.wave)));
                    self.phase = Phase::Battle;
                    self.events.push(RunEvent::BattleStarted);
                }
            }
            Phase::Battle => {
                if let Some(battle) = &mut self.battle {
                    battle.step(dt);
                }
                self.pump_battle();
                if let Some(won) = self.battle.as_ref().and_then(|b| b.outcome) {
                    self.finish_battle(won);
                }
            }
            Phase::Aftermath { t, won } => {
                *t += dt;
                // Wins roll on by themselves; a loss or the coronation waits to be read.
                let auto = if *won && !self.last.map(|r| r.crowned).unwrap_or(false) { 4.0 } else { 9.0 };
                if *t >= auto {
                    self.leave_aftermath();
                }
            }
            Phase::GameOver { t } => *t += dt,
        }
    }

    /// Toys still standing: the battle's survivors mid-fight, otherwise the whole line.
    pub fn toys_standing(&self) -> usize {
        match (&self.battle, self.phase) {
            (Some(b), Phase::Battle | Phase::Aftermath { .. }) => b.line(Side::Toys).len(),
            _ => self.line.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(run: &mut Run) {
        for _ in 0..400 {
            let waiting = match run.phase {
                Phase::Browse | Phase::Place => run.sweep_age >= TAP_GUARD,
                Phase::Battle | Phase::Title | Phase::GameOver { .. } => true,
                _ => false,
            };
            if waiting {
                return;
            }
            run.step(0.05);
        }
        panic!("run never settled: {:?}", run.phase);
    }

    #[test]
    fn sweep_ping_pongs_and_rests_on_every_stop() {
        let mut s = Sweep::new(4, 0.5);
        let mut seen = Vec::new();
        for _ in 0..600 {
            let i = s.index();
            if seen.last() != Some(&i) {
                seen.push(i);
            }
            assert!(s.pos() >= 0.0 && s.pos() <= 3.0);
            s.t += 0.01;
        }
        assert_eq!(&seen[..9], &[0, 1, 2, 3, 2, 1, 0, 1, 2]);
        let lone = Sweep { t: 12.3, ..Sweep::new(1, 0.5) };
        assert_eq!((lone.index(), lone.pos()), (0, 0.0));
    }

    #[test]
    fn the_first_draft_fills_three_slots() {
        let mut run = Run::new(7);
        assert_eq!(run.phase, Phase::Title);
        run.tap(0.0);
        assert_eq!(run.phase, Phase::Browse);
        assert_eq!(run.shelf_stops().len(), SHELF);
        for pick in 0..3 {
            settle(&mut run);
            assert_eq!(run.phase, Phase::Browse, "pick {pick}");
            run.tap(0.0);
            settle(&mut run);
            assert_eq!(run.phase, Phase::Place);
            assert!(run.held.is_some());
            run.tap(0.0);
        }
        settle(&mut run);
        assert_eq!(run.phase, Phase::Battle);
        let copies: u32 = run.line.iter().map(|t| t.copies as u32).sum();
        assert_eq!(copies, 3);
        assert_eq!(run.shelf_stops().len(), 0);
    }

    #[test]
    fn taps_during_claw_animations_are_ignored() {
        let mut run = Run::new(3);
        run.tap(0.0);
        // A double tap on the title must not also grab the first toy on the shelf.
        run.tap(0.0);
        assert_eq!((run.phase, run.picks_left), (Phase::Browse, FIRST_PICKS));
        settle(&mut run);
        run.tap(0.0);
        assert!(matches!(run.phase, Phase::Grab { .. }));
        let picks = run.picks_left;
        run.tap(0.0);
        run.tap(0.0);
        assert!(matches!(run.phase, Phase::Grab { .. }));
        assert_eq!(run.picks_left, picks);
    }

    #[test]
    fn the_claw_waits_on_its_first_stop_until_taps_count() {
        let mut run = Run::new(3);
        run.tap(0.0);
        let first = run.sweep.index();
        let mut t = 0.0;
        while t < TAP_GUARD {
            assert_eq!(run.sweep.index(), first);
            run.step(0.01);
            t += 0.01;
        }
        // A full dwell is still to come once the guard lifts.
        for _ in 0..((claw_dwell(1) - 0.05) / 0.01) as u32 {
            run.step(0.01);
        }
        assert_eq!(run.sweep.index(), first);
        assert!(run.sweep.settled());
    }

    #[test]
    fn a_full_line_swaps_or_sends_toys_back_to_the_chest() {
        let mut run = Run::new(3);
        run.line = [ToyKind::Teddy, ToyKind::Soldier, ToyKind::Soldier, ToyKind::Cannon, ToyKind::Angel].map(Toy::new).to_vec();
        run.phase = Phase::Place;
        run.held = Some(Offer { kind: ToyKind::Jack, copies: 1 });
        run.stops = stops_for(&run.line, run.held.unwrap());
        let chest = run.stops.iter().position(|s| *s == Stop::Discard).unwrap();
        assert!(run.place(chest));
        assert_eq!((run.score, run.line.len()), (20, LINE_CAP));
        run.phase = Phase::Place;
        run.held = Some(Offer { kind: ToyKind::Jack, copies: 2 });
        run.stops = stops_for(&run.line, run.held.unwrap());
        let swap = run.stops.iter().position(|s| *s == Stop::Replace(4)).unwrap();
        assert!(run.place(swap));
        assert_eq!(run.line[4], Toy { kind: ToyKind::Jack, copies: 2 });
    }

    #[test]
    fn stops_offer_gaps_merges_and_swaps() {
        let soldier = Offer { kind: ToyKind::Soldier, copies: 1 };
        assert_eq!(stops_for(&[], soldier), vec![Stop::Insert(0)]);
        let line = [Toy::new(ToyKind::Teddy), Toy::new(ToyKind::Soldier)];
        assert_eq!(
            stops_for(&line, soldier),
            vec![Stop::Insert(0), Stop::Insert(1), Stop::Merge(1), Stop::Insert(2)]
        );
        let full = [Toy::new(ToyKind::Teddy); LINE_CAP];
        let stops = stops_for(&full, soldier);
        assert_eq!(stops.len(), LINE_CAP + 1);
        assert_eq!(stops[LINE_CAP], Stop::Discard);
        let teddy = Offer { kind: ToyKind::Teddy, copies: 1 };
        assert!(stops_for(&full, teddy).iter().all(|s| matches!(s, Stop::Merge(_))));
        let maxed = [Toy { kind: ToyKind::Teddy, copies: MAX_COPIES }; LINE_CAP];
        assert!(stops_for(&maxed, teddy).contains(&Stop::Discard));
        // Stops always run front to back so the claw can sweep along the line.
        let pos: Vec<f32> = stops_for(&line, soldier).iter().map(|s| s.slot_pos(line.len())).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn merging_grows_a_toy_and_caps() {
        let mut run = Run::new(1);
        run.line = vec![Toy { kind: ToyKind::Cannon, copies: MAX_COPIES - 1 }];
        run.phase = Phase::Place;
        run.held = Some(Offer { kind: ToyKind::Cannon, copies: 2 });
        run.stops = stops_for(&run.line, run.held.unwrap());
        let idx = run.stops.iter().position(|s| matches!(s, Stop::Merge(_))).unwrap();
        assert!(run.place(idx));
        assert_eq!(run.line, vec![Toy { kind: ToyKind::Cannon, copies: MAX_COPIES }]);
    }

    #[test]
    fn shelves_always_have_something_to_build_on() {
        for seed in 1..200 {
            let mut run = Run::new(seed);
            run.wave = 1 + (seed % 12) as u32;
            run.line = vec![Toy::new(ToyKind::Angel), Toy::new(ToyKind::Drummer)];
            run.roll_shelf();
            let offers: Vec<Offer> = run.shelf.iter().flatten().copied().collect();
            assert_eq!(offers.len(), SHELF);
            if run.wave >= 3 {
                assert!(offers.iter().any(|o| matches!(o.kind, ToyKind::Angel | ToyKind::Drummer)));
            }
            for kind in ToyKind::ALL {
                assert!(offers.iter().filter(|o| o.kind == kind).count() <= 3);
            }
            assert!(offers.iter().any(|o| o.toy().atk() > 0), "a shelf with nothing that fights");
            assert!(offers.iter().all(|o| pool(run.wave).contains(&o.kind) || run.line.iter().any(|t| t.kind == o.kind)));
        }
    }

    #[test]
    fn losing_costs_a_heart_and_replays_the_wave() {
        let mut run = Run::new(5);
        run.line = vec![Toy::new(ToyKind::Drummer)];
        run.wave = 5;
        run.enemy = wave_mice(5);
        run.phase = Phase::March { t: MARCH_TIME };
        run.step(0.01);
        assert_eq!(run.phase, Phase::Battle);
        run.battle.as_mut().unwrap().play_out(|_| None);
        run.step(0.01);
        assert_eq!(run.phase, Phase::Aftermath { t: 0.0, won: false });
        assert_eq!(run.hearts, START_HEARTS - 1);
        run.tap(0.0);
        assert!(matches!(run.phase, Phase::Aftermath { .. }), "guarded against a stray drum tap");
        run.step(AFTERMATH_GUARD);
        run.tap(0.0);
        assert_eq!(run.phase, Phase::Browse);
        assert_eq!(run.wave, 5);
        assert_eq!(run.enemy, wave_mice(5));
        assert_eq!(run.line, vec![Toy::new(ToyKind::Drummer)]);
        assert_eq!(run.picks_left, RETRY_PICKS, "a lost wave is replayed with a bigger haul");
    }

    #[test]
    fn the_last_heart_ends_the_parade() {
        let mut run = Run::new(5);
        run.hearts = 1;
        run.line = vec![Toy::new(ToyKind::Drummer)];
        run.phase = Phase::March { t: MARCH_TIME };
        run.step(0.01);
        run.battle.as_mut().unwrap().play_out(|_| None);
        run.step(0.01);
        run.step(20.0);
        assert!(matches!(run.phase, Phase::GameOver { .. }));
        assert!(run.drain_events().contains(&RunEvent::GameOver));
    }

    #[test]
    fn winning_scores_and_moves_on() {
        let mut run = Run::new(5);
        run.line = vec![Toy { kind: ToyKind::Teddy, copies: 5 }, Toy { kind: ToyKind::Soldier, copies: 5 }];
        run.phase = Phase::March { t: MARCH_TIME };
        run.step(0.01);
        run.battle.as_mut().unwrap().play_out(|_| None);
        run.step(0.01);
        let report = run.last.unwrap();
        assert!(report.won && report.flawless);
        assert_eq!(report.points, 150);
        assert_eq!(run.score, 150);
        run.step(5.0);
        assert_eq!((run.wave, run.phase), (2, Phase::Browse));
        assert_eq!(run.enemy, wave_mice(2));
    }

    #[test]
    fn toppling_the_king_crowns_the_run_once() {
        let mut run = Run::new(5);
        run.wave = KING_WAVE;
        run.enemy = vec![Mouse::new(MouseKind::Pip, 0)];
        run.line = vec![Toy { kind: ToyKind::Teddy, copies: 5 }];
        run.phase = Phase::March { t: MARCH_TIME };
        run.step(0.01);
        run.battle.as_mut().unwrap().play_out(|_| None);
        run.step(0.01);
        assert!(run.crowned && run.last.unwrap().crowned);
        assert_eq!(run.last.unwrap().points, 1000 + 50 + 500 + 750);
        run.step(5.0);
        assert!(matches!(run.phase, Phase::Aftermath { .. }), "the coronation waits for a tap");
        run.tap(0.0);
        assert_eq!((run.wave, run.phase), (KING_WAVE + 1, Phase::Browse));
    }

    #[test]
    fn waves_fit_the_table_and_get_tougher() {
        let toughness = |w: u32| -> i32 { wave_mice(w).iter().map(|m| m.max_hp() * (1 + m.atk())).sum() };
        for wave in 1..60 {
            let mice = wave_mice(wave);
            assert!(!mice.is_empty() && mice.len() <= crate::battle::MOUSE_CAP);
            assert!(!wave_title(wave).is_empty());
        }
        assert!(toughness(10) > toughness(5) && toughness(5) > toughness(1));
        for wave in 11..50 {
            assert!(toughness(wave + 5) > toughness(wave), "lap after wave {wave}");
        }
        assert!(beat_period(1) > beat_period(10) && beat_period(99) >= 0.5);
        assert!(claw_dwell(1) > claw_dwell(10) && claw_dwell(99) >= 0.3);
    }

    #[test]
    fn same_seed_same_parade() {
        let play = |seed: u64| {
            let mut run = Run::new(seed);
            run.tap(0.0);
            let mut log = Vec::new();
            for _ in 0..3 {
                settle(&mut run);
                log.push(format!("{:?}", run.shelf));
                run.tap(0.0);
                settle(&mut run);
                run.tap(0.0);
            }
            log.push(format!("{:?}", run.line));
            log
        };
        assert_eq!(play(42), play(42));
        assert_ne!(play(42), play(43));
    }
}
