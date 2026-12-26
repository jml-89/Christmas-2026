//! The battle: two lines of units, front against front, and nobody touching anything.
//!
//! Each clash the two front units hit each other at the same moment. Everything else is a
//! trick: a trigger (start of battle, hurt, the toy ahead attacked, a friend fainted...) and an
//! effect. Tricks go into a queue and resolve one at a time, oldest first, and may set off more
//! tricks. When the queue is empty the fallen are counted and the next clash happens.
//!
//! There is no clock and no dice in here: the same two lines always fight the same battle.
//! [`Battle::advance`] resolves one moment at a time so the screen can show them one by one.

use std::collections::VecDeque;

use crate::units::{
    COCOA_MEND, COOKIE_SIZE, CRACKER_BONUS, LINE_CAP, MOUSE_CAP, Member, Mouse, MouseKind, THIMBLE_ARMOR, Toy, ToyKind,
    Trinket, by_star,
};

/// A battle that somehow runs this many clashes is called for the mice.
pub const CLASH_LIMIT: u32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Toys,
    Mice,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Toys => Side::Mice,
            Side::Mice => Side::Toys,
        }
    }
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
    pub atk: i32,
    pub hp: i32,
    /// Health it walked in with (a Nesting Doll's little sister gets half of this).
    pub hp0: i32,
    /// The most health it can be mended back to (boosts raise it).
    pub hp_max: i32,
    pub armor: i32,
    /// Size of its trick.
    pub power: i32,
    pub trinket: Option<Trinket>,
    /// Bubble Wrap not yet popped.
    pub bubble: bool,
    /// Party Cracker not yet pulled.
    pub cracker: bool,
    /// How many times a Nesting Doll has already opened (0 = full size).
    pub mini: u8,
    /// Dolls still nested inside / Pip-squeaks the King can still whistle up.
    pub spare: u8,
    pub tier: u8,
}

impl Unit {
    pub fn side(&self) -> Side {
        match self.kind {
            UnitKind::Toy(_) => Side::Toys,
            UnitKind::Mouse(_) => Side::Mice,
        }
    }

    fn is_toy(&self, toy: ToyKind) -> bool {
        self.kind == UnitKind::Toy(toy)
    }

    fn is_mouse(&self, mouse: MouseKind) -> bool {
        self.kind == UnitKind::Mouse(mouse)
    }

