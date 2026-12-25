//! The battle: two lines of units trading blows on a marching beat.
//!
//! Everything resolves on the beat. Every unit counts beats down to its next action, all the
//! actions of one beat land together, and then the fallen topple and the lines close up.
//! The player's only input is the drum: a tap that lands on the beat doubles whatever the toys
//! do on that beat, so the trick is to save it for the beat the big hitters swing on.

use crate::units::{Mouse, MouseKind, Toy, ToyKind};

/// The drum cue sounds this long before the beat's blows land, so a slightly late tap still counts.
pub const LATE: f32 = 0.10;
/// Tap within this of the cue for a perfect roll.
pub const PERFECT: f32 = 0.055;
/// Tap up to this early for a good roll.
pub const EARLY_GOOD: f32 = 0.14;
/// Count-in beats before anyone swings.
pub const LEAD_IN: u32 = 3;
/// From this fighting beat on, the candle gutters and everybody starts taking damage.
pub const FATIGUE_BEAT: u32 = 44;
/// Beats between the King's whistles for another Pip-squeak.
pub const KING_WHISTLE: i32 = 5;
/// The mouse line never grows past this (the King stops whistling).
pub const MOUSE_CAP: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Toys,
    Mice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind {
    Toy(ToyKind),
    Mouse(MouseKind),
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub id: u32,
    pub kind: UnitKind,
    pub star: u8,
    pub hp: i32,
    pub max_hp: i32,
    pub atk: i32,
    pub armor: i32,
    pub cadence: u8,
    /// Beats until the next action. 0 = wound up and waiting for something in reach.
    pub timer: u8,
    pub reach: usize,
    /// Size of the special trick (aura, padding, heal, explosion, spin-up cap).
    pub power: i32,
    /// Ballerina spin-up so far / beats since the King last whistled.
    pub ramp: i32,
    pub stun: u8,
    pub tier: u8,
}

impl Unit {
    pub fn side(&self) -> Side {
        match self.kind {
            UnitKind::Toy(_) => Side::Toys,
            UnitKind::Mouse(_) => Side::Mice,
        }
    }

