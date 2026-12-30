//! One parade: pick toys off the shelf and stand them in order, hand out a trinket, then watch
//! the line fight a wave of mice. Repeat until the Mouse King falls (and then for as long as
//! the toys can hold out).
//!
//! Nothing here is timed. Planning waits for the player for as long as they like; the battle
//! plays itself and the only thing a tap can do to it is hurry it along.

use engine::sim::Rng;

use crate::battle::{Battle, BattleEvent, Moment, Side};
use crate::units::{LINE_CAP, MAX_COPIES, Member, Mouse, MouseKind, Toy, ToyKind, Trinket};

pub const START_HEARTS: u8 = 3;
/// Toys on the shelf each round.
pub const SHELF: usize = 5;
/// Trinkets on offer each round.
pub const GIFTS: usize = 3;
pub const KING_WAVE: u32 = 10;
/// Toy picks before the first wave, and between waves after that.
pub const FIRST_PICKS: u8 = 3;
pub const WAVE_PICKS: u8 = 2;
/// A lost wave is replayed with a bigger haul, so a line that hit a wall can be rebuilt.
pub const RETRY_PICKS: u8 = 3;
pub const MARCH_TIME: f32 = 1.1;
/// A tap is ignored for this long after a wave ends so a stray one can't skip the result.
pub const AFTERMATH_GUARD: f32 = 0.8;
/// How much quicker the battle plays when hurried.
pub const FAST: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub kind: ToyKind,
    /// 2 = a gilded toy that counts as two copies.
    pub copies: u8,
}

impl Offer {
    pub fn toy(self) -> Toy {
        Toy {
            kind: self.kind,
            copies: self.copies,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Title,
    /// Phase one: toys from the shelf onto the line, and the line into order.
    Recruit,
    /// Phase two: a trinket for one of the toys.
    Equip,
    March {
        t: f32,
    },
    Battle,
    Aftermath {
        t: f32,
        won: bool,
    },
    GameOver {
        t: f32,
    },
}

/// What the player currently has picked up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// A toy (while recruiting) or a trinket (while equipping) on the shelf.
    Shelf(usize),
    /// A toy standing on the line.
    Slot(usize),
}

/// What tapping a line slot would do right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAction {
    /// Nothing to do here.
    None,
    /// Pick this toy up.
    Select,
    /// Put the picked toy down again.
    Deselect,
    /// Set the shelf toy down in this empty slot.
    Place,
    /// Set it down here; the toys already here shuffle along to make room.
    Squeeze,
    /// Merge the shelf toy into the same kind of toy standing here.
    Merge,
    /// The line is full: the toy standing here goes back in the chest.
    Replace,
    /// Swap two slots of the line (either may be empty).
    Swap,
    /// Hand the picked trinket to the toy standing here.
    Give,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaveReport {
    pub wave: u32,
    pub won: bool,
    pub points: u32,
    pub flawless: bool,
    pub toys_lost: u32,
    pub clashes: u32,
    /// This win toppled the Mouse King for the first time this run.
    pub crowned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunEvent {
    DraftOpened {
        picks: u8,
    },
    EquipOpened,
    Picked(Pick),
    PutBack,
    /// A shelf toy went onto the line at `slot`.
    Placed {
        slot: usize,
        action: SlotAction,
        toy: Toy,
    },
    Swapped {
        a: usize,
        b: usize,
    },
    Equipped {
        slot: usize,
        trinket: Trinket,
    },
    /// A tap that could not do anything.
    Refused,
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
    /// The line, front first. Gaps are allowed while planning and close up on the march.
    pub line: [Option<Member>; LINE_CAP],
    pub enemy: Vec<Mouse>,
    pub phase: Phase,
    pub shelf: [Option<Offer>; SHELF],
    pub gifts: [Option<Trinket>; GIFTS],
    pub picks_left: u8,
    pub gift_picks_left: u8,
    pub picked: Option<Pick>,
    pub battle: Option<Battle>,
    /// The battle is being hurried along.
    pub fast: bool,
    /// Seconds until the battle's next moment.
    wait: f32,
    pub crowned: bool,
    /// Highest wave beaten this run.
    pub cleared: u32,
    pub last: Option<WaveReport>,
    pub elapsed: f32,
    events: Vec<RunEvent>,
}

/// The toys the workshop has unpacked by a given wave.
pub fn pool(wave: u32) -> &'static [ToyKind] {
    use ToyKind::*;
    match wave {
        0 | 1 => &[Soldier, Teddy, Cannon, Nutcracker, Jack, Doll],
        2 => &[Soldier, Teddy, Cannon, Nutcracker, Jack, Doll, Drummer, Robot, Angel],
        _ => &ToyKind::ALL,
    }
}

/// The trinkets Santa's sack has in it by a given wave.
pub fn gift_pool(wave: u32) -> &'static [Trinket] {
    use Trinket::*;
    match wave {
        0..=2 => &[Sword, Thimble, Cracker, Bubble, Cookie],
        3 => &[Sword, Thimble, Cracker, Bubble, Cookie, Tinsel, Cocoa],
        _ => &Trinket::ALL,
    }
}