    fn doubled(&self) -> bool {
        self.trinket == Some(Trinket::Key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Melee,
    /// The Mouse King's sweep across two toys.
    Sweep,
    /// A Tin Soldier's shot.
    Shot,
    /// A cannonball.
    Shell,
    Cheese,
    /// Jack's spring or a firecracker.
    Boom,
    /// The Tinsel Whip's second lash.
    Lash,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BattleEvent {
    /// The two front units swing at each other.
    Clash {
        toy: u32,
        mouse: u32,
    },
    /// A trick (or trinket) goes off. `slot` is where the unit stands, or stood when it fainted.
    Trick {
        unit: u32,
        side: Side,
        slot: usize,
        name: &'static str,
    },
    /// `blunted`: armor took some of it.
    Hit {
        source: Option<u32>,
        target: u32,
        damage: i32,
        style: Style,
        blunted: bool,
    },
    /// Bubble Wrap swallowed a hit whole.
    Popped {
        target: u32,
    },
    Buff {
        target: u32,
        atk: i32,
        hp: i32,
    },
    Mend {
        target: u32,
        amount: i32,
    },
    Faint {
        id: u32,
        side: Side,
    },
    /// A new unit joined mid-battle. `from` is the unit it came out of or was called by.
    Summon {
        id: u32,
        side: Side,
        from: u32,
    },
    /// The Ballerina twirled to the back of the line.
    Twirl {
        id: u32,
    },
    Ended {
        won: bool,
    },
}

/// How big a moment `advance` just resolved (the screen lingers accordingly).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Clash,
    Trick,
    End,
}

/// What is left of a unit after it faints: enough to run its parting trick.
#[derive(Clone, Debug)]
struct Ghost {
    id: u32,
    side: Side,
    slot: usize,
    /// Who stood right behind it: whatever it leaves behind goes in front of them.
    behind: Option<u32>,
    cookie: bool,
    kind: UnitKind,
    star: u8,
    atk: i32,
    hp0: i32,
    power: i32,
    mini: u8,
    spare: u8,
}

#[derive(Clone, Debug)]
enum Trig {
    Start,
    Hurt,
    /// The unit directly ahead just attacked.
    AheadAttacked,
    AfterAttack,
    Knockout,
    Cocoa,
    FriendFainted,
    FriendSummoned(u32),
    Faint(Ghost),
    Cookie(Ghost),
}

#[derive(Clone, Debug)]
struct Pending {
    unit: u32,
    trig: Trig,
    /// The Wind-up Key's second go: the same trick again at its 1-star size.
    encore: bool,
}

#[derive(Clone, Debug)]
pub struct Battle {
    pub toys: Vec<Unit>,
    pub mice: Vec<Unit>,
    pub outcome: Option<bool>,
    pub clashes: u32,
    pub toys_lost: u32,
    pub start_toys: usize,
    started: bool,
    next_id: u32,
    queue: VecDeque<Pending>,
    events: Vec<BattleEvent>,
}

fn toy_unit(id: u32, m: Member) -> Unit {
    let toy = m.toy;
    Unit {
        id,
        kind: UnitKind::Toy(toy.kind),
        star: toy.star(),
        atk: m.atk(),
        hp: m.hp(),
        hp0: m.hp(),
        hp_max: m.hp(),
        armor: if m.trinket == Some(Trinket::Thimble) {
            by_star(THIMBLE_ARMOR, toy.star())
        } else {
            0
        },
        power: toy.power(),
        trinket: m.trinket,
        bubble: m.trinket == Some(Trinket::Bubble),
        cracker: m.trinket == Some(Trinket::Cracker),
        mini: 0,
        // A Wind-up Key on a Nesting Doll means one more doll inside.
        spare: match (toy.kind, m.trinket) {
            (ToyKind::Doll, Some(Trinket::Key)) => toy.power() as u8 + 1,
            (ToyKind::Doll, _) => toy.power() as u8,
            _ => 0,
        },
        tier: 0,
    }
}

fn mouse_unit(id: u32, mouse: Mouse) -> Unit {
    Unit {
        id,
        kind: UnitKind::Mouse(mouse.kind),
        star: 1,
        atk: mouse.atk(),
        hp: mouse.max_hp(),
        hp0: mouse.max_hp(),
        hp_max: mouse.max_hp(),
        armor: mouse.armor(),
        power: mouse.power(),
        trinket: None,
        bubble: false,
        cracker: false,
        mini: 0,
        spare: if mouse.kind == MouseKind::King {
            mouse.power() as u8
        } else {
            0
        },
        tier: mouse.tier,
    }
}

impl Battle {
    pub fn new(toys: &[Member], mice: &[Mouse]) -> Self {
        let mut next_id = 1;
        let mut id = || {
            next_id += 1;
            next_id - 1
        };
        let toy_units: Vec<Unit> = toys.iter().take(LINE_CAP).map(|t| toy_unit(id(), *t)).collect();
        let mouse_units: Vec<Unit> = mice.iter().take(MOUSE_CAP).map(|m| mouse_unit(id(), *m)).collect();
        Self {
            start_toys: toy_units.len(),
            toys: toy_units,
            mice: mouse_units,
            outcome: None,
            clashes: 0,
            toys_lost: 0,
            started: false,
            next_id,
            queue: VecDeque::new(),
            events: Vec::new(),
        }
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

    fn line_mut(&mut self, side: Side) -> &mut Vec<Unit> {
        match side {
            Side::Toys => &mut self.toys,
            Side::Mice => &mut self.mice,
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

    fn find(&self, id: u32) -> Option<(Side, usize)> {
        self.unit(id).filter(|(_, _, u)| u.hp > 0).map(|(s, i, _)| (s, i))
    }

    fn enqueue(&mut self, unit: u32, trig: Trig, twice: bool) {
        self.queue.push_back(Pending {
            unit,
            trig: trig.clone(),
            encore: false,
        });
        if twice {
            self.queue.push_back(Pending {
                unit,
                trig,
                encore: true,
            });
        }
    }

    /// Queue a trick for a unit that is still standing (twice if it carries the Wind-up Key).
    fn trigger(&mut self, id: u32, trig: Trig) {
        let twice = self.unit(id).is_some_and(|(_, _, u)| u.doubled());
        self.enqueue(id, trig, twice);
    }

    /// Resolve the next moment of the battle. Returns `None` once it is over.
    pub fn advance(&mut self) -> Option<Moment> {
        if self.outcome.is_some() {
            return None;
        }
        if !self.started {
            self.started = true;
            for side in [Side::Toys, Side::Mice] {
                let starters: Vec<u32> = self
                    .line(side)
                    .iter()
                    .filter(|u| u.is_toy(ToyKind::Cannon) || u.is_toy(ToyKind::Drummer))
                    .map(|u| u.id)
                    .collect();
                for id in starters {
                    self.trigger(id, Trig::Start);
                }
            }
        }
        loop {
            if let Some(pending) = self.queue.pop_front() {
                let before = self.events.len();
                self.fire(pending);
                self.settle();
                if self.events.len() > before {
                    return Some(Moment::Trick);
                }
                continue;
            }
            // A last-gasp double knockout goes to the toys.
            let over = if self.mice.is_empty() {
                Some(true)
            } else if self.toys.is_empty() || self.clashes >= CLASH_LIMIT {
                Some(false)
            } else {
                None
            };
            if let Some(won) = over {
                self.outcome = Some(won);
                self.events.push(BattleEvent::Ended { won });
                return Some(Moment::End);
            }
            self.clash();
            self.settle();
            return Some(Moment::Clash);
        }
    }

    /// Run the whole battle at once. For tests, the autopilot and the balance harness.
    pub fn play_out(&mut self) -> bool {
        while self.advance().is_some() {}
        self.outcome.unwrap_or(false)
    }

    /// Deal damage to the unit at `idx`. Returns true if that knocked it out.
    fn hit(&mut self, side: Side, idx: usize, damage: i32, source: Option<u32>, style: Style, pierce: bool) -> bool {
        let Some(unit) = self.line_mut(side).get_mut(idx) else {
            return false;
        };
        if unit.hp <= 0 {
            return false;
        }
        let id = unit.id;
        if unit.bubble {
            unit.bubble = false;
            self.events.push(BattleEvent::Popped { target: id });
            return false;
        }
        let dealt = if pierce || unit.armor == 0 {
            damage
        } else {
            (damage - unit.armor).max(1)
        };
        unit.hp -= dealt;
        let alive = unit.hp > 0;
        let touchy = unit.is_toy(ToyKind::Teddy) || unit.is_toy(ToyKind::Robot) || unit.is_mouse(MouseKind::Brute);
        self.events.push(BattleEvent::Hit {
            source,
            target: id,
            damage: dealt,
            style,
            blunted: dealt < damage,
        });
        if alive && touchy {
            self.trigger(id, Trig::Hurt);
        }
        !alive
    }

    /// `by` boosts `id`. A Wind-up Robot boosted by a friend winds himself up as if hurt.
    fn buff(&mut self, id: u32, atk: i32, hp: i32, by: u32) {
        let Some((side, idx)) = self.find(id) else { return };
        let unit = &mut self.line_mut(side)[idx];
        unit.atk += atk;
        unit.hp += hp;
        unit.hp_max += hp;
        let winds_up = unit.is_toy(ToyKind::Robot) && by != id;
        self.events.push(BattleEvent::Buff { target: id, atk, hp });
        if winds_up {
            self.trigger(id, Trig::Hurt);
        }
    }

    fn clash(&mut self) {
        self.clashes += 1;
        let (toy, mouse) = (self.toys[0].id, self.mice[0].id);
        self.events.push(BattleEvent::Clash { toy, mouse });

        let mut toy_dmg = self.toys[0].atk;
        if self.toys[0].cracker {
            self.toys[0].cracker = false;
            toy_dmg += by_star(CRACKER_BONUS, self.toys[0].star);
            self.events.push(BattleEvent::Trick {
                unit: toy,
                side: Side::Toys,
                slot: 0,
                name: "POP!",
            });
        }
        let mouse_dmg = self.mice[0].atk;
        let cracks = self.toys[0].is_toy(ToyKind::Nutcracker);
        let lash = self.toys[0].trinket == Some(Trinket::Tinsel);
        let sweeps = self.mice[0].is_mouse(MouseKind::King);

        self.hit(Side::Mice, 0, toy_dmg, Some(toy), Style::Melee, cracks);
        if lash {
            self.hit(Side::Mice, 1, (toy_dmg + 1) / 2, Some(toy), Style::Lash, cracks);
        }
        let style = if sweeps { Style::Sweep } else { Style::Melee };
        self.hit(Side::Toys, 0, mouse_dmg, Some(mouse), style, false);
        if sweeps {
            self.hit(Side::Toys, 1, mouse_dmg, Some(mouse), style, false);
        }

        if let Some(behind) = self.toys.get(1).filter(|u| u.is_toy(ToyKind::Soldier)).map(|u| u.id) {
            self.trigger(behind, Trig::AheadAttacked);
        }
        if let Some(behind) = self
            .mice
            .get(1)
            .filter(|u| u.is_mouse(MouseKind::Slinger))
            .map(|u| u.id)
        {
            self.trigger(behind, Trig::AheadAttacked);
        }
        if self.toys[0].is_toy(ToyKind::Ballerina) {
            self.trigger(toy, Trig::AfterAttack);
        }
        // Cocoa is sipped after every clash, wherever its holder stands.
        let sippers: Vec<u32> = self
            .toys
            .iter()
            .filter(|u| u.trinket == Some(Trinket::Cocoa))
            .map(|u| u.id)
            .collect();
        for id in sippers {
            self.enqueue(id, Trig::Cocoa, false);
        }
    }

    /// Carry off everyone who has run out of health and queue what their fainting sets off.
    fn settle(&mut self) {
        for side in [Side::Toys, Side::Mice] {
            let mut idx = 0;
            while idx < self.line(side).len() {
                if self.line(side)[idx].hp > 0 {
                    idx += 1;
                    continue;
                }
                let unit = self.line_mut(side).remove(idx);
                if side == Side::Toys {
                    self.toys_lost += 1;
                }
                self.events.push(BattleEvent::Faint { id: unit.id, side });
                let ghost = Ghost {
                    id: unit.id,
                    side,
                    slot: idx,
                    behind: self.line(side)[idx..].iter().find(|u| u.hp > 0).map(|u| u.id),
                    cookie: unit.trinket == Some(Trinket::Cookie),
                    kind: unit.kind,
                    star: unit.star,
                    atk: unit.atk,
                    hp0: unit.hp0,
                    power: unit.power,
                    mini: unit.mini,
                    spare: unit.spare,
                };
                let parting = unit.is_toy(ToyKind::Jack)
                    || (unit.is_toy(ToyKind::Doll) && unit.spare > 0)
                    || unit.is_mouse(MouseKind::Bomber);
                // Every mouse that falls, however it fell, cheers a Nutcracker at the front.
                if side == Side::Mice {
                    if let Some(front) = self
                        .toys
                        .first()
                        .filter(|u| u.hp > 0 && u.is_toy(ToyKind::Nutcracker))
                        .map(|u| u.id)
                    {
                        self.trigger(front, Trig::Knockout);
                    }
                }
                let opens = unit.is_toy(ToyKind::Doll) && unit.spare > 0;
                if parting {
                    // (A Key on a Doll has already doubled the dolls inside her.)
                    self.enqueue(unit.id, Trig::Faint(ghost.clone()), unit.doubled() && !opens);
                }
                // A Doll passes her Cookie inward: the last, smallest doll leaves the Gingerbread Man.
                if ghost.cookie && !opens {
                    self.enqueue(unit.id, Trig::Cookie(ghost), false);
                }
                // One Angel answers (the one nearest the front); so does the King.
                let mourner = self
                    .line(side)
                    .iter()
                    .find(|u| u.hp > 0 && (u.is_toy(ToyKind::Angel) || u.is_mouse(MouseKind::King)))
                    .map(|u| u.id);
                if let Some(id) = mourner {
                    self.trigger(id, Trig::FriendFainted);
                }
            }
        }
    }

    /// Put a new unit into `side`'s line at `slot` (if there is room) and tell the Rocking Horses.
    fn summon(&mut self, side: Side, slot: usize, from: u32, mut unit: Unit) -> bool {
        let cap = if side == Side::Toys { LINE_CAP } else { MOUSE_CAP };
        if self.line(side).len() >= cap {
            return false;
        }
        unit.id = self.next_id;
        self.next_id += 1;
        let id = unit.id;
        let slot = slot.min(self.line(side).len());
        self.line_mut(side).insert(slot, unit);
        self.events.push(BattleEvent::Summon { id, side, from });
        let horses: Vec<u32> = self
            .line(side)
            .iter()
            .filter(|u| u.id != id && u.hp > 0 && u.is_toy(ToyKind::Horse))
            .map(|u| u.id)
            .collect();
        for horse in horses {
            self.trigger(horse, Trig::FriendSummoned(id));
        }
        true
    }

    /// Where something left behind by `ghost` belongs: in front of whoever stood behind it.
    fn gap(&self, ghost: &Ghost) -> usize {
        let line = self.line(ghost.side);
        match ghost.behind {
            Some(id) => line
                .iter()
                .position(|u| u.id == id)
                .unwrap_or(ghost.slot.min(line.len())),
            None => line.len(),
        }
    }

    /// Announce a trick. A Tin Soldier standing right behind a toy that does one fires too
    /// (but soldiers do not set each other off).
    fn call(&mut self, unit: &Unit, slot: usize) {
        let name = match unit.kind {
            UnitKind::Toy(k) => k.trick(),
            UnitKind::Mouse(k) => k.trick(),
        };
        self.events.push(BattleEvent::Trick {
            unit: unit.id,
            side: unit.side(),
            slot,
            name,
        });
        if unit.side() == Side::Toys && !unit.is_toy(ToyKind::Soldier) {
            if let Some(behind) = self
                .toys
                .get(slot + 1)
                .filter(|u| u.hp > 0 && u.is_toy(ToyKind::Soldier))
                .map(|u| u.id)
            {
                self.trigger(behind, Trig::AheadAttacked);
            }
        }
    }

    fn fire(&mut self, pending: Pending) {
        match pending.trig {
            Trig::Faint(mut ghost) => {
                if pending.encore {
                    ghost.power = encore_power(ghost.kind, ghost.star);
                }
                return self.fire_parting(ghost);
            }
            Trig::Cookie(ghost) => {
                // The Gingerbread Man is as big as the toy that carried the cookie.
                let mut man = toy_unit(0, Member::new(ToyKind::Gingerbread));
                man.star = ghost.star;
                man.atk = by_star(COOKIE_SIZE, ghost.star);
                man.hp = man.atk;
                man.hp0 = man.hp;
                man.hp_max = man.hp;
                if self.toys.len() < LINE_CAP {
                    let slot = self.gap(&ghost);
                    self.events.push(BattleEvent::Trick {
                        unit: ghost.id,
                        side: ghost.side,
                        slot,
                        name: "Fresh from the oven!",
                    });
                    self.summon(ghost.side, slot, ghost.id, man);
                }
                return;
            }
            _ => {}
        }
        // Everything else needs the unit to still be standing.
        let Some((side, idx)) = self.find(pending.unit) else {
            return;
        };
        let unit = self.line(side)[idx].clone();
        let id = unit.id;
        let p = if pending.encore {
            encore_power(unit.kind, unit.star).min(unit.power)
        } else {
            unit.power
        };
        match (pending.trig, unit.kind) {
            (Trig::Start, UnitKind::Toy(ToyKind::Cannon)) => {
                if let Some(back) = self.mice.len().checked_sub(1) {
                    self.call(&unit, idx);
                    self.hit(Side::Mice, back, p, Some(id), Style::Shell, false);
                }
            }
            (Trig::Start, UnitKind::Toy(ToyKind::Drummer)) => {
                let ahead: Vec<u32> = self.toys[idx.saturating_sub(2)..idx].iter().map(|u| u.id).collect();
                if !ahead.is_empty() {
                    self.call(&unit, idx);
                }
                for target in ahead.into_iter().rev() {
                    self.buff(target, p, p, id);
                }
            }
            (Trig::Hurt, UnitKind::Toy(ToyKind::Teddy)) => {
                if let Some(behind) = self.toys.get(idx + 1).map(|u| u.id) {
                    self.call(&unit, idx);
                    self.buff(behind, p, p, id);
                }
            }
            (Trig::Hurt, UnitKind::Toy(ToyKind::Robot)) => {
                self.call(&unit, idx);
                self.buff(id, 2 * p, 0, id);
            }
            (Trig::Hurt, UnitKind::Mouse(MouseKind::Brute)) => {
                self.call(&unit, idx);
                self.buff(id, 1, 0, id);
            }
            (Trig::AheadAttacked, UnitKind::Toy(ToyKind::Soldier)) => {
                // The weakest mouse; the one furthest back if several are.
                let weakest = (0..self.mice.len()).min_by_key(|i| (self.mice[*i].hp, std::cmp::Reverse(*i)));
                if let Some(target) = weakest {
                    self.call(&unit, idx);
                    self.hit(Side::Mice, target, p, Some(id), Style::Shot, false);
                }
            }
            (Trig::AheadAttacked, UnitKind::Mouse(MouseKind::Slinger)) => {
                if let Some(back) = self.toys.len().checked_sub(1) {
                    self.call(&unit, idx);
                    self.hit(Side::Toys, back, unit.atk, Some(id), Style::Cheese, false);
                }
            }
            (Trig::AfterAttack, UnitKind::Toy(ToyKind::Ballerina)) => {
                self.call(&unit, idx);
                self.buff(id, p, p, id);
                if idx == 0 && self.toys.len() > 1 {
                    let dancer = self.toys.remove(0);
                    self.toys.push(dancer);
                    self.events.push(BattleEvent::Twirl { id });
                    // Whoever steps up takes heart from the show.
                    let next = self.toys[0].id;
                    self.buff(next, 2 * p, 2 * p, id);
                }
            }
            (Trig::Knockout, UnitKind::Toy(ToyKind::Nutcracker)) => {
                self.call(&unit, idx);
                self.buff(id, p, p, id);
            }
            (Trig::Cocoa, _) => {
                let amount = by_star(COCOA_MEND, unit.star).min(unit.hp_max - unit.hp);
                if amount > 0 {
                    self.line_mut(side)[idx].hp += amount;
                    self.events.push(BattleEvent::Mend { target: id, amount });
                }
            }
            (Trig::FriendFainted, UnitKind::Toy(ToyKind::Angel)) => {
                let front = self.toys[0].id;
                self.call(&unit, idx);
                self.buff(front, p, (p + 1) / 2, id);
            }
            (Trig::FriendFainted, UnitKind::Mouse(MouseKind::King)) => {
                if unit.spare > 0 && self.mice.len() < MOUSE_CAP {
                    self.mice[idx].spare -= 1;
                    self.call(&unit, idx);
                    let pip = mouse_unit(0, Mouse::new(MouseKind::Pip, unit.tier));
                    self.summon(Side::Mice, idx + 1, id, pip);
                }
            }
            (Trig::FriendSummoned(new), UnitKind::Toy(ToyKind::Horse)) => {
                if self.find(new).is_some() {
                    self.call(&unit, idx);
                    self.buff(new, 2 * p, 2 * p, id);
                }
            }
            _ => {}
        }
    }

    /// Tricks that go off as a unit leaves the table.
    fn fire_parting(&mut self, ghost: Ghost) {
        let name = match ghost.kind {
            UnitKind::Toy(k) => k.trick(),
            UnitKind::Mouse(k) => k.trick(),
        };
        let call = BattleEvent::Trick {
            unit: ghost.id,
            side: ghost.side,
            slot: ghost.slot,
            name,
        };
        match ghost.kind {
            UnitKind::Toy(ToyKind::Jack) => {
                if self.mice.is_empty() {
                    return;
                }
                self.events.push(call);
                for idx in 0..self.mice.len() {
                    self.hit(Side::Mice, idx, ghost.power, Some(ghost.id), Style::Boom, false);
                }
            }
            UnitKind::Toy(ToyKind::Doll) => {
                if self.toys.len() >= LINE_CAP {
                    return;
                }
                let mut doll = toy_unit(0, Member::new(ToyKind::Doll));
                doll.star = ghost.star;
                doll.power = ghost.power;
                doll.atk = ((ghost.atk + 1) / 2).max(1);
                doll.hp = ((ghost.hp0 + 1) / 2).max(1);
                doll.hp0 = doll.hp;
                doll.hp_max = doll.hp;
                doll.mini = ghost.mini + 1;
                doll.spare = ghost.spare - 1;
                if ghost.cookie {
                    doll.trinket = Some(Trinket::Cookie);
                }
                let slot = self.gap(&ghost);
                self.events.push(BattleEvent::Trick {
                    unit: ghost.id,
                    side: ghost.side,
                    slot,
                    name,
                });
                self.summon(Side::Toys, slot, ghost.id, doll);
            }
            UnitKind::Mouse(MouseKind::Bomber) => {
                if self.toys.is_empty() {
                    return;
                }
                self.events.push(call);
                for idx in 0..self.toys.len().min(2) {
                    self.hit(Side::Toys, idx, ghost.power, Some(ghost.id), Style::Boom, false);
                }
            }
            _ => {}
        }
    }
}

/// The size of a Wind-up Key's encore: the trick as the toy would do it one star smaller.
fn encore_power(kind: UnitKind, star: u8) -> i32 {
    match kind {
        UnitKind::Toy(k) => Toy::power_at(k, star.saturating_sub(1)),
        UnitKind::Mouse(_) => 1,
    }
}

/// Fight a battle to the end and report who won and how battered the winner was: the sum of
/// (attack + health) left standing, positive for the toys, negative for the mice.
pub fn simulate(toys: &[Member], mice: &[Mouse]) -> (bool, i32) {
    let mut battle = Battle::new(toys, mice);
    let won = battle.play_out();
    let left = |line: &[Unit]| line.iter().map(|u| u.atk + u.hp).sum::<i32>();
    (won, if won { left(&battle.toys) } else { -left(&battle.mice) })
}

/// A stand-in so callers can name a plain toy without a trinket.
pub fn plain(kinds: &[ToyKind]) -> Vec<Member> {
    kinds
        .iter()
        .map(|k| Member {
            toy: Toy::new(*k),
            trinket: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ToyKind::*;

    fn mice(kinds: &[MouseKind]) -> Vec<Mouse> {
        kinds.iter().map(|k| Mouse::new(*k, 0)).collect()
    }

    fn with(kind: ToyKind, trinket: Trinket) -> Member {
        Member::with(kind, 1, Some(trinket))
    }

    /// Advance until the next clash has resolved, returning everything that happened on the way.
    fn through_clash(b: &mut Battle) -> Vec<BattleEvent> {
        while let Some(m) = b.advance() {
            if m != Moment::Trick {
                break;
            }
        }
        b.drain_events()
    }

    /// Resolve every trick waiting in the queue (stops before the next clash).
    fn drain_tricks(b: &mut Battle) -> Vec<BattleEvent> {
        while let Some(pending) = b.queue.pop_front() {
            b.fire(pending);
            b.settle();
        }
        b.drain_events()
    }

    fn tricks(events: &[BattleEvent]) -> Vec<&'static str> {
        events
            .iter()
            .filter_map(|e| {
                if let BattleEvent::Trick { name, .. } = e {
                    Some(*name)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn front_units_trade_blows_at_the_same_moment() {
        let mut b = Battle::new(&plain(&[Nutcracker]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        // Both swung even though the Nutcracker did not survive the exchange.
        assert!(b.toys.is_empty());
        assert_eq!(b.mice[0].hp, 9 - 3);
        assert!(!b.play_out());
    }

    #[test]
    fn the_same_lines_always_fight_the_same_battle() {
        let line = [
            with(Teddy, Trinket::Cocoa),
            Member::new(Soldier),
            with(Jack, Trinket::Key),
            Member::new(Angel),
            Member::new(Doll),
        ];
        let wave = mice(&[
            MouseKind::Shield,
            MouseKind::Slinger,
            MouseKind::Bomber,
            MouseKind::Brute,
            MouseKind::Pip,
        ]);
        let run = || {
            let mut b = Battle::new(&line, &wave);
            let mut log = Vec::new();
            while b.advance().is_some() {
                log.extend(b.drain_events());
            }
            (b.outcome, log)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn a_double_knockout_goes_to_the_toys() {
        let mut b = Battle::new(&plain(&[Soldier]), &[Mouse::new(MouseKind::Mouse, 0)]);
        b.toys[0].hp = 2;
        b.mice[0].hp = 2;
        assert!(b.play_out());
        assert!(b.toys.is_empty() && b.mice.is_empty());
    }

    #[test]
    fn soldier_covers_the_toy_ahead_and_picks_the_weakest_mouse() {
        let mut b = Battle::new(
            &plain(&[Teddy, Soldier]),
            &mice(&[MouseKind::Brute, MouseKind::Mouse, MouseKind::Slinger]),
        );
        let evs = through_clash(&mut b);
        assert!(tricks(&evs).is_empty(), "nothing fires before the clash");
        let evs = drain_tricks(&mut b);
        assert!(tricks(&evs).contains(&"Covering fire!"));
        // The Slinger at the back had the least health, so the shots went over everyone's head:
        // one for Teddy's swing and one more for his hug.
        assert_eq!(b.mice.len(), 2);
        assert_eq!(b.mice[1].hp, 3);
        let shots = |evs: &[BattleEvent]| tricks(evs).iter().filter(|n| **n == "Covering fire!").count();
        assert_eq!(shots(&evs), 2);
        // Soldiers do not set each other off: only the one right behind the attacker fires.
        let mut b = Battle::new(&plain(&[Doll, Soldier, Soldier]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        assert_eq!(shots(&drain_tricks(&mut b)), 1);
        // A cannon's opening salvo is a trick too.
        let mut b = Battle::new(&plain(&[Teddy, Cannon, Soldier]), &mice(&[MouseKind::Brute]));
        b.advance();
        b.advance();
        assert_eq!((b.clashes, b.mice[0].hp), (0, 9 - 4 - 1));
    }

    #[test]
    fn teddy_hugs_the_toy_behind_when_hurt() {
        let mut b = Battle::new(&plain(&[Teddy, Soldier]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!((b.toys[1].atk, b.toys[1].hp), (3, 4));
        // Nobody behind, nobody to hug.
        let mut b = Battle::new(&plain(&[Teddy]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        assert!(tricks(&drain_tricks(&mut b)).iter().all(|n| *n != "Big hug!"));
    }

    #[test]
    fn robot_and_rat_both_get_angrier_when_hurt() {
        let mut b = Battle::new(&plain(&[Robot]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!(b.toys[0].atk, 2 + 2);
        assert_eq!(b.mice[0].atk, 4 + 1);
        // A boost from a friend winds the Robot up as well (his own winding does not).
        let mut b = Battle::new(&plain(&[Teddy, Robot]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!((b.toys[1].atk, b.toys[1].hp), (2 + 1 + 2, 5 + 1));
    }

    #[test]
    fn cannon_opens_on_the_back_mouse_before_anyone_swings() {
        let mut b = Battle::new(&plain(&[Teddy, Cannon]), &mice(&[MouseKind::Brute, MouseKind::Slinger]));
        assert_eq!(b.advance(), Some(Moment::Trick));
        assert_eq!(b.mice.len(), 1, "the slinger at the back is gone");
        assert_eq!(b.clashes, 0);
    }

    #[test]
    fn drummer_lifts_the_two_toys_ahead_of_him() {
        let mut b = Battle::new(
            &plain(&[Soldier, Soldier, Soldier, Drummer, Soldier]),
            &mice(&[MouseKind::Brute]),
        );
        b.advance();
        let atk: Vec<i32> = b.toys.iter().map(|u| u.atk).collect();
        assert_eq!(atk, vec![2, 3, 3, 1, 2]);
        assert_eq!(b.toys[1].hp, 4);
        // At the very front he has nobody to drum for.
        let mut b = Battle::new(&plain(&[Drummer, Soldier]), &mice(&[MouseKind::Brute]));
        assert_eq!(b.advance(), Some(Moment::Clash));
    }

    #[test]
    fn jack_goes_boing_at_every_mouse_when_he_faints() {
        let mut b = Battle::new(
            &plain(&[Jack]),
            &mice(&[MouseKind::Brute, MouseKind::Pip, MouseKind::Mouse]),
        );
        assert!(!b.play_out());
        // Clash took 2 off the rat, the spring 2 more; the Pip is gone and the trooper is hurt.
        assert_eq!(b.mice.len(), 2);
        assert_eq!((b.mice[0].hp, b.mice[1].hp), (9 - 4, 3 - 2));
    }

    #[test]
    fn nutcracker_ignores_armor_and_grows_on_a_knockout() {
        let mut b = Battle::new(&plain(&[Soldier]), &mice(&[MouseKind::Shield]));
        let evs = through_clash(&mut b);
        assert_eq!(b.mice[0].hp, 4 - 1, "2 damage into 2 armor still chips 1");
        assert!(evs.iter().any(|e| matches!(e, BattleEvent::Hit { blunted: true, .. })));

        let mut b = Battle::new(&plain(&[Nutcracker]), &mice(&[MouseKind::Shield, MouseKind::Mouse]));
        b.toys[0].hp = 10;
        through_clash(&mut b);
        assert_eq!(b.mice[0].hp, 4 - 3);
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!(b.mice.len(), 1);
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (3 + 1, 10 - 2 - 2 + 1));
        // Any mouse that falls while he leads counts, whoever felled it.
        let mut b = Battle::new(
            &plain(&[Nutcracker, Cannon]),
            &mice(&[MouseKind::Brute, MouseKind::Pip]),
        );
        b.advance();
        b.advance();
        assert_eq!((b.clashes, b.toys[0].atk, b.toys[0].hp), (0, 4, 5));
        // From the second rank he only watches.
        let mut b = Battle::new(
            &plain(&[Teddy, Nutcracker, Cannon]),
            &mice(&[MouseKind::Brute, MouseKind::Pip]),
        );
        b.advance();
        assert_eq!(b.toys[1].atk, 3);
    }

    #[test]
    fn ballerina_twirls_to_the_back_and_sharpens_up() {
        let mut b = Battle::new(&plain(&[Ballerina, Teddy]), &mice(&[MouseKind::Brute]));
        b.toys[0].hp = 20;
        through_clash(&mut b);
        let evs = drain_tricks(&mut b);
        assert!(evs.iter().any(|e| matches!(e, BattleEvent::Twirl { .. })));
        assert!(b.toys[0].is_toy(Teddy) && b.toys[1].is_toy(Ballerina));
        assert_eq!((b.toys[1].atk, b.toys[1].hp_max), (3 + 1, 4 + 1));
        // The toy stepping up takes heart: twice what she gains herself.
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (1 + 2, 6 + 2));
        // On her own she has nowhere to go but still sharpens up.
        let mut b = Battle::new(&plain(&[Ballerina]), &mice(&[MouseKind::Brute]));
        b.toys[0].hp = 20;
        through_clash(&mut b);
        let evs = drain_tricks(&mut b);
        assert!(!evs.iter().any(|e| matches!(e, BattleEvent::Twirl { .. })));
        assert_eq!(b.toys[0].atk, 4);
    }

    #[test]
    fn angel_blesses_whoever_steps_up() {
        let mut b = Battle::new(&plain(&[Jack, Soldier, Angel]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert!(b.toys[0].is_toy(Soldier));
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (3, 4));
        // A choir does not sing over itself: one Angel answers each fall.
        let mut b = Battle::new(&plain(&[Jack, Soldier, Angel, Angel]), &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (3, 4));
        // A grown Angel's blessing is more sword than shield: +3/+2 at three stars.
        let line = [Member::new(Jack), Member::new(Soldier), Member::with(Angel, 4, None)];
        let mut b = Battle::new(&line, &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (2 + 3, 3 + 2));
    }

    #[test]
    fn nesting_doll_opens_and_the_horse_spurs_the_little_one_on() {
        let line = [Member::with(Doll, 2, None), Member::new(Horse)];
        let mut b = Battle::new(&line, &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        through_clash(&mut b);
        let evs = drain_tricks(&mut b);
        let mine: Vec<_> = tricks(&evs).into_iter().filter(|n| *n != "Grrr!").collect();
        assert_eq!(mine, vec!["Surprise!", "Giddy-up!"]);
        // Half of 3/6 is 2/3, plus the horse's +2/+2.
        assert_eq!(
            (b.toys[0].atk, b.toys[0].hp, b.toys[0].mini, b.toys[0].spare),
            (2 + 2, 3 + 2, 1, 1)
        );
        assert_eq!(b.toys.len(), 2);
        // A two-star doll opens twice in all.
        let mut b = Battle::new(&[Member::with(Doll, 2, None)], &mice(&[MouseKind::Brute]));
        b.play_out();
        assert_eq!(b.toys_lost, 3);
    }

    #[test]
    fn the_key_makes_a_trick_go_off_twice() {
        let mut b = Battle::new(&[with(Cannon, Trinket::Key)], &mice(&[MouseKind::Brute]));
        b.advance();
        b.advance();
        assert_eq!(b.mice[0].hp, 9 - 8);
        assert_eq!(b.clashes, 0);
        // The encore is one star smaller than the trick itself: a three-star cannon lobs 15,
        // then 9 (and a one-star toy, having nothing smaller, simply does it twice).
        let mut b = Battle::new(
            &[Member::with(Cannon, 4, Some(Trinket::Key))],
            &mice(&[MouseKind::Brute]),
        );
        b.mice[0].hp = 40;
        b.advance();
        assert_eq!(b.mice[0].hp, 40 - 15);
        b.advance();
        assert_eq!(b.mice[0].hp, 40 - 15 - 9);
        // Jack's parting BOING! gets its encore too.
        let mut b = Battle::new(
            &[Member::with(Jack, 2, Some(Trinket::Key))],
            &mice(&[MouseKind::Brute, MouseKind::Brute]),
        );
        b.mice[1].hp = 30;
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!(b.mice.last().map(|m| m.hp), Some(30 - 4 - 2));
        // A Nesting Doll holds one more doll, even in a full line.
        let line = [
            with(Doll, Trinket::Key),
            Member::new(Teddy),
            Member::new(Teddy),
            Member::new(Teddy),
            Member::new(Teddy),
        ];
        let mut b = Battle::new(&line, &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!((b.toys.len(), b.toys[0].mini, b.toys[0].spare), (5, 1, 1));
    }

    #[test]
    fn trinkets_do_what_they_say() {
        // Sword: +3 attack.
        let b = Battle::new(&[with(Soldier, Trinket::Sword)], &mice(&[MouseKind::Brute]));
        assert_eq!(b.toys[0].atk, 5);
        // Trinkets grow with the stars of the toy that carries them.
        let sizes = |t: Trinket| {
            [1u8, 2, 4].map(|copies| Battle::new(&[Member::with(Teddy, copies, Some(t))], &[]).toys[0].clone())
        };
        assert_eq!(sizes(Trinket::Sword).map(|u| u.atk), [1 + 3, 2 + 5, 4 + 7]);
        assert_eq!(sizes(Trinket::Thimble).map(|u| u.armor), [2, 3, 4]);
        // Thimble: 2 less from every hit, never less than 1.
        let mut b = Battle::new(
            &[with(Teddy, Trinket::Thimble)],
            &mice(&[MouseKind::Brute, MouseKind::Pip]),
        );
        through_clash(&mut b);
        assert_eq!(b.toys[0].hp, 6 - 2);
        b.mice[0].atk = 1;
        through_clash(&mut b);
        assert_eq!(b.toys[0].hp, 6 - 2 - 1, "never less than 1");
        // Cracker: the first blow only.
        let mut b = Battle::new(&[with(Teddy, Trinket::Cracker)], &mice(&[MouseKind::Brute]));
        b.mice[0].hp = 20;
        let evs = through_clash(&mut b);
        assert_eq!(tricks(&evs), vec!["POP!"]);
        assert_eq!(b.mice[0].hp, 20 - 9);
        through_clash(&mut b);
        assert_eq!(b.mice[0].hp, 20 - 9 - 1);
        let mut b = Battle::new(
            &[Member::with(Teddy, 4, Some(Trinket::Cracker))],
            &mice(&[MouseKind::Brute]),
        );
        b.mice[0].hp = 30;
        through_clash(&mut b);
        assert_eq!(b.mice[0].hp, 30 - 4 - 16, "a three-star toy pulls a bigger cracker");
        // Bubble Wrap: the first hit does nothing, and does not count as being hurt.
        let mut b = Battle::new(&[with(Robot, Trinket::Bubble)], &mice(&[MouseKind::Brute]));
        let evs = through_clash(&mut b);
        assert!(evs.iter().any(|e| matches!(e, BattleEvent::Popped { .. })));
        assert_eq!((b.toys[0].hp, b.toys[0].atk), (5, 2));
        // Tinsel: half again to the mouse behind.
        let mut b = Battle::new(
            &[with(Nutcracker, Trinket::Tinsel)],
            &mice(&[MouseKind::Brute, MouseKind::Mouse]),
        );
        through_clash(&mut b);
        assert_eq!(b.mice[1].hp, 3 - 2);
        // Cocoa: mends after each clash survived.
        let mut b = Battle::new(&[with(Teddy, Trinket::Cocoa)], &mice(&[MouseKind::Mouse]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!(b.toys[0].hp, 6, "mended back to full and no further");
        // ...wherever the holder stands.
        let mut b = Battle::new(
            &[Member::new(Teddy), with(Robot, Trinket::Cocoa)],
            &mice(&[MouseKind::Brute, MouseKind::Slinger]),
        );
        through_clash(&mut b);
        let evs = drain_tricks(&mut b);
        assert!(evs.iter().any(|e| matches!(e, BattleEvent::Mend { .. })));
        let mut b = Battle::new(
            &[Member::with(Teddy, 4, Some(Trinket::Cocoa))],
            &mice(&[MouseKind::Brute, MouseKind::Brute]),
        );
        b.mice[0].atk = 9;
        through_clash(&mut b);
        let evs = drain_tricks(&mut b);
        assert!(
            evs.contains(&BattleEvent::Mend {
                target: b.toys[0].id,
                amount: 5
            }),
            "a bigger mug for a bigger toy"
        );
        // Cookie: a Gingerbread Man takes the fallen toy's place.
        let mut b = Battle::new(
            &[with(Jack, Trinket::Cookie), Member::new(Soldier)],
            &mice(&[MouseKind::Brute]),
        );
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert!(b.toys[0].is_toy(Gingerbread) && b.toys[1].is_toy(Soldier));
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (3, 3));
        // ...and he is as big as the toy that carried him.
        let mut b = Battle::new(
            &[Member::with(Jack, 4, Some(Trinket::Cookie))],
            &mice(&[MouseKind::Brute]),
        );
        b.mice[0].atk = 30;
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!((b.toys[0].atk, b.toys[0].hp), (9, 9));
        // A Doll passes her Cookie inward: the Gingerbread Man comes out of the last doll.
        let mut b = Battle::new(&[with(Doll, Trinket::Cookie)], &mice(&[MouseKind::Brute]));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert!(b.toys.len() == 1 && b.toys[0].is_toy(Doll) && b.toys[0].trinket == Some(Trinket::Cookie));
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert!(b.toys.len() == 1 && b.toys[0].is_toy(Gingerbread));
    }

    #[test]
    fn what_a_fallen_toy_leaves_behind_stands_where_it_stood() {
        // The King's sweep fells the first two at once: their stand-ins keep their order.
        let line = [
            with(Soldier, Trinket::Cookie),
            Member::new(Doll),
            Member::with(Teddy, 6, None),
        ];
        let mut b = Battle::new(&line, &[Mouse::new(MouseKind::King, 20)]);
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert!(b.toys[0].is_toy(Gingerbread) && b.toys[1].is_toy(Doll) && b.toys[2].is_toy(Teddy));
    }

    #[test]
    fn slingers_pelt_the_back_toy_when_the_mouse_ahead_attacks() {
        let mut b = Battle::new(
            &plain(&[Teddy, Cannon]),
            &mice(&[MouseKind::Brute, MouseKind::Slinger, MouseKind::Slinger]),
        );
        // The cannon removes the rear slinger; the other one is right behind the rat.
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!(b.mice.len(), 2);
        // The cannon at the back took the cheese, but Teddy's hug had just toughened it up.
        assert_eq!(b.toys[1].hp, 3 + 1 - 2);
    }

    #[test]
    fn firecracker_mice_hurt_the_first_two_toys() {
        let mut b = Battle::new(
            &plain(&[Nutcracker, Soldier, Soldier]),
            &mice(&[MouseKind::Bomber, MouseKind::Brute]),
        );
        through_clash(&mut b);
        drain_tricks(&mut b);
        assert_eq!(
            b.toys[0].hp,
            4 - 2 - 2 + 1,
            "bitten, banged, then cheered by the knockout"
        );
        assert_eq!(b.toys[1].hp, 3 - 2);
        assert_eq!(b.toys[2].hp, 3);
    }

    #[test]
    fn the_king_sweeps_two_toys_and_whistles_up_pips() {
        let line = [
            Member::with(Teddy, MAX_COPIES_T, None),
            Member::with(Nutcracker, MAX_COPIES_T, None),
        ];
        let mut b = Battle::new(&line, &mice(&[MouseKind::King, MouseKind::Pip, MouseKind::Pip]));
        let evs = through_clash(&mut b);
        assert!(
            evs.iter()
                .filter(|e| matches!(
                    e,
                    BattleEvent::Hit {
                        style: Style::Sweep,
                        ..
                    }
                ))
                .count()
                == 2
        );
        let spare = b.mice[0].spare;
        assert!(spare >= 3);
        // Knock out a Pip-squeak at the back: the King whistles up another right behind himself.
        b.mice[2].hp = 0;
        b.settle();
        let evs = drain_tricks(&mut b);
        assert!(tricks(&evs).contains(&"To me, Pip-squeaks!"));
        assert_eq!(b.mice.len(), 3);
        assert!(b.mice[0].is_mouse(MouseKind::King) && b.mice[1].is_mouse(MouseKind::Pip));
        assert_eq!(b.mice[0].spare, spare - 1);
        // He only has so many, so the battle ends.
        assert!(b.play_out());
        assert!(b.clashes < 60);
    }

    const MAX_COPIES_T: u8 = crate::units::MAX_COPIES;

    #[test]
    fn lines_never_overflow() {
        let line = [
            with(Doll, Trinket::Key),
            with(Jack, Trinket::Cookie),
            Member::new(Horse),
            Member::new(Angel),
            with(Doll, Trinket::Key),
        ];
        let mut b = Battle::new(
            &line,
            &mice(&[
                MouseKind::King,
                MouseKind::Pip,
                MouseKind::Pip,
                MouseKind::Pip,
                MouseKind::Pip,
                MouseKind::Pip,
                MouseKind::Pip,
            ]),
        );
        while b.advance().is_some() {
            assert!(b.toys.len() <= LINE_CAP && b.mice.len() <= MOUSE_CAP);
        }
    }

    #[test]
    fn every_battle_ends() {
        // Every pairing of toys with every trinket against awkward waves: nothing loops forever.
        let waves = [
            mice(&[
                MouseKind::King,
                MouseKind::Slinger,
                MouseKind::Bomber,
                MouseKind::Shield,
            ]),
            mice(&[MouseKind::Pip; 7]),
            vec![Mouse::new(MouseKind::Brute, 20), Mouse::new(MouseKind::Shield, 20)],
        ];
        for a in ToyKind::ALL {
            for b in ToyKind::ALL {
                for t in Trinket::ALL {
                    let line = [
                        Member::with(a, 4, Some(t)),
                        Member::with(b, 2, Some(t)),
                        Member::with(a, 1, None),
                    ];
                    for wave in &waves {
                        let mut battle = Battle::new(&line, wave);
                        let mut moments = 0;
                        while battle.advance().is_some() {
                            moments += 1;
                            assert!(moments < 2000, "{a:?} {b:?} {t:?} never ends");
                        }
                        assert!(battle.clashes < CLASH_LIMIT, "{a:?} {b:?} {t:?} ran to the limit");
                    }
                }
            }
        }
    }

    #[test]
    fn every_moment_shows_something() {
        let line = [
            with(Teddy, Trinket::Cocoa),
            Member::new(Soldier),
            with(Jack, Trinket::Key),
            Member::new(Angel),
            Member::new(Doll),
        ];
        let wave = mice(&[
            MouseKind::Shield,
            MouseKind::Slinger,
            MouseKind::Bomber,
            MouseKind::Brute,
            MouseKind::Pip,
        ]);
        let mut b = Battle::new(&line, &wave);
        while b.advance().is_some() {
            assert!(!b.drain_events().is_empty());
        }
    }
}