    fn is(&self, toy: ToyKind) -> bool {
        self.kind == UnitKind::Toy(toy)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Perfect,
    Good,
    Fumble,
}

impl Grade {
    pub fn mult(self) -> f32 {
        match self {
            Grade::Perfect => 2.0,
            Grade::Good => 1.5,
            Grade::Fumble => 1.0,
        }
    }
}

/// What a tap on the drum did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roll {
    /// On the beat: the toys' next blows are boosted.
    Hit(Grade),
    /// Off the beat: the drum needs a moment.
    Fumble,
    /// The drum is still ringing from the last roll.
    NotReady,
    /// During the count-in: graded for practice, costs nothing.
    Practice(Grade),
    /// Nothing to drum for.
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeStyle {
    Melee,
    Crack,
    Shell,
    Cheese,
    Sweep,
    Twirl,
    Boom,
    Candle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BattleEvent {
    /// A beat resolved. `fighting` is false during the count-in.
    Beat { index: u32, fighting: bool, boosted: Option<Grade>, toy_damage: i32 },
    Strike { attacker: Option<u32>, target: u32, damage: i32, style: StrikeStyle, boosted: bool },
    Blocked { target: u32 },
    Heal { healer: u32, target: u32, amount: i32 },
    Stunned { target: u32 },
    Died { id: u32, side: Side },
    Summoned { id: u32 },
    Rolled { roll: Roll },
    DrumReady,
    CandleLow,
    Ended { won: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrumStats {
    pub perfect: u32,
    pub good: u32,
    pub fumble: u32,
    /// Rolls that landed on a beat where no toy did anything.
    pub wasted: u32,
    /// Extra damage and healing the drum added.
    pub bonus: i32,
}

struct Hit {
    attacker: Option<u32>,
    side: Side,
    idx: usize,
    damage: i32,
    pierce: bool,
    style: StrikeStyle,
    boosted: bool,
    strip: bool,
    stun: bool,
}

/// What one unit will do when its beat comes.
#[derive(Clone, Debug, Default)]
struct Plan {
    /// (target index in the opposing line, damage before armor, pierces armor)
    hits: Vec<(usize, i32, bool)>,
    /// (target index in the own line, amount)
    heal: Option<(usize, i32)>,
    style: Option<StrikeStyle>,
    strip: bool,
    stun: bool,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.hits.is_empty() && self.heal.is_none()
    }

    fn magnitude(&self) -> i32 {
        self.hits.iter().map(|h| h.1).sum::<i32>() + self.heal.map(|h| h.1).unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
pub struct Battle {
    pub toys: Vec<Unit>,
    pub mice: Vec<Unit>,
    /// Seconds per beat.
    pub period: f32,
    /// Seconds since the last beat resolved.
    pub clock: f32,
    /// Beats resolved so far, count-in included.
    pub beat: u32,
    /// Beats until the drum can roll again.
    pub cooldown: u8,
    pending: Option<Grade>,
    pub outcome: Option<bool>,
    pub stats: DrumStats,
    pub toys_lost: u32,
    pub start_toys: usize,
    next_id: u32,
    events: Vec<BattleEvent>,
}

fn toy_unit(id: u32, toy: Toy) -> Unit {
    Unit {
        id,
        kind: UnitKind::Toy(toy.kind),
        star: toy.star(),
        hp: toy.max_hp(),
        max_hp: toy.max_hp(),
        atk: toy.atk(),
        armor: 0,
        cadence: toy.cadence(),
        timer: toy.cadence(),
        reach: toy.reach(),
        power: toy.power(),
        ramp: 0,
        stun: 0,
        tier: 0,
    }
}

fn mouse_unit(id: u32, mouse: Mouse) -> Unit {
    Unit {
        id,
        kind: UnitKind::Mouse(mouse.kind),
        star: 1,
        hp: mouse.max_hp(),
        max_hp: mouse.max_hp(),
        atk: mouse.atk(),
        armor: mouse.armor(),
        cadence: mouse.cadence(),
        // Mice swing on the off-beat so volleys read as an exchange.
        timer: mouse.cadence().saturating_sub(1).max(1),
        reach: mouse.kind.reach(),
        power: 0,
        ramp: 0,
        stun: 0,
        tier: mouse.tier,
    }
}

/// Drum rolls are this many beats apart for a given line.
pub fn drum_cooldown_for(toys: &[Toy]) -> u8 {
    if toys.iter().any(|t| t.kind == ToyKind::Drummer) { 2 } else { 3 }
}

impl Battle {
    pub fn new(toys: &[Toy], mice: &[Mouse], period: f32) -> Self {
        let mut next_id = 1;
        let mut id = || {
            next_id += 1;
            next_id - 1
        };
        let toy_units: Vec<Unit> = toys.iter().map(|t| toy_unit(id(), *t)).collect();
        let mouse_units: Vec<Unit> = mice.iter().map(|m| mouse_unit(id(), *m)).collect();
        let mut battle = Self {
            start_toys: toy_units.len(),
            toys: toy_units,
            mice: mouse_units,
            period,
            clock: 0.0,
            beat: 0,
            cooldown: 0,
            pending: None,
            outcome: None,
            stats: DrumStats::default(),
            toys_lost: 0,
            next_id,
            events: Vec::new(),
        };
        battle.check_outcome();
        battle
    }

    pub fn drain_events(&mut self) -> Vec<BattleEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn line(&self, side: Side) -> &[Unit] {
        match side {
            Side::Toys => &self.toys,
            Side::Mice => &self.mice,
        }
    }

    pub fn unit(&self, id: u32) -> Option<(Side, usize, &Unit)> {
        for side in [Side::Toys, Side::Mice] {
            if let Some((i, u)) = self.line(side).iter().enumerate().find(|(_, u)| u.id == id) {
                return Some((side, i, u));
            }
        }
        None
    }

    /// Fighting beats resolved so far (0 during the count-in).
    pub fn fight_beat(&self) -> u32 {
        self.beat.saturating_sub(LEAD_IN)
    }

    pub fn in_lead_in(&self) -> bool {
        self.beat < LEAD_IN
    }

    /// How far through the current beat we are, 0..1.
    pub fn phase(&self) -> f32 {
        (self.clock / self.period).clamp(0.0, 1.0)
    }

    /// Seconds until the drum cue of the current beat (negative once it has sounded).
    pub fn time_to_cue(&self) -> f32 {
        self.period - LATE - self.clock
    }

    /// Phase (0..1) at which the drum cue sounds.
    pub fn cue_phase(&self) -> f32 {
        1.0 - LATE / self.period
    }

    pub fn drum_ready(&self) -> bool {
        self.cooldown == 0 && self.pending.is_none() && self.outcome.is_none()
    }

    /// Beats between drum rolls: a Drummer Boy on his feet keeps the drum lively.
    pub fn drum_interval(&self) -> u8 {
        if self.toys.iter().any(|u| u.is(ToyKind::Drummer)) { 2 } else { 3 }
    }

    /// The roll already banked for the coming beat, if any.
    pub fn pending_roll(&self) -> Option<Grade> {
        self.pending
    }

    fn aura(line: &[Unit], idx: usize) -> i32 {
        let mut bonus = 0;
        if idx > 0 && line[idx - 1].is(ToyKind::Drummer) {
            bonus += line[idx - 1].power;
        }
        if idx + 1 < line.len() && line[idx + 1].is(ToyKind::Drummer) {
            bonus += line[idx + 1].power;
        }
        bonus
    }

    /// What the unit at `idx` would do right now, ignoring its timer.
    fn plan(&self, side: Side, idx: usize) -> Plan {
        let (own, foe) = match side {
            Side::Toys => (&self.toys, &self.mice),
            Side::Mice => (&self.mice, &self.toys),
        };
        let unit = &own[idx];
        let mut plan = Plan::default();
        if foe.is_empty() {
            return plan;
        }
        let in_reach = unit.reach == 0 || idx < unit.reach;
        let back = foe.len() - 1;
        match unit.kind {
            UnitKind::Toy(kind) => {
                let atk = unit.atk + Self::aura(own, idx);
                match kind {
                    ToyKind::Soldier if in_reach => {
                        // A sharpshooter: picks off whichever mouse is closest to toppling
                        // (the one furthest back if several are).
                        let weakest = (0..foe.len()).min_by_key(|i| (foe[*i].hp, std::cmp::Reverse(*i))).unwrap_or(0);
                        plan.hits.push((weakest, atk, false));
                        plan.style = Some(StrikeStyle::Melee);
                    }
                    ToyKind::Teddy | ToyKind::Jack if in_reach => {
                        plan.hits.push((0, atk, false));
                        plan.style = Some(StrikeStyle::Melee);
                    }
                    ToyKind::Nutcracker if in_reach => {
                        plan.hits.push((0, atk, true));
                        plan.style = Some(StrikeStyle::Crack);
                        plan.strip = unit.star >= 2;
                        plan.stun = unit.star >= 3;
                    }
                    ToyKind::Ballerina if in_reach => {
                        plan.hits.push((0, atk + unit.ramp, false));
                        plan.style = Some(StrikeStyle::Twirl);
                    }
                    ToyKind::Cannon => {
                        plan.hits.push((back, atk, true));
                        if back > 0 && unit.star >= 2 {
                            let splash = if unit.star >= 3 { atk } else { (atk + 1) / 2 };
                            plan.hits.push((back - 1, splash, true));
                        }
                        plan.style = Some(StrikeStyle::Shell);
                    }
                    ToyKind::Angel => {
                        let hurt = own
                            .iter()
                            .enumerate()
                            .filter(|(_, u)| u.hp < u.max_hp)
                            .max_by_key(|(i, u)| (u.max_hp - u.hp, std::cmp::Reverse(*i)));
                        if let Some((i, u)) = hurt {
                            plan.heal = Some((i, unit.power.min(u.max_hp - u.hp)));
                        }
                    }
                    _ => {}
                }
            }
            UnitKind::Mouse(kind) => match kind {
                MouseKind::Slinger => {
                    plan.hits.push((back, unit.atk, false));
                    plan.style = Some(StrikeStyle::Cheese);
                }
                MouseKind::King if in_reach => {
                    plan.hits.push((0, unit.atk, false));
                    if foe.len() > 1 {
                        plan.hits.push((1, unit.atk, false));
                    }
                    plan.style = Some(StrikeStyle::Sweep);
                }
                MouseKind::King => {}
                _ if in_reach => {
                    plan.hits.push((0, unit.atk, false));
                    plan.style = Some(StrikeStyle::Melee);
                }
                _ => {}
            },
        }
        plan
    }

    /// Will this unit act when the current beat resolves?
    pub fn will_act(&self, side: Side, idx: usize) -> bool {
        if self.outcome.is_some() || self.beat < LEAD_IN {
            return false;
        }
        let unit = &self.line(side)[idx];
        unit.stun == 0 && unit.cadence > 0 && unit.timer <= 1 && !self.plan(side, idx).is_empty()
    }

    /// Damage and healing the toys will deal when the current beat resolves (before the drum).
    pub fn toy_power_next(&self) -> i32 {
        (0..self.toys.len())
            .filter(|i| self.will_act(Side::Toys, *i))
            .map(|i| self.plan(Side::Toys, i).magnitude())
            .sum()
    }

    /// The most the toys could do on any one of the next `beats` beats if nothing changed.
    pub fn toy_power_peak(&self, beats: u8) -> i32 {
        let mut best = 0;
        for ahead in 0..beats {
            let mut total = 0;
            for (i, unit) in self.toys.iter().enumerate() {
                if unit.cadence == 0 {
                    continue;
                }
                let plan = self.plan(Side::Toys, i);
                if plan.is_empty() {
                    continue;
                }
                // Beats until this unit's next action, then every `cadence` after that.
                let first = unit.timer.max(1) + unit.stun - 1;
                if ahead >= first && (ahead - first) % unit.cadence == 0 {
                    total += plan.magnitude();
                }
            }
            best = best.max(total);
        }
        best
    }

    /// Tap the drum. `ahead` is how far past the last `step` the press really happened
    /// (input arrives between simulation steps).
    pub fn tap(&mut self, ahead: f32) -> Roll {
        if self.outcome.is_some() {
            return Roll::Idle;
        }
        let d = self.time_to_cue() - ahead.clamp(0.0, 0.05);
        let grade = if d.abs() <= PERFECT && d >= -LATE {
            Grade::Perfect
        } else if (-LATE..=EARLY_GOOD).contains(&d) {
            Grade::Good
        } else {
            Grade::Fumble
        };
        // The beat about to resolve is still part of the count-in: just practice.
        let roll = if self.beat + 1 <= LEAD_IN {
            Roll::Practice(grade)
        } else if self.cooldown > 0 || self.pending.is_some() {
            // Hammering a resting drum off the beat only makes it rest longer.
            if grade == Grade::Fumble && self.cooldown > 0 {
                self.cooldown = (self.cooldown + 1).min(self.drum_interval() + 1);
            }
            Roll::NotReady
        } else if grade == Grade::Fumble {
            // A fumbled roll costs more than a clean one.
            self.cooldown = self.drum_interval() + 1;
            self.stats.fumble += 1;
            Roll::Fumble
        } else {
            self.pending = Some(grade);
            Roll::Hit(grade)
        };
        self.events.push(BattleEvent::Rolled { roll });
        roll
    }

    pub fn step(&mut self, dt: f32) {
        if self.outcome.is_some() {
            return;
        }
        self.clock += dt;
        while self.clock >= self.period && self.outcome.is_none() {
            self.clock -= self.period;
            self.resolve_beat();
        }
    }

    /// Resolve the next beat right now, as if the drum had been rolled with `roll`.
    pub fn force_beat(&mut self, roll: Option<Grade>) {
        if self.outcome.is_some() {
            return;
        }
        if let Some(grade) = roll {
            if self.beat >= LEAD_IN && self.drum_ready() && grade != Grade::Fumble {
                self.pending = Some(grade);
            }
        }
        self.clock = 0.0;
        self.resolve_beat();
    }

    fn boosted(amount: i32, grade: Option<Grade>) -> i32 {
        match grade {
            // Halves round down, so a Good roll never quite matches a Perfect one.
            Some(g) => (amount as f32 * g.mult()).floor() as i32,
            None => amount,
        }
    }

    fn resolve_beat(&mut self) {
        self.beat += 1;
        if self.beat <= LEAD_IN {
            self.events.push(BattleEvent::Beat {
                index: self.beat,
                fighting: false,
                boosted: None,
                toy_damage: 0,
            });
            return;
        }
        let grade = self.pending.take();
        let mut hits: Vec<Hit> = Vec::new();
        let mut heals: Vec<(u32, usize, i32)> = Vec::new();
        let mut toy_base = 0;
        let mut toy_total = 0;

        // 1. Everybody counts down; whoever reaches zero with something in reach acts.
        for side in [Side::Toys, Side::Mice] {
            for idx in 0..self.line(side).len() {
                let (stunned, cadence) = {
                    let line = match side {
                        Side::Toys => &mut self.toys,
                        Side::Mice => &mut self.mice,
                    };
                    let unit = &mut line[idx];
                    if unit.stun > 0 {
                        unit.stun -= 1;
                        (true, unit.cadence)
                    } else {
                        unit.timer = unit.timer.saturating_sub(1);
                        (false, unit.cadence)
                    }
                };
                if stunned || cadence == 0 || self.line(side)[idx].timer > 0 {
                    continue;
                }
                let plan = self.plan(side, idx);
                if plan.is_empty() {
                    continue;
                }
                let boost = if side == Side::Toys { grade } else { None };
                let id = self.line(side)[idx].id;
                let foe = if side == Side::Toys { Side::Mice } else { Side::Toys };
                for (target, damage, pierce) in &plan.hits {
                    let boosted = Self::boosted(*damage, boost);
                    if side == Side::Toys {
                        toy_base += damage;
                        toy_total += boosted;
                    }
                    hits.push(Hit {
                        attacker: Some(id),
                        side: foe,
                        idx: *target,
                        damage: boosted,
                        pierce: *pierce,
                        style: plan.style.unwrap_or(StrikeStyle::Melee),
                        boosted: boost.is_some(),
                        strip: plan.strip,
                        stun: plan.stun,
                    });
                }
                if let Some((target, amount)) = plan.heal {
                    let boosted = Self::boosted(amount, boost);
                    toy_base += amount;
                    toy_total += boosted;
                    heals.push((id, target, boosted));
                }
                let line = match side {
                    Side::Toys => &mut self.toys,
                    Side::Mice => &mut self.mice,
                };
                let unit = &mut line[idx];
                unit.timer = unit.cadence;
                if unit.is(ToyKind::Ballerina) {
                    unit.ramp = (unit.ramp + 1).min(unit.power);
                }
            }
        }

        // 2. Mending first, then every blow of the beat lands at once.
        for (healer, target, amount) in heals {
            let unit = &mut self.toys[target];
            let amount = amount.min(unit.max_hp - unit.hp);
            if amount > 0 {
                unit.hp += amount;
                self.events.push(BattleEvent::Heal { healer, target: unit.id, amount });
            }
        }
        self.land(hits);

        // 3. The candle gutters: a battle that drags on burns everyone down.
        let fight_beat = self.fight_beat();
        if fight_beat >= FATIGUE_BEAT {
            if fight_beat == FATIGUE_BEAT {
                self.events.push(BattleEvent::CandleLow);
            }
            let burn = 1 + ((fight_beat - FATIGUE_BEAT) / 3) as i32;
            for side in [Side::Toys, Side::Mice] {
                let line = match side {
                    Side::Toys => &mut self.toys,
                    Side::Mice => &mut self.mice,
                };
                for unit in line.iter_mut().filter(|u| u.hp > 0) {
                    unit.hp -= burn;
                    self.events.push(BattleEvent::Strike {
                        attacker: None,
                        target: unit.id,
                        damage: burn,
                        style: StrikeStyle::Candle,
                        boosted: false,
                    });
                }
            }
        }

        // 4. The fallen topple (Jack goes BOING, which can topple more).
        self.sweep_dead(grade);

        // 5. The King leads from the front and whistles Pip-squeaks up behind him.
        if let Some(at) = self.mice.iter().position(|u| u.kind == UnitKind::Mouse(MouseKind::King)) {
            let room = self.mice.len() < MOUSE_CAP && !self.toys.is_empty();
            let king = &mut self.mice[at];
            king.ramp += 1;
            let tier = king.tier;
            if king.ramp >= KING_WHISTLE && room {
                king.ramp = 0;
                let id = self.next_id;
                self.next_id += 1;
                let mut unit = mouse_unit(id, Mouse::new(MouseKind::Pip, tier));
                unit.timer = unit.cadence;
                self.mice.insert(at + 1, unit);
                self.events.push(BattleEvent::Summoned { id });
            }
        }

        // 6. The drum.
        if let Some(g) = grade {
            // A roll with nobody swinging is wasted: it scores nothing.
            match g {
                _ if toy_base == 0 => self.stats.wasted += 1,
                Grade::Perfect => self.stats.perfect += 1,
                _ => self.stats.good += 1,
            }
            self.stats.bonus += toy_total - toy_base;
            self.cooldown = self.drum_interval();
        }
        let was_cooling = self.cooldown > 0;
        self.cooldown = self.cooldown.saturating_sub(1);
        self.events.push(BattleEvent::Beat {
            index: self.beat,
            fighting: true,
            boosted: grade,
            toy_damage: toy_total,
        });
        self.check_outcome();
        if was_cooling && self.cooldown == 0 && self.outcome.is_none() {
            self.events.push(BattleEvent::DrumReady);
        }
    }

    fn land(&mut self, hits: Vec<Hit>) {
        for hit in hits {
            let line = match hit.side {
                Side::Toys => &mut self.toys,
                Side::Mice => &mut self.mice,
            };
            let Some(unit) = line.get_mut(hit.idx) else { continue };
            let mut damage = hit.damage;
            if !hit.pierce && unit.armor > 0 {
                if damage <= unit.armor {
                    self.events.push(BattleEvent::Blocked { target: unit.id });
                }
                damage = (damage - unit.armor).max(1);
            }
            if unit.is(ToyKind::Teddy) {
                damage = (damage - unit.power).max(1);
            }
            unit.hp -= damage;
            if hit.strip && unit.armor > 0 {
                unit.armor = 0;
            }
            if hit.stun && unit.hp > 0 && unit.stun == 0 && unit.kind != UnitKind::Mouse(MouseKind::King) {
                unit.stun = 1;
                self.events.push(BattleEvent::Stunned { target: unit.id });
            }
            self.events.push(BattleEvent::Strike {
                attacker: hit.attacker,
                target: unit.id,
                damage,
                style: hit.style,
                boosted: hit.boosted,
            });
        }
    }

    fn sweep_dead(&mut self, grade: Option<Grade>) {
        // Each pass removes the dead and lets any Jack among them go off against the survivors.
        for _ in 0..16 {
            let mut booms: Vec<(u32, i32)> = Vec::new();
            for side in [Side::Toys, Side::Mice] {
                let line = match side {
                    Side::Toys => &mut self.toys,
                    Side::Mice => &mut self.mice,
                };
                let mut i = 0;
                while i < line.len() {
                    if line[i].hp <= 0 {
                        let unit = line.remove(i);
                        if unit.is(ToyKind::Jack) {
                            booms.push((unit.id, unit.power));
                        }
                        if side == Side::Toys {
                            self.toys_lost += 1;
                        }
                        self.events.push(BattleEvent::Died { id: unit.id, side });
                    } else {
                        i += 1;
                    }
                }
            }
            if booms.is_empty() {
                return;
            }
            let mut hits = Vec::new();
            for (id, power) in booms {
                let boosted = Self::boosted(power, grade);
                self.stats.bonus += boosted - power;
                for idx in 0..self.mice.len().min(3) {
                    hits.push(Hit {
                        attacker: Some(id),
                        side: Side::Mice,
                        idx,
                        damage: boosted,
                        pierce: true,
                        style: StrikeStyle::Boom,
                        boosted: grade.is_some(),
                        strip: false,
                        stun: false,
                    });
                }
            }
            self.land(hits);
        }
    }

    fn check_outcome(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        // A last-gasp double knockout goes to the toys.
        let won = if self.mice.is_empty() {
            true
        } else if self.toys.is_empty() {
            false
        } else {
            return;
        };
        self.outcome = Some(won);
        self.events.push(BattleEvent::Ended { won });
    }

    /// Run the whole battle with a drum policy. For tests and the balance harness.
    pub fn play_out(&mut self, mut drum: impl FnMut(&Battle) -> Option<Grade>) -> bool {
        while self.outcome.is_none() {
            let roll = if self.drum_ready() && !self.in_lead_in() { drum(self) } else { None };
            self.force_beat(roll);
        }
        self.outcome.unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::MAX_COPIES;

    fn toys(kinds: &[ToyKind]) -> Vec<Toy> {
        kinds.iter().map(|k| Toy::new(*k)).collect()
    }

    fn mice(kinds: &[MouseKind]) -> Vec<Mouse> {
        kinds.iter().map(|k| Mouse::new(*k, 0)).collect()
    }

    fn skip_lead_in(b: &mut Battle) {
        for _ in 0..LEAD_IN {
            b.force_beat(None);
        }
    }

    #[test]
    fn nobody_swings_during_the_count_in() {
        let mut b = Battle::new(&toys(&[ToyKind::Ballerina]), &mice(&[MouseKind::Pip]), 0.6);
        skip_lead_in(&mut b);
        assert_eq!(b.toys[0].hp, b.toys[0].max_hp);
        assert_eq!(b.mice[0].hp, b.mice[0].max_hp);
        assert!(b.drain_events().iter().all(|e| matches!(e, BattleEvent::Beat { fighting: false, .. })));
    }

    #[test]
    fn soldier_fires_every_second_beat() {
        let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
        skip_lead_in(&mut b);
        let hp = b.mice[0].hp;
        b.force_beat(None);
        assert_eq!(b.mice[0].hp, hp);
        b.force_beat(None);
        assert_eq!(b.mice[0].hp, hp - 2);
        b.force_beat(None);
        b.force_beat(None);
        assert_eq!(b.mice[0].hp, hp - 4);
    }

    #[test]
    fn a_perfect_roll_doubles_the_beat_it_lands_on() {
        let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
        skip_lead_in(&mut b);
        b.toys[0].hp = 999;
        b.mice[0].hp = 999;
        let hp = b.mice[0].hp;
        b.force_beat(None);
        b.force_beat(Some(Grade::Perfect));
        assert_eq!(b.mice[0].hp, hp - 4);
        assert_eq!(b.stats.perfect, 1);
        assert_eq!(b.stats.bonus, 2);
        assert!(!b.drum_ready());
        // Three beats between rolls without a drummer.
        b.force_beat(Some(Grade::Perfect));
        b.force_beat(Some(Grade::Perfect));
        assert_eq!(b.stats.perfect, 1);
        assert!(b.drum_ready());
        // Hold it for the soldier's next volley rather than an empty beat.
        b.force_beat(None);
        b.force_beat(Some(Grade::Perfect));
        assert_eq!(b.stats.perfect, 2);
    }

    #[test]
    fn a_roll_on_an_empty_beat_is_wasted() {
        let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
        skip_lead_in(&mut b);
        b.force_beat(Some(Grade::Perfect));
        assert_eq!(b.stats.wasted, 1);
        assert_eq!(b.stats.bonus, 0);
    }

    #[test]
    fn tap_timing_is_graded_against_the_cue() {
        let fresh = || {
            let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
            skip_lead_in(&mut b);
            b
        };
        // Right on the cue.
        let mut b = fresh();
        b.step(0.6 - LATE);
        assert_eq!(b.tap(0.0), Roll::Hit(Grade::Perfect));
        assert_eq!(b.tap(0.0), Roll::NotReady);
        // A touch late, just before the blows land.
        let mut b = fresh();
        b.step(0.6 - 0.02);
        assert_eq!(b.tap(0.0), Roll::Hit(Grade::Good));
        // A little early.
        let mut b = fresh();
        b.step(0.6 - LATE - 0.1);
        assert_eq!(b.tap(0.0), Roll::Hit(Grade::Good));
        // Way off the beat.
        let mut b = fresh();
        b.step(0.15);
        assert_eq!(b.tap(0.0), Roll::Fumble);
        assert!(!b.drum_ready());
        for _ in 0..3 {
            b.step(0.6);
            assert!(!b.drum_ready(), "a fumble rests the drum longer than a clean roll");
        }
        b.step(0.6);
        assert!(b.drum_ready());
    }

    #[test]
    fn practice_taps_in_the_count_in_cost_nothing() {
        let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
        b.step(0.1);
        assert_eq!(b.tap(0.0), Roll::Practice(Grade::Fumble));
        b.step(0.6 - LATE - 0.1);
        assert_eq!(b.tap(0.0), Roll::Practice(Grade::Perfect));
        assert_eq!(b.stats, DrumStats::default());
        assert_eq!(b.cooldown, 0);
    }

    #[test]
    fn stepping_and_forcing_agree() {
        let line = toys(&[ToyKind::Teddy, ToyKind::Soldier, ToyKind::Cannon]);
        let wave = mice(&[MouseKind::Shield, MouseKind::Mouse, MouseKind::Slinger]);
        let mut a = Battle::new(&line, &wave, 0.6);
        let mut b = Battle::new(&line, &wave, 0.6);
        a.play_out(|_| None);
        while b.outcome.is_none() {
            b.step(1.0 / 120.0);
        }
        assert_eq!(a.outcome, b.outcome);
        assert_eq!(a.beat, b.beat);
        assert_eq!(a.toys.len(), b.toys.len());
    }

    #[test]
    fn armor_blunts_small_hits_but_not_the_nutcracker() {
        let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Shield]), 0.6);
        skip_lead_in(&mut b);
        let hp = b.mice[0].hp;
        b.force_beat(None);
        b.force_beat(None);
        assert_eq!(b.mice[0].hp, hp - 1, "2 damage into 2 armor still chips 1");
        assert!(b.drain_events().iter().any(|e| matches!(e, BattleEvent::Blocked { .. })));

        let mut b = Battle::new(&toys(&[ToyKind::Nutcracker]), &mice(&[MouseKind::Shield]), 0.6);
        skip_lead_in(&mut b);
        for _ in 0..3 {
            b.force_beat(None);
        }
        assert_eq!(b.mice[0].hp, hp - 4);
    }

    #[test]
    fn a_two_star_nutcracker_breaks_armor_for_everyone() {
        let line = [Toy { kind: ToyKind::Nutcracker, copies: 2 }, Toy::new(ToyKind::Soldier)];
        let mut b = Battle::new(&line, &[Mouse::new(MouseKind::Shield, 4)], 0.6);
        skip_lead_in(&mut b);
        assert!(b.mice[0].armor > 0);
        for _ in 0..3 {
            b.force_beat(None);
        }
        assert_eq!(b.mice[0].armor, 0);
    }

    #[test]
    fn cannon_shells_the_back_of_the_line() {
        let line = toys(&[ToyKind::Teddy, ToyKind::Cannon]);
        let wave = mice(&[MouseKind::Brute, MouseKind::Slinger]);
        let mut b = Battle::new(&line, &wave, 0.6);
        skip_lead_in(&mut b);
        for _ in 0..4 {
            b.force_beat(None);
        }
        assert_eq!(b.mice.len(), 1, "the slinger at the back is gone");
        assert_eq!(b.mice[0].kind, UnitKind::Mouse(MouseKind::Brute));
    }

    #[test]
    fn slingers_pelt_the_back_toy() {
        let line = toys(&[ToyKind::Teddy, ToyKind::Cannon]);
        let wave = mice(&[MouseKind::Slinger]);
        let mut b = Battle::new(&line, &wave, 0.6);
        skip_lead_in(&mut b);
        b.force_beat(None);
        b.force_beat(None);
        assert_eq!(b.toys[1].hp, b.toys[1].max_hp - 2);
        assert_eq!(b.toys[0].hp, b.toys[0].max_hp);
    }

    #[test]
    fn teddy_padding_shrugs_off_nibbles() {
        let mut b = Battle::new(&toys(&[ToyKind::Teddy]), &mice(&[MouseKind::Mouse]), 0.6);
        skip_lead_in(&mut b);
        b.force_beat(None);
        assert_eq!(b.toys[0].hp, b.toys[0].max_hp - 1);
    }

    #[test]
    fn drummer_lifts_his_neighbours_and_speeds_the_drum() {
        let with = toys(&[ToyKind::Soldier, ToyKind::Drummer, ToyKind::Soldier]);
        let mut b = Battle::new(&with, &mice(&[MouseKind::Brute]), 0.6);
        assert_eq!(b.drum_interval(), 2);
        skip_lead_in(&mut b);
        let hp = b.mice[0].hp;
        b.force_beat(None);
        b.force_beat(None);
        // Front soldier 2+1; the rear soldier is out of reach (slot 3 of reach 2).
        assert_eq!(b.mice[0].hp, hp - 3);
        assert_eq!(drum_cooldown_for(&[Toy { kind: ToyKind::Drummer, copies: 4 }]), 2);
        assert_eq!(drum_cooldown_for(&toys(&[ToyKind::Soldier])), 3);
        // The drum slows again the moment the Drummer Boy falls.
        b.toys.retain(|u| !u.is(ToyKind::Drummer));
        assert_eq!(b.drum_interval(), 3);
    }

    #[test]
    fn soldiers_pick_off_the_weakest_mouse() {
        let mut b = Battle::new(&toys(&[ToyKind::Teddy, ToyKind::Soldier]), &mice(&[MouseKind::Brute, MouseKind::Mouse, MouseKind::Slinger]), 0.6);
        skip_lead_in(&mut b);
        let slinger = b.mice[2].hp;
        b.force_beat(None);
        b.force_beat(None);
        // The Slinger at the back has the least stuffing, so the soldier shoots over everyone at it.
        assert_eq!(b.mice[2].hp, slinger - 2);
        assert_eq!(b.mice[1].hp, b.mice[1].max_hp);
    }

    #[test]
    fn hammering_a_resting_drum_makes_it_rest_longer() {
        let mut b = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
        b.toys[0].hp = 999;
        skip_lead_in(&mut b);
        b.force_beat(None);
        b.force_beat(Some(Grade::Perfect));
        let resting = b.cooldown;
        assert!(resting > 0);
        b.step(0.15);
        assert_eq!(b.tap(0.0), Roll::NotReady);
        assert_eq!(b.cooldown, resting + 1);
        // ...but never longer than a fumble would have cost.
        for _ in 0..5 {
            b.tap(0.0);
        }
        assert_eq!(b.cooldown, b.drum_interval() + 1);
        // A well-timed early tap is just ignored.
        let mut b2 = Battle::new(&toys(&[ToyKind::Soldier]), &mice(&[MouseKind::Brute]), 0.6);
        b2.toys[0].hp = 999;
        skip_lead_in(&mut b2);
        b2.force_beat(None);
        b2.force_beat(Some(Grade::Perfect));
        let resting = b2.cooldown;
        b2.step(0.6 - LATE);
        assert_eq!(b2.tap(0.0), Roll::NotReady);
        assert_eq!(b2.cooldown, resting);
    }

    #[test]
    fn ballerina_spins_up_to_her_cap() {
        let mut b = Battle::new(&toys(&[ToyKind::Teddy, ToyKind::Ballerina]), &mice(&[MouseKind::Brute]), 0.6);
        skip_lead_in(&mut b);
        let mut dealt = Vec::new();
        for _ in 0..6 {
            b.force_beat(None);
            for e in b.drain_events() {
                if let BattleEvent::Strike { style: StrikeStyle::Twirl, damage, .. } = e {
                    dealt.push(damage);
                }
            }
        }
        assert_eq!(dealt, vec![1, 2, 3, 4, 5, 5]);
    }

    #[test]
    fn angel_mends_the_most_battered_toy() {
        let line = toys(&[ToyKind::Teddy, ToyKind::Angel]);
        let mut b = Battle::new(&line, &mice(&[MouseKind::Brute]), 0.6);
        skip_lead_in(&mut b);
        b.force_beat(None);
        b.force_beat(None);
        let hurt = b.toys[0].hp;
        assert!(hurt < b.toys[0].max_hp);
        b.force_beat(None);
        assert_eq!(b.toys[0].hp, hurt + 3);
    }

    #[test]
    fn jack_goes_boing_when_he_breaks() {
        let line = toys(&[ToyKind::Jack]);
        let wave = mice(&[MouseKind::Brute, MouseKind::Pip, MouseKind::Pip, MouseKind::Pip]);
        let mut b = Battle::new(&line, &wave, 0.6);
        b.play_out(|_| None);
        assert_eq!(b.outcome, Some(false));
        // Two pips caught in the blast; the brute and the fourth mouse survive.
        assert_eq!(b.mice.len(), 2);
        assert!(b.mice[0].hp < b.mice[0].max_hp);
    }

    #[test]
    fn a_double_knockout_goes_to_the_toys() {
        let line = toys(&[ToyKind::Jack]);
        let wave = mice(&[MouseKind::Mouse, MouseKind::Mouse]);
        let mut b = Battle::new(&line, &wave, 0.6);
        b.play_out(|_| None);
        assert!(b.toys.is_empty());
        assert_eq!(b.outcome, Some(true));
    }

    #[test]
    fn the_king_sweeps_two_toys_and_whistles_up_pips() {
        let line = [
            Toy { kind: ToyKind::Teddy, copies: MAX_COPIES },
            Toy { kind: ToyKind::Teddy, copies: MAX_COPIES },
        ];
        let mut b = Battle::new(&line, &mice(&[MouseKind::King]), 0.6);
        skip_lead_in(&mut b);
        for _ in 0..5 {
            b.force_beat(None);
        }
        assert!(b.toys[0].hp < b.toys[0].max_hp);
        assert!(b.toys[1].hp < b.toys[1].max_hp);
        // He stays at the front; the Pip-squeak he whistled up tucks in behind him.
        assert_eq!(b.mice.len(), 2);
        assert_eq!(b.mice[0].kind, UnitKind::Mouse(MouseKind::King));
        assert_eq!(b.mice[1].kind, UnitKind::Mouse(MouseKind::Pip));
    }

    #[test]
    fn every_battle_ends_even_a_pillow_fight() {
        // Nobody on the toy side can deal damage: the candle has to settle it.
        let line = toys(&[ToyKind::Drummer, ToyKind::Angel, ToyKind::Drummer]);
        let mut b = Battle::new(&line, &mice(&[MouseKind::Slinger]), 0.6);
        b.play_out(|_| None);
        assert!(b.outcome.is_some());
        assert!(b.fight_beat() < FATIGUE_BEAT + 40);

        let line = [Toy { kind: ToyKind::Teddy, copies: MAX_COPIES }, Toy { kind: ToyKind::Angel, copies: MAX_COPIES }];
        let mut b = Battle::new(&line, &mice(&[MouseKind::Pip]), 0.6);
        b.play_out(|_| None);
        assert_eq!(b.outcome, Some(true));
    }

    #[test]
    fn will_act_matches_what_happens() {
        let line = toys(&[ToyKind::Teddy, ToyKind::Soldier, ToyKind::Cannon, ToyKind::Angel]);
        let wave = mice(&[MouseKind::Shield, MouseKind::Brute, MouseKind::Slinger]);
        let mut b = Battle::new(&line, &wave, 0.6);
        skip_lead_in(&mut b);
        for _ in 0..30 {
            if b.outcome.is_some() {
                break;
            }
            let predicted: Vec<u32> = (0..b.toys.len())
                .filter(|i| b.will_act(Side::Toys, *i))
                .map(|i| b.toys[i].id)
                .collect();
            let power = b.toy_power_next();
            b.drain_events();
            b.force_beat(None);
            let mut acted: Vec<u32> = Vec::new();
            let mut total = 0;
            for e in b.drain_events() {
                match e {
                    BattleEvent::Strike { attacker: Some(id), style, .. } if style != StrikeStyle::Boom => {
                        if predicted.contains(&id) || b.unit(id).map(|u| u.0) == Some(Side::Toys) {
                            if !acted.contains(&id) {
                                acted.push(id);
                            }
                        }
                    }
                    BattleEvent::Heal { healer, .. } => acted.push(healer),
                    BattleEvent::Beat { toy_damage, .. } => total = toy_damage,
                    _ => {}
                }
            }
            for id in &predicted {
                assert!(acted.contains(id) || b.unit(*id).is_none(), "predicted {id} did not act");
            }
            assert_eq!(power, total);
        }
    }
}