/// The mice of a wave, front first.
pub fn wave_mice(wave: u32) -> Vec<Mouse> {
    use MouseKind::*;
    let build = |tier: u8, kinds: &[MouseKind]| {
        kinds
            .iter()
            .map(|k| crate::units::Mouse::new(*k, tier))
            .collect::<Vec<_>>()
    };
    match wave {
        0 | 1 => build(0, &[Mouse, Mouse]),
        2 => build(0, &[Mouse, Pip, Pip, Mouse]),
        3 => build(1, &[Shield, Mouse, Slinger]),
        4 => build(2, &[Pip, Bomber, Shield, Mouse, Slinger]),
        5 => build(3, &[Mouse, Brute, Slinger]),
        6 => build(4, &[Pip, Pip, Shield, Bomber, Shield, Slinger]),
        7 => build(7, &[Shield, Brute, Slinger, Mouse, Bomber]),
        8 => build(7, &[Pip, Bomber, Brute, Slinger, Shield, Brute]),
        9 => build(9, &[Shield, Shield, Slinger, Brute, Bomber, Mouse, Slinger]),
        10 => {
            // The King himself is no tougher than his guard: his sweep and his whistle are.
            let mut wave = build(7, &[King, Slinger, Pip, Bomber, Shield]);
            wave[0].tier = 5;
            wave
        }
        _ => {
            // The endless parade: the same shapes come round again, tougher every lap, each
            // lap climbing toward the King's next return. The shapes are not equally nasty at
            // the same tier (twin rats bite far harder than a Pip-squeak screen), so each has
            // its own starting tier and its own climb, tuned so the odds fall steadily.
            let (lap, step) = ((wave - 11) / 5, (wave - 11) % 5);
            // (The lap-squared term is what finally ends the parade: every lap climbs a
            // little more steeply than the one before.)
            let tier = |base: u32, climb_x2: u32| (base + (lap * climb_x2).div_ceil(2) + lap * lap / 3).min(80) as u8;
            match step {
                0 => build(tier(13, 6), &[Pip, Pip, Shield, Bomber, Brute, Slinger, Slinger]),
                1 => build(tier(13, 4), &[Shield, Brute, Slinger, Mouse, Bomber, Mouse]),
                2 => build(tier(12, 3), &[Pip, Bomber, Brute, Slinger, Shield, Brute]),
                3 => build(tier(14, 4), &[Shield, Shield, Slinger, Brute, Bomber, Mouse, Slinger]),
                // The King comes back every fifth wave, a little grander each time.
                _ => {
                    let guard = tier(10, 2);
                    let mut wave = build(guard, &[King, Slinger, Brute, Bomber, Shield]);
                    wave[0].tier = guard - 5;
                    wave
                }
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
        4 => "Firecrackers!",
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

impl Run {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0x6E75_7463_7261_636B),
            wave: 1,
            hearts: START_HEARTS,
            score: 0,
            line: [None; LINE_CAP],
            enemy: wave_mice(1),
            phase: Phase::Title,
            shelf: [None; SHELF],
            gifts: [None; GIFTS],
            picks_left: 0,
            gift_picks_left: 0,
            picked: None,
            battle: None,
            fast: false,
            wait: 0.0,
            crowned: false,
            cleared: 0,
            last: None,
            elapsed: 0.0,
            events: Vec::new(),
        }
    }

    pub fn drain_events(&mut self) -> Vec<RunEvent> {
        std::mem::take(&mut self.events)
    }

    /// The line in fighting order, gaps closed.
    pub fn members(&self) -> Vec<Member> {
        self.line.iter().flatten().copied().collect()
    }

    pub fn toy_count(&self) -> usize {
        self.line.iter().flatten().count()
    }

    pub fn planning(&self) -> bool {
        matches!(self.phase, Phase::Recruit | Phase::Equip)
    }

    /// Whether shelf slot `slot` has something on it right now: a toy while recruiting, a
    /// trinket while equipping. (The pointer can still be resting on a slot of the longer toy
    /// shelf when the shorter trinket shelf takes its place.)
    pub fn on_shelf(&self, slot: usize) -> bool {
        match self.phase {
            Phase::Recruit => self.shelf.get(slot).is_some_and(Option::is_some),
            Phase::Equip => self.gifts.get(slot).is_some_and(Option::is_some),
            _ => false,
        }
    }

    fn pick_from<T: Copy>(&mut self, pool: &[T]) -> T {
        pool[(self.rng.next_u64() % pool.len() as u64) as usize]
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
            let kind = self.pick_from(pool);
            if offers.iter().filter(|o| o.kind == kind).count() >= 2 {
                continue;
            }
            let copies = if self.rng.next_f32() < gild { 2 } else { 1 };
            offers.push(Offer { kind, copies });
        }
        // Always something to build on: one toy the player already owns and can still grow.
        let owned: Vec<ToyKind> = self
            .line
            .iter()
            .flatten()
            .filter(|m| m.toy.copies < MAX_COPIES)
            .map(|m| m.toy.kind)
            .collect();
        if !owned.is_empty() && !offers.iter().any(|o| owned.contains(&o.kind)) {
            let kind = self.pick_from(&owned);
            let slot = (self.rng.next_u64() % SHELF as u64) as usize;
            offers[slot] = Offer { kind, copies: 1 };
        }
        for (slot, offer) in offers.into_iter().enumerate() {
            self.shelf[slot] = Some(offer);
        }
    }

    fn roll_gifts(&mut self) {
        let pool = gift_pool(self.wave);
        let mut gifts: Vec<Trinket> = Vec::with_capacity(GIFTS);
        while gifts.len() < GIFTS {
            let t = self.pick_from(pool);
            if !gifts.contains(&t) {
                gifts.push(t);
            }
        }
        for (slot, gift) in gifts.into_iter().enumerate() {
            self.gifts[slot] = Some(gift);
        }
    }

    fn open_draft(&mut self, picks: u8) {
        self.roll_shelf();
        self.gifts = [None; GIFTS];
        self.picks_left = picks;
        self.gift_picks_left = 0;
        self.picked = None;
        self.battle = None;
        self.phase = Phase::Recruit;
        self.events.push(RunEvent::DraftOpened { picks });
    }

    // --- Planning ---------------------------------------------------------------------------

    /// Tap something on the shelf: a toy while recruiting, a trinket while equipping.
    pub fn tap_shelf(&mut self, slot: usize) -> bool {
        let there = match self.phase {
            Phase::Recruit => self.picks_left > 0 && self.shelf.get(slot).copied().flatten().is_some(),
            Phase::Equip => self.gift_picks_left > 0 && self.gifts.get(slot).copied().flatten().is_some(),
            _ => return false,
        };
        if !there {
            self.events.push(RunEvent::Refused);
            return false;
        }
        if self.picked == Some(Pick::Shelf(slot)) {
            self.picked = None;
            self.events.push(RunEvent::PutBack);
        } else {
            self.picked = Some(Pick::Shelf(slot));
            self.events.push(RunEvent::Picked(Pick::Shelf(slot)));
        }
        true
    }

    /// What a tap on line slot `slot` would do with whatever is picked up.
    pub fn slot_action(&self, slot: usize) -> SlotAction {
        if slot >= LINE_CAP {
            return SlotAction::None;
        }
        let here = self.line[slot];
        match (self.phase, self.picked) {
            (Phase::Recruit | Phase::Equip, None) => {
                if here.is_some() {
                    SlotAction::Select
                } else {
                    SlotAction::None
                }
            }
            (Phase::Recruit | Phase::Equip, Some(Pick::Slot(from))) => {
                if from == slot {
                    SlotAction::Deselect
                } else {
                    SlotAction::Swap
                }
            }
            (Phase::Recruit, Some(Pick::Shelf(s))) => {
                let Some(offer) = self.shelf[s] else {
                    return SlotAction::None;
                };
                match here {
                    None => SlotAction::Place,
                    Some(m) if m.toy.kind == offer.kind && m.toy.copies < MAX_COPIES => SlotAction::Merge,
                    Some(_) if self.toy_count() < LINE_CAP => SlotAction::Squeeze,
                    // A toy that cannot grow any more is not thrown away for a copy of itself.
                    Some(m) if m.toy.kind == offer.kind => SlotAction::None,
                    Some(_) => SlotAction::Replace,
                }
            }
            (Phase::Equip, Some(Pick::Shelf(g))) => match here {
                // Handing a toy the trinket it already carries would waste the pick.
                Some(m) if m.trinket.is_none() || m.trinket != self.gifts[g] => SlotAction::Give,
                _ => SlotAction::None,
            },
            _ => SlotAction::None,
        }
    }

    /// Tap a slot of the line.
    pub fn tap_slot(&mut self, slot: usize) -> SlotAction {
        let action = self.slot_action(slot);
        match (action, self.picked) {
            (SlotAction::Select, _) => {
                self.picked = Some(Pick::Slot(slot));
                self.events.push(RunEvent::Picked(Pick::Slot(slot)));
            }
            (SlotAction::Deselect, _) => {
                self.picked = None;
                self.events.push(RunEvent::PutBack);
            }
            (SlotAction::Swap, Some(Pick::Slot(from))) => {
                self.line.swap(from, slot);
                self.picked = None;
                self.events.push(RunEvent::Swapped { a: from, b: slot });
            }
            (
                SlotAction::Place | SlotAction::Squeeze | SlotAction::Merge | SlotAction::Replace,
                Some(Pick::Shelf(s)),
            ) => {
                let Some(offer) = self.shelf[s].take() else {
                    return SlotAction::None;
                };
                let fresh = Member {
                    toy: offer.toy(),
                    trinket: None,
                };
                match action {
                    SlotAction::Merge => {
                        if let Some(m) = &mut self.line[slot] {
                            m.toy.copies = (m.toy.copies + offer.copies).min(MAX_COPIES);
                        }
                    }
                    SlotAction::Squeeze => {
                        // Shuffle toward the nearest gap (the one behind, if two are as near).
                        let gap = (0..LINE_CAP)
                            .filter(|i| self.line[*i].is_none())
                            .min_by_key(|i| (i.abs_diff(slot), *i < slot))
                            .unwrap_or(slot);
                        if gap > slot {
                            self.line[slot..=gap].rotate_right(1);
                        } else {
                            self.line[gap..=slot].rotate_left(1);
                        }
                        self.line[slot] = Some(fresh);
                    }
                    _ => self.line[slot] = Some(fresh),
                }
                self.picks_left -= 1;
                self.picked = None;
                let toy = self.line[slot].map(|m| m.toy).unwrap_or(fresh.toy);
                self.events.push(RunEvent::Placed { slot, action, toy });
            }
            (SlotAction::Give, Some(Pick::Shelf(g))) => {
                let Some(trinket) = self.gifts[g].take() else {
                    return SlotAction::None;
                };
                if let Some(m) = &mut self.line[slot] {
                    m.trinket = Some(trinket);
                }
                self.gift_picks_left -= 1;
                self.picked = None;
                self.events.push(RunEvent::Equipped { slot, trinket });
            }
            _ => {
                self.events.push(RunEvent::Refused);
                return SlotAction::None;
            }
        }
        action
    }

    /// Whether the big button would do anything right now.
    pub fn can_go(&self) -> bool {
        match self.phase {
            Phase::Title | Phase::Battle => true,
            Phase::Recruit | Phase::Equip => self.toy_count() > 0,
            Phase::Aftermath { t, .. } => t >= AFTERMATH_GUARD,
            Phase::GameOver { .. } | Phase::March { .. } => false,
        }
    }

    /// The big button: start, move on to the next phase, hurry the battle, continue.
    pub fn go(&mut self) -> bool {
        if !self.can_go() {
            self.events.push(RunEvent::Refused);
            return false;
        }
        match self.phase {
            Phase::Title => self.open_draft(FIRST_PICKS),
            Phase::Recruit => {
                self.shelf = [None; SHELF];
                self.picks_left = 0;
                self.picked = None;
                self.roll_gifts();
                self.gift_picks_left = 1;
                self.phase = Phase::Equip;
                self.events.push(RunEvent::EquipOpened);
            }
            Phase::Equip => {
                self.gifts = [None; GIFTS];
                self.gift_picks_left = 0;
                self.picked = None;
                // Close up the gaps: the toys march in the order they stand.
                let members = self.members();
                self.line = [None; LINE_CAP];
                for (i, m) in members.into_iter().enumerate() {
                    self.line[i] = Some(m);
                }
                self.phase = Phase::March { t: 0.0 };
                self.events.push(RunEvent::MarchStarted);
            }
            Phase::Battle => self.fast = !self.fast,
            Phase::Aftermath { .. } => self.leave_aftermath(),
            _ => {}
        }
        true
    }

    // --- Battle -----------------------------------------------------------------------------

    fn pump_battle(&mut self) {
        let Some(battle) = &mut self.battle else { return };
        for ev in battle.drain_events() {
            self.events.push(RunEvent::Battle(ev));
        }
    }

    fn finish_battle(&mut self, won: bool) {
        let Some(battle) = &self.battle else { return };
        let flawless = won && battle.toys_lost == 0;
        let crowned = won && self.wave == KING_WAVE && !self.crowned;
        let mut points = 0;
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
        let report = WaveReport {
            wave: self.wave,
            won,
            points,
            flawless,
            toys_lost: battle.toys_lost,
            clashes: battle.clashes,
            crowned,
        };
        self.last = Some(report);
        self.phase = Phase::Aftermath { t: 0.0, won };
        self.events.push(RunEvent::WaveEnded(report));
    }

    fn leave_aftermath(&mut self) {
        let Phase::Aftermath { won, .. } = self.phase else {
            return;
        };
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

    /// Resolve the battle on the spot (the autopilot and the tests do not need to watch).
    pub fn skip_battle(&mut self) {
        if self.phase != Phase::Battle {
            return;
        }
        if let Some(battle) = &mut self.battle {
            let won = battle.play_out();
            self.pump_battle();
            self.finish_battle(won);
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        match &mut self.phase {
            Phase::Title | Phase::Recruit | Phase::Equip => {}
            Phase::March { t } => {
                *t += dt;
                if *t >= MARCH_TIME {
                    self.battle = Some(Battle::new(&self.members(), &self.enemy));
                    self.phase = Phase::Battle;
                    self.wait = 0.5;
                    self.events.push(RunEvent::BattleStarted);
                }
            }
            Phase::Battle => {
                self.wait -= dt * if self.fast { FAST } else { 1.0 };
                while self.wait <= 0.0 {
                    let Some(battle) = &mut self.battle else { break };
                    if let Some(won) = battle.outcome {
                        self.finish_battle(won);
                        break;
                    }
                    self.wait += match battle.advance() {
                        Some(Moment::Clash) => 0.85,
                        Some(Moment::Trick) => 0.7,
                        Some(Moment::End) | None => 0.6,
                    };
                    self.pump_battle();
                }
            }
            Phase::Aftermath { t, .. } => *t += dt,
            Phase::GameOver { t } => *t += dt,
        }
    }

    /// Toys still standing: the battle's survivors mid-fight, otherwise the whole line.
    pub fn toys_standing(&self) -> usize {
        match (&self.battle, self.phase) {
            (Some(b), Phase::Battle | Phase::Aftermath { .. }) => b.line(Side::Toys).len(),
            _ => self.toy_count(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(run: &Run) -> Vec<Option<ToyKind>> {
        run.line.iter().map(|m| m.map(|m| m.toy.kind)).collect()
    }

    fn started(seed: u64) -> Run {
        let mut run = Run::new(seed);
        assert!(run.go());
        assert_eq!(run.phase, Phase::Recruit);
        run
    }

    fn put(run: &mut Run, slot: usize, kind: ToyKind) {
        run.line[slot] = Some(Member::new(kind));
    }

    #[test]
    fn the_first_draft_offers_five_toys_and_three_picks() {
        let mut run = started(7);
        assert_eq!(run.shelf.iter().flatten().count(), SHELF);
        assert_eq!(run.picks_left, FIRST_PICKS);
        // Nothing is on a clock: any amount of waiting changes nothing.
        let before = format!("{:?}{:?}", run.shelf, run.line);
        run.step(600.0);
        assert_eq!(before, format!("{:?}{:?}", run.shelf, run.line));
        assert_eq!(run.phase, Phase::Recruit);
        for slot in 0..3 {
            assert!(run.tap_shelf(slot));
            assert_eq!(run.tap_slot(slot), SlotAction::Place);
        }
        assert_eq!((run.toy_count(), run.picks_left), (3, 0));
        // Out of picks: the shelf no longer answers.
        assert!(!run.tap_shelf(3));
        assert!(run.picked.is_none());
    }

    #[test]
    fn tapping_twice_puts_a_toy_back() {
        let mut run = started(7);
        run.tap_shelf(1);
        assert_eq!(run.picked, Some(Pick::Shelf(1)));
        run.tap_shelf(1);
        assert_eq!(run.picked, None);
        assert_eq!(run.picks_left, FIRST_PICKS);
        put(&mut run, 0, ToyKind::Teddy);
        assert_eq!(run.tap_slot(0), SlotAction::Select);
        assert_eq!(run.tap_slot(0), SlotAction::Deselect);
        assert_eq!(run.tap_slot(3), SlotAction::None, "an empty slot with nothing in hand");
    }

    #[test]
    fn toys_on_the_line_swap_freely() {
        let mut run = started(7);
        put(&mut run, 0, ToyKind::Teddy);
        put(&mut run, 1, ToyKind::Soldier);
        run.tap_slot(0);
        assert_eq!(run.tap_slot(1), SlotAction::Swap);
        assert_eq!(kinds(&run)[..2], [Some(ToyKind::Soldier), Some(ToyKind::Teddy)]);
        // Into an empty slot, too.
        run.tap_slot(1);
        assert_eq!(run.tap_slot(4), SlotAction::Swap);
        assert_eq!(
            kinds(&run),
            vec![Some(ToyKind::Soldier), None, None, None, Some(ToyKind::Teddy)]
        );
        assert_eq!(run.picks_left, FIRST_PICKS, "reordering is free");
    }

    #[test]
    fn a_shelf_toy_merges_squeezes_in_or_replaces() {
        let mut run = started(7);
        put(&mut run, 0, ToyKind::Teddy);
        put(&mut run, 1, ToyKind::Soldier);
        run.shelf[0] = Some(Offer {
            kind: ToyKind::Soldier,
            copies: 1,
        });
        run.shelf[1] = Some(Offer {
            kind: ToyKind::Jack,
            copies: 1,
        });
        run.shelf[2] = Some(Offer {
            kind: ToyKind::Angel,
            copies: 2,
        });
        run.picks_left = 3;
        // Same kind: merge.
        run.tap_shelf(0);
        assert_eq!(run.tap_slot(1), SlotAction::Merge);
        assert_eq!(run.line[1].unwrap().toy.copies, 2);
        // Different kind with room on the line: everyone shuffles back one.
        run.tap_shelf(1);
        assert_eq!(run.tap_slot(0), SlotAction::Squeeze);
        assert_eq!(
            kinds(&run)[..3],
            [Some(ToyKind::Jack), Some(ToyKind::Teddy), Some(ToyKind::Soldier)]
        );
        // A full line: the toy standing there makes way.
        put(&mut run, 3, ToyKind::Cannon);
        put(&mut run, 4, ToyKind::Cannon);
        run.tap_shelf(2);
        assert_eq!(run.slot_action(1), SlotAction::Replace);
        run.tap_slot(1);
        assert_eq!(
            run.line[1].unwrap().toy,
            Toy {
                kind: ToyKind::Angel,
                copies: 2
            }
        );
        assert_eq!(run.picks_left, 0);
        assert_eq!(run.shelf.iter().flatten().count(), SHELF - 3);
    }

    #[test]
    fn squeezing_shuffles_toward_the_nearest_gap() {
        let mut run = started(7);
        for (slot, kind) in [
            (1, ToyKind::Teddy),
            (2, ToyKind::Soldier),
            (3, ToyKind::Cannon),
            (4, ToyKind::Angel),
        ] {
            put(&mut run, slot, kind);
        }
        run.shelf[0] = Some(Offer {
            kind: ToyKind::Jack,
            copies: 1,
        });
        run.tap_shelf(0);
        assert_eq!(run.tap_slot(2), SlotAction::Squeeze);
        assert_eq!(
            kinds(&run),
            vec![
                Some(ToyKind::Teddy),
                Some(ToyKind::Soldier),
                Some(ToyKind::Jack),
                Some(ToyKind::Cannon),
                Some(ToyKind::Angel)
            ]
        );
    }

    #[test]
    fn merging_caps_and_keeps_the_trinket() {
        let mut run = started(1);
        run.line[2] = Some(Member::with(ToyKind::Cannon, MAX_COPIES - 1, Some(Trinket::Key)));
        run.shelf[0] = Some(Offer {
            kind: ToyKind::Cannon,
            copies: 2,
        });
        run.tap_shelf(0);
        assert_eq!(run.tap_slot(2), SlotAction::Merge);
        assert_eq!(
            run.line[2],
            Some(Member::with(ToyKind::Cannon, MAX_COPIES, Some(Trinket::Key)))
        );
        // Gilded and full: no more merging, it would squeeze in beside it instead.
        run.shelf[1] = Some(Offer {
            kind: ToyKind::Cannon,
            copies: 1,
        });
        run.tap_shelf(1);
        assert_eq!(run.slot_action(2), SlotAction::Squeeze);
    }

    #[test]
    fn phase_two_hands_out_one_trinket() {
        let mut run = started(3);
        assert!(!run.can_go(), "nobody to send to battle yet");
        put(&mut run, 0, ToyKind::Teddy);
        put(&mut run, 3, ToyKind::Soldier);
        assert!(run.go());
        assert_eq!(run.phase, Phase::Equip);
        assert_eq!(run.gifts.iter().flatten().count(), GIFTS);
        assert_eq!(run.shelf.iter().flatten().count(), 0);
        let gift = run.gifts[1].unwrap();
        assert!(run.tap_shelf(1));
        assert_eq!(run.slot_action(2), SlotAction::None, "nobody standing there");
        assert_eq!(run.tap_slot(3), SlotAction::Give);
        assert_eq!(run.line[3].unwrap().trinket, Some(gift));
        assert!(!run.tap_shelf(0), "one trinket a round");
        // The line can still be reordered while equipping, and the trinket travels with its toy.
        run.tap_slot(3);
        assert_eq!(run.tap_slot(1), SlotAction::Swap);
        assert_eq!(run.line[1].unwrap().trinket, Some(gift));
        // A newer trinket replaces the old one.
        run.gift_picks_left = 1;
        let other = run.gifts.iter().flatten().copied().next().unwrap();
        let at = run.gifts.iter().position(|g| *g == Some(other)).unwrap();
        run.tap_shelf(at);
        run.tap_slot(1);
        assert_eq!(run.line[1].unwrap().trinket, Some(other));
    }

    #[test]
    fn a_pointer_left_on_the_toy_shelf_finds_nothing_on_the_shorter_trinket_shelf() {
        let mut run = started(3);
        assert!((0..SHELF).all(|slot| run.on_shelf(slot)));
        put(&mut run, 0, ToyKind::Teddy);
        assert!(run.go());
        assert_eq!(run.phase, Phase::Equip);
        // The same spots are asked about again the moment the trinkets come out.
        let there: Vec<bool> = (0..SHELF + 1).map(|slot| run.on_shelf(slot)).collect();
        assert_eq!(there, [true, true, true, false, false, false]);
        run.gifts[1] = None;
        assert!(!run.on_shelf(1));
        assert!(run.go());
        assert!(!run.on_shelf(0), "nothing is on offer on the march");
    }

    #[test]
    fn the_line_closes_up_on_the_march_and_the_battle_plays_itself() {
        let mut run = started(3);
        run.line[1] = Some(Member::with(ToyKind::Teddy, 5, None));
        run.line[4] = Some(Member::with(ToyKind::Soldier, 5, None));
        run.go();
        run.go();
        assert!(matches!(run.phase, Phase::March { .. }));
        assert_eq!(
            kinds(&run),
            vec![Some(ToyKind::Teddy), Some(ToyKind::Soldier), None, None, None]
        );
        let mut seconds = 0.0;
        while !matches!(run.phase, Phase::Aftermath { .. }) {
            run.step(0.05);
            seconds += 0.05;
            assert!(seconds < 120.0, "the battle never finished on its own");
        }
        assert!(seconds > 3.0, "a battle takes long enough to watch");
        let report = run.last.unwrap();
        assert!(report.won && report.flawless);
        assert_eq!((report.points, run.score), (150, 150));
        let evs = run.drain_events();
        assert!(
            evs.iter()
                .any(|e| matches!(e, RunEvent::Battle(BattleEvent::Clash { .. })))
        );
        assert!(
            evs.iter()
                .any(|e| matches!(e, RunEvent::Battle(BattleEvent::Ended { won: true })))
        );
    }

    #[test]
    fn a_tap_in_battle_only_hurries_it_along() {
        let time = |hurry: bool| {
            let mut run = started(3);
            run.line[0] = Some(Member::with(ToyKind::Teddy, 3, None));
            run.line[1] = Some(Member::with(ToyKind::Soldier, 3, None));
            run.go();
            run.go();
            let mut seconds = 0.0;
            while !matches!(run.phase, Phase::Aftermath { .. }) {
                if hurry && run.phase == Phase::Battle && !run.fast {
                    run.go();
                }
                run.step(0.01);
                seconds += 0.01;
            }
            (
                seconds,
                run.last.unwrap(),
                run.battle
                    .as_ref()
                    .unwrap()
                    .toys
                    .iter()
                    .map(|u| u.hp)
                    .collect::<Vec<_>>(),
            )
        };
        let (slow, report, hp) = time(false);
        let (quick, report2, hp2) = time(true);
        assert!(quick < slow * 0.6, "{quick} vs {slow}");
        assert_eq!((report, hp), (report2, hp2), "hurrying must not change the result");
    }

    #[test]
    fn losing_costs_a_heart_and_replays_the_wave_with_a_bigger_haul() {
        let mut run = started(5);
        put(&mut run, 0, ToyKind::Drummer);
        run.wave = 5;
        run.enemy = wave_mice(5);
        run.go();
        run.go();
        run.step(MARCH_TIME);
        assert_eq!(run.phase, Phase::Battle);
        run.skip_battle();
        assert_eq!(run.phase, Phase::Aftermath { t: 0.0, won: false });
        assert_eq!(run.hearts, START_HEARTS - 1);
        assert!(!run.go(), "guarded against a stray tap");
        run.step(AFTERMATH_GUARD);
        assert!(run.go());
        assert_eq!((run.phase, run.wave), (Phase::Recruit, 5));
        assert_eq!(run.enemy, wave_mice(5));
        assert_eq!(
            kinds(&run)[0],
            Some(ToyKind::Drummer),
            "the line survives a lost battle"
        );
        assert_eq!(run.picks_left, RETRY_PICKS);
    }

    #[test]
    fn the_last_heart_ends_the_parade() {
        let mut run = started(5);
        run.hearts = 1;
        run.wave = 9;
        run.enemy = wave_mice(9);
        put(&mut run, 0, ToyKind::Drummer);
        run.go();
        run.go();
        run.step(MARCH_TIME);
        run.skip_battle();
        run.step(AFTERMATH_GUARD);
        run.go();
        assert!(matches!(run.phase, Phase::GameOver { .. }));
        assert!(run.drain_events().contains(&RunEvent::GameOver));
    }

    #[test]
    fn toppling_the_king_crowns_the_run_once() {
        let mut run = started(5);
        run.wave = KING_WAVE;
        run.enemy = vec![Mouse::new(MouseKind::Pip, 0)];
        run.line[0] = Some(Member::with(ToyKind::Teddy, 5, None));
        run.go();
        run.go();
        run.step(MARCH_TIME);
        run.skip_battle();
        assert!(run.crowned && run.last.unwrap().crowned);
        assert_eq!(run.last.unwrap().points, 1000 + 50 + 500 + 750);
        run.step(AFTERMATH_GUARD);
        run.go();
        assert_eq!(
            (run.wave, run.phase, run.picks_left),
            (KING_WAVE + 1, Phase::Recruit, WAVE_PICKS)
        );
    }

    #[test]
    fn shelves_always_have_something_to_build_on() {
        for seed in 1..200 {
            let mut run = Run::new(seed);
            run.wave = 1 + (seed % 12) as u32;
            put(&mut run, 1, ToyKind::Angel);
            put(&mut run, 3, ToyKind::Horse);
            run.roll_shelf();
            run.roll_gifts();
            let offers: Vec<Offer> = run.shelf.iter().flatten().copied().collect();
            assert_eq!(offers.len(), SHELF);
            assert!(offers.iter().any(|o| matches!(o.kind, ToyKind::Angel | ToyKind::Horse)));
            for kind in ToyKind::ALL {
                assert!(offers.iter().filter(|o| o.kind == kind).count() <= 3);
            }
            assert!(offers.iter().all(|o| o.kind != ToyKind::Gingerbread));
            let gifts: Vec<Trinket> = run.gifts.iter().flatten().copied().collect();
            assert_eq!(gifts.len(), GIFTS);
            assert!(gifts[0] != gifts[1] && gifts[1] != gifts[2] && gifts[0] != gifts[2]);
            assert!(gifts.iter().all(|g| gift_pool(run.wave).contains(g)));
        }
    }

    #[test]
    fn waves_fit_the_table_and_get_tougher() {
        let toughness = |w: u32| -> i32 { wave_mice(w).iter().map(|m| m.max_hp() * (1 + m.atk())).sum() };
        for wave in 1..80 {
            let mice = wave_mice(wave);
            assert!(!mice.is_empty() && mice.len() <= crate::units::MOUSE_CAP);
            assert!(!wave_title(wave).is_empty());
        }
        assert!(toughness(10) > toughness(5) && toughness(5) > toughness(1));
        for wave in 11..60 {
            assert!(toughness(wave + 5) > toughness(wave), "lap after wave {wave}");
        }
    }

    #[test]
    fn same_seed_same_parade() {
        let play = |seed: u64| {
            let mut run = started(seed);
            let mut log = vec![format!("{:?}", run.shelf)];
            for slot in 0..3 {
                run.tap_shelf(slot);
                run.tap_slot(slot);
            }
            run.go();
            log.push(format!("{:?}", run.gifts));
            log
        };
        assert_eq!(play(42), play(42));
        assert_ne!(play(42), play(43));
    }
}
