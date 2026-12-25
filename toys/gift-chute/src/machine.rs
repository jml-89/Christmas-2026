//! The contraption: parts, levels and a running machine built on the rigid-body engine.
//!
//! A [`Machine`] is assembled from a level and the player's parts. In build mode it just sits
//! there (it doubles as the overlap checker and the thing the renderer draws); pressing GO
//! steps it. Given the same layout it always plays out exactly the same way.

use glam::Vec2;

use crate::phys::{Body, Geom, Hinge, Rot, Shape, World};

pub const BOARD_W: f32 = 8.0;
pub const BOARD_H: f32 = 9.0;
/// Parts snap to this fine grid, and turn in steps of 15 degrees.
pub const SNAP: f32 = 0.25;
pub const ROT_STEPS: i32 = 24;
pub const STEP_DT: f32 = 1.0 / 240.0;

pub const SACK_INNER_HALF: f32 = 0.55;
pub const SACK_HEIGHT: f32 = 0.9;
pub const SEESAW_TILT: f32 = 0.35;
pub const FAN_REACH: f32 = 3.6;
pub const FAN_HALF_WIDTH: f32 = 0.5;
const FAN_PUSH: f32 = 16.0;
const JACK_LAUNCH: f32 = 9.5;
const JACK_COOLDOWN: f32 = 0.5;
const BELT_SPEED: f32 = 2.2;
/// A bauble closing on something hard faster than this shatters.
pub const BAUBLE_BREAK_SPEED: f32 = 5.0;
const TIME_LIMIT: f32 = 45.0;

const TAG_SOFT: u32 = 1;
const TAG_JACK: u32 = 2;
const TAG_BOUNCY: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Plank,
    Peg,
    Trampoline,
    Conveyor,
    Fan,
    JackBox,
    Seesaw,
    Snowball,
    Balloon,
    Nutcracker,
    Crate,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Plank,
        Kind::Peg,
        Kind::Trampoline,
        Kind::Conveyor,
        Kind::Fan,
        Kind::JackBox,
        Kind::Seesaw,
        Kind::Snowball,
        Kind::Balloon,
        Kind::Nutcracker,
        Kind::Crate,
    ];

    pub fn index(self) -> usize {
        Kind::ALL.iter().position(|k| *k == self).unwrap()
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Plank => "Plank",
            Kind::Peg => "Peg",
            Kind::Trampoline => "Trampoline",
            Kind::Conveyor => "Conveyor",
            Kind::Fan => "Fan",
            Kind::JackBox => "Jack-in-the-box",
            Kind::Seesaw => "Seesaw",
            Kind::Snowball => "Snowball",
            Kind::Balloon => "Balloon",
            Kind::Nutcracker => "Nutcracker",
            Kind::Crate => "Crate",
        }
    }

    /// One line on what it does, shown when the part is picked up.
    pub fn blurb(self) -> &'static str {
        match self {
            Kind::Plank => "Plank: a fixed ramp or shelf. Turn it to any angle.",
            Kind::Peg => "Peg: a fixed bumper to knock things off course.",
            Kind::Trampoline => "Trampoline: bounces things back nearly as hard as they land.",
            Kind::Conveyor => "Conveyor: carries whatever sits on it. Flip it to reverse the belt.",
            Kind::Fan => "Fan: blows things along its arrow. Light things fly furthest.",
            Kind::JackBox => "Jack-in-the-box: punches whatever lands on its lid, the way it points.",
            Kind::Seesaw => "Seesaw: drop something heavy on the high end to fling what's on the low end.",
            Kind::Snowball => "Snowball: heavy. Falls when you press GO and shoves things about.",
            Kind::Balloon => "Balloon: floats up when you press GO, nudging things from below.",
            Kind::Nutcracker => "Nutcracker: stands until something knocks it over, domino style.",
            Kind::Crate => "Crate: a weight that falls, slides and stacks.",
        }
    }

    pub fn rotatable(self) -> bool {
        matches!(self, Kind::Plank | Kind::Trampoline | Kind::Conveyor | Kind::Fan | Kind::JackBox)
    }

    pub fn flippable(self) -> bool {
        matches!(self, Kind::Conveyor | Kind::Seesaw)
    }

    /// Does it move once the machine runs?
    pub fn is_loose(self) -> bool {
        matches!(self, Kind::Snowball | Kind::Balloon | Kind::Nutcracker | Kind::Crate)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub kind: Kind,
    pub pos: Vec2,
    /// Turned anticlockwise by this many 15 degree steps.
    pub rot: i32,
    pub flip: bool,
}

impl Part {
    pub const fn new(kind: Kind, x: f32, y: f32) -> Part {
        Part { kind, pos: Vec2::new(x, y), rot: 0, flip: false }
    }

    pub const fn rot(mut self, steps: i32) -> Part {
        self.rot = steps;
        self
    }

    pub const fn flipped(mut self) -> Part {
        self.flip = true;
        self
    }

    pub fn angle(&self) -> f32 {
        self.rot.rem_euclid(ROT_STEPS) as f32 * (std::f32::consts::TAU / ROT_STEPS as f32)
    }

    /// Snap to the placement grid and keep the centre on the board.
    pub fn snapped(mut self) -> Part {
        let snap = |v: f32, max: f32| ((v / SNAP).round() * SNAP).clamp(SNAP, max - SNAP);
        self.pos = Vec2::new(snap(self.pos.x, BOARD_W), snap(self.pos.y, BOARD_H));
        self.rot = self.rot.rem_euclid(ROT_STEPS);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CargoKind {
    /// A round present: rolls anywhere.
    Present,
    /// A square parcel: slides and tumbles, will not roll.
    Parcel,
    /// A glass bauble: light, and shatters on a hard knock.
    Bauble,
}

impl CargoKind {
    pub fn name(self) -> &'static str {
        match self {
            CargoKind::Present => "present",
            CargoKind::Parcel => "parcel",
            CargoKind::Bauble => "bauble",
        }
    }
}

/// A solid block of the level, by its lower-left corner and size.
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug)]
pub struct Level {
    pub name: &'static str,
    pub hint: &'static str,
    pub walls: &'static [Wall],
    /// Parts bolted in place by the level.
    pub fixed: &'static [Part],
    pub cargo: &'static [(CargoKind, f32, f32)],
    /// Bottom centre of Santa's sack.
    pub sack: (f32, f32),
    pub bells: &'static [(f32, f32)],
    pub tray: &'static [(Kind, u8)],
    /// Parts allowed for the third star.
    pub par: u8,
    /// One way to do it, for demos, hints and tests.
    pub solution: &'static [Part],
}

impl Level {
    pub fn storage_key(&self) -> String {
        format!("gift-chute.v2.stars.{}", self.name.to_lowercase().replace(' ', "-"))
    }
}

/// What a body is, for drawing and for the rules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Frame,
    Wall(usize),
    Sack,
    /// The body of a part (for a seesaw, its stand).
    Part(Kind),
    SeesawPlank,
    Cargo(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Actor {
    pub body: usize,
    pub role: Role,
    /// Index into the machine's part list (level parts first, then the player's).
    pub part: Option<usize>,
    /// Rough radius, for ringing bells.
    pub reach: f32,
    /// How hard a fan pushes it.
    sail: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Two things knocked together at `speed`.
    Thud { pos: Vec2, speed: f32, soft: bool },
    Bounce { pos: Vec2, speed: f32 },
    /// The jack-in-the-box at part index `part` went off.
    Jack { part: usize, pos: Vec2 },
    Bell { index: usize },
    Shatter { pos: Vec2 },
    /// Cargo `index` dropped into the sack.
    Sacked { index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Won,
    /// A bauble broke.
    Broken,
    /// Everything stopped moving with gifts still out.
    Settled,
    TimedOut,
}

#[derive(Clone, Debug)]
pub struct Machine {
    pub world: World,
    pub actors: Vec<Actor>,
    pub parts: Vec<Part>,
    /// How many of `parts` belong to the level.
    pub fixed_count: usize,
    pub cargo_bodies: Vec<usize>,
    pub cargo_kinds: Vec<CargoKind>,
    pub in_sack: Vec<bool>,
    pub bells: Vec<Vec2>,
    pub rung: Vec<bool>,
    pub sack: Vec2,
    pub time: f32,
    pub outcome: Option<Outcome>,
    pub events: Vec<Event>,
    /// Seconds since each jack-in-the-box fired, by part index.
    pub jack_age: Vec<f32>,
    still_for: f32,
    won_for: f32,
}

fn rect(half_w: f32, half_h: f32) -> Geom {
    Geom::rect(Vec2::ZERO, Vec2::new(half_w, half_h), Rot::IDENTITY)
}

impl Machine {
    pub fn new(level: &Level, placed: &[Part]) -> Machine {
        let mut m = Machine {
            world: World::new(),
            actors: Vec::new(),
            parts: level.fixed.iter().chain(placed).copied().collect(),
            fixed_count: level.fixed.len(),
            cargo_bodies: Vec::new(),
            cargo_kinds: level.cargo.iter().map(|c| c.0).collect(),
            in_sack: vec![false; level.cargo.len()],
            bells: level.bells.iter().map(|(x, y)| Vec2::new(*x, *y)).collect(),
            rung: vec![false; level.bells.len()],
            sack: Vec2::new(level.sack.0, level.sack.1),
            time: 0.0,
            outcome: None,
            events: Vec::new(),
            jack_age: Vec::new(),
            still_for: 0.0,
            won_for: 0.0,
        };
        m.jack_age = vec![10.0; m.parts.len()];

        // The frame: floor, side walls and ceiling, just outside the board.
        let (w, h) = (BOARD_W, BOARD_H);
        let frame = vec![
            Shape::new(Geom::rect(Vec2::new(w * 0.5, -0.5), Vec2::new(w * 0.5 + 1.0, 0.5), Rot::IDENTITY)),
            Shape::new(Geom::rect(Vec2::new(w * 0.5, h + 0.5), Vec2::new(w * 0.5 + 1.0, 0.5), Rot::IDENTITY)),
            Shape::new(Geom::rect(Vec2::new(-0.5, h * 0.5), Vec2::new(0.5, h * 0.5), Rot::IDENTITY)),
            Shape::new(Geom::rect(Vec2::new(w + 0.5, h * 0.5), Vec2::new(0.5, h * 0.5), Rot::IDENTITY)),
        ];
        m.push(Body::fixed(Vec2::ZERO, 0.0, frame), Role::Frame, None, 0.0, 0.0);

        for (i, wall) in level.walls.iter().enumerate() {
            let half = Vec2::new(wall.w, wall.h) * 0.5;
            let body = Body::fixed(
                Vec2::new(wall.x, wall.y) + half,
                0.0,
                vec![Shape::new(rect(half.x, half.y)).friction(0.6)],
            );
            m.push(body, Role::Wall(i), None, 0.0, 0.0);
        }

        // Santa's sack: an open-topped pocket of soft cloth.
        let cloth = |geom| Shape::new(geom).friction(0.9).restitution(0.0).tag(TAG_SOFT);
        let outer = SACK_INNER_HALF + 0.05;
        let sack = vec![
            cloth(Geom::rect(Vec2::new(-outer, SACK_HEIGHT * 0.5), Vec2::new(0.05, SACK_HEIGHT * 0.5), Rot::IDENTITY)),
            cloth(Geom::rect(Vec2::new(outer, SACK_HEIGHT * 0.5), Vec2::new(0.05, SACK_HEIGHT * 0.5), Rot::IDENTITY)),
            cloth(Geom::rect(Vec2::new(0.0, 0.05), Vec2::new(outer + 0.05, 0.05), Rot::IDENTITY)),
        ];
        m.push(Body::fixed(m.sack, 0.0, sack), Role::Sack, None, 0.0, 0.0);

        for i in 0..m.parts.len() {
            m.add_part(i);
        }

        for (i, (kind, x, y)) in level.cargo.iter().enumerate() {
            let pos = Vec2::new(*x, *y);
            let (body, reach, sail) = match kind {
                CargoKind::Present => (
                    Body::dynamic(pos, 0.0, vec![Shape::new(Geom::circle(Vec2::ZERO, 0.25)).friction(0.35).restitution(0.25)], 1.0),
                    0.25,
                    1.0,
                ),
                CargoKind::Parcel => (
                    Body::dynamic(pos, 0.0, vec![Shape::new(rect(0.24, 0.24)).friction(0.45).restitution(0.1)], 1.0),
                    0.24,
                    0.8,
                ),
                CargoKind::Bauble => (
                    Body::dynamic(pos, 0.0, vec![Shape::new(Geom::circle(Vec2::ZERO, 0.22)).friction(0.6).restitution(0.3)], 0.6),
                    0.22,
                    1.6,
                ),
            };
            let id = m.push(body, Role::Cargo(i), None, reach, sail);
            m.cargo_bodies.push(id);
        }
        m
    }

    fn push(&mut self, body: Body, role: Role, part: Option<usize>, reach: f32, sail: f32) -> usize {
        let id = self.world.add(body);
        self.actors.push(Actor { body: id, role, part, reach, sail });
        id
    }

    fn add_part(&mut self, index: usize) {
        let part = self.parts[index];
        let (pos, angle) = (part.pos, part.angle());
        let role = Role::Part(part.kind);
        let some = Some(index);
        match part.kind {
            Kind::Plank => {
                let body = Body::fixed(pos, angle, vec![Shape::new(rect(1.0, 0.08)).friction(0.6).restitution(0.15)]);
                self.push(body, role, some, 0.0, 0.0);
            }
            Kind::Peg => {
                let body = Body::fixed(pos, 0.0, vec![Shape::new(Geom::circle(Vec2::ZERO, 0.15)).restitution(0.3)]);
                self.push(body, role, some, 0.0, 0.0);
            }
            Kind::Trampoline => {
                let shape = Shape::new(rect(0.6, 0.1)).restitution(0.88).tag(TAG_SOFT | TAG_BOUNCY);
                self.push(Body::fixed(pos, angle, vec![shape]), role, some, 0.0, 0.0);
            }
            Kind::Conveyor => {
                let belt = if part.flip { -BELT_SPEED } else { BELT_SPEED };
                let mk = |geom| Shape::new(geom).friction(0.9).restitution(0.0).belt(belt);
                let shapes = vec![
                    mk(rect(0.86, 0.14)),
                    mk(Geom::circle(Vec2::new(-0.86, 0.0), 0.14)),
                    mk(Geom::circle(Vec2::new(0.86, 0.0), 0.14)),
                ];
                self.push(Body::fixed(pos, angle, shapes), role, some, 0.0, 0.0);
            }
            Kind::Fan => {
                let body = Body::fixed(pos, angle, vec![Shape::new(rect(0.3, 0.35))]);
                self.push(body, role, some, 0.0, 0.0);
            }
            Kind::JackBox => {
                let body = Body::fixed(pos, angle, vec![Shape::new(rect(0.3, 0.3)).restitution(0.0).tag(TAG_JACK)]);
                self.push(body, role, some, 0.0, 0.0);
            }
            Kind::Seesaw => {
                let group = 100 + index as u32;
                let stand = Geom::poly(vec![Vec2::new(-0.3, -0.5), Vec2::new(0.3, -0.5), Vec2::new(0.0, -0.08)]);
                let mut base = Body::fixed(pos, 0.0, vec![Shape::new(stand)]);
                base.group = group;
                let base_id = self.push(base, role, some, 0.0, 0.0);
                let tilt = if part.flip { SEESAW_TILT } else { -SEESAW_TILT };
                // End stops keep whatever is riding the low end from rolling off.
                let wood = |geom| Shape::new(geom).friction(0.7).restitution(0.0);
                let stop = |x: f32| Geom::rect(Vec2::new(x, 0.14), Vec2::new(0.05, 0.14), Rot::IDENTITY);
                let shapes = vec![wood(rect(1.2, 0.06)), wood(stop(-1.15)), wood(stop(1.15))];
                let mut plank = Body::dynamic(pos, tilt, shapes, 0.7);
                plank.group = group;
                plank.ang_damp = 0.6;
                let plank_id = self.push(plank, Role::SeesawPlank, some, 0.5, 0.2);
                self.world.hinges.push(Hinge::new(base_id, plank_id, Vec2::ZERO, Vec2::ZERO, Some((-SEESAW_TILT, SEESAW_TILT))));
            }
            Kind::Snowball => {
                let shape = Shape::new(Geom::circle(Vec2::ZERO, 0.3)).friction(0.6).restitution(0.05);
                self.push(Body::dynamic(pos, 0.0, vec![shape], 3.0), role, some, 0.3, 0.35);
            }
            Kind::Balloon => {
                let shape = Shape::new(Geom::circle(Vec2::ZERO, 0.34)).friction(0.4).restitution(0.4).tag(TAG_SOFT);
                let mut body = Body::dynamic(pos, 0.0, vec![shape], 0.4);
                body.gravity_scale = -0.9;
                body.lin_damp = 1.2;
                body.ang_damp = 2.0;
                self.push(body, role, some, 0.34, 3.0);
            }
            Kind::Nutcracker => {
                let shape = Shape::new(rect(0.11, 0.45)).friction(0.4).restitution(0.0);
                self.push(Body::dynamic(pos, 0.0, vec![shape], 1.0), role, some, 0.11, 0.6);
            }
            Kind::Crate => {
                let shape = Shape::new(rect(0.3, 0.3)).friction(0.5).restitution(0.05);
                self.push(Body::dynamic(pos, 0.0, vec![shape], 1.2), role, some, 0.3, 0.35);
            }
        }
    }

    pub fn player_parts(&self) -> &[Part] {
        &self.parts[self.fixed_count..]
    }

    /// For each part (level parts included), is it overlapping something or poking off the
    /// board? Only meaningful before the machine has been stepped.
    pub fn conflicts(&self) -> Vec<bool> {
        let mut bad = vec![false; self.parts.len()];
        for (i, a) in self.actors.iter().enumerate() {
            for b in &self.actors[i + 1..] {
                if a.part.is_none() && b.part.is_none() || a.part == b.part {
                    continue;
                }
                if self.world.penetration(a.body, b.body).is_some_and(|d| d < -0.005) {
                    for p in [a.part, b.part].into_iter().flatten() {
                        bad[p] = true;
                    }
                }
            }
        }
        bad
    }

    /// Is the centre of `p` inside the sack?
    pub fn point_in_sack(&self, p: Vec2) -> bool {
        (p.x - self.sack.x).abs() < SACK_INNER_HALF && p.y > self.sack.y && p.y < self.sack.y + SACK_HEIGHT
    }

    pub fn bells_rung(&self) -> usize {
        self.rung.iter().filter(|r| **r).count()
    }

    /// Advance one fixed step. Events from the step are left in `self.events`.
    pub fn step(&mut self) {
        self.events.clear();
        if self.outcome.is_some() {
            return;
        }
        let dt = STEP_DT;
        self.time += dt;
        for age in &mut self.jack_age {
            *age += dt;
        }

        // Fans push everything in their stream, hardest up close.
        for fan in &self.actors {
            if fan.role != Role::Part(Kind::Fan) {
                continue;
            }
            let fb = &self.world.bodies[fan.body];
            let dir = fb.rot.apply(Vec2::X);
            let mouth = fb.pos + dir * 0.3;
            for other in &self.actors {
                if other.sail <= 0.0 {
                    continue;
                }
                let d = self.world.bodies[other.body].pos - mouth;
                let along = d.dot(dir);
                let across = d.x * dir.y - d.y * dir.x;
                if along <= 0.0 || along >= FAN_REACH || across.abs() >= FAN_HALF_WIDTH + other.reach {
                    continue;
                }
                let push = FAN_PUSH * other.sail * (1.0 - along / FAN_REACH);
                let body = &mut self.world.bodies[other.body];
                if body.alive {
                    body.vel += dir * (push * dt);
                }
            }
        }

        // The sack's cloth soaks up speed.
        for (i, id) in self.cargo_bodies.iter().enumerate() {
            let body = &mut self.world.bodies[*id];
            let inside = body.alive
                && (body.pos.x - self.sack.x).abs() < SACK_INNER_HALF
                && body.pos.y > self.sack.y
                && body.pos.y < self.sack.y + SACK_HEIGHT;
            if inside {
                body.vel *= 1.0 / (1.0 + dt * 8.0);
                body.omega *= 1.0 / (1.0 + dt * 8.0);
            }
            if inside && !self.in_sack[i] {
                self.events.push(Event::Sacked { index: i });
            }
            self.in_sack[i] = inside;
        }

        self.world.step(dt);

        // React to what touched what.
        let touches = std::mem::take(&mut self.world.touches);
        for t in &touches {
            let tags = t.tag_a | t.tag_b;
            for (me, other, my_tag, sign) in [(t.a, t.b, t.tag_a, 1.0), (t.b, t.a, t.tag_b, -1.0)] {
                if my_tag & TAG_JACK == 0 {
                    continue;
                }
                let Some(part) = self.actors[me].part else { continue };
                let jack = &self.world.bodies[me];
                let axis = jack.rot.apply(Vec2::Y);
                // Only the lid is live.
                if (t.normal * sign).dot(axis) < 0.7 || self.jack_age[part] < JACK_COOLDOWN {
                    continue;
                }
                let target = &mut self.world.bodies[other];
                if !target.is_dynamic() {
                    continue;
                }
                let heft = (0.2 / target.mass).sqrt().clamp(0.55, 1.0);
                let sideways = target.vel - axis * target.vel.dot(axis);
                target.vel = axis * (JACK_LAUNCH * heft) + sideways * 0.25;
                self.jack_age[part] = 0.0;
                self.events.push(Event::Jack { part, pos: t.point });
            }
            if t.approach > 1.2 {
                if tags & TAG_BOUNCY != 0 {
                    self.events.push(Event::Bounce { pos: t.point, speed: t.approach });
                } else {
                    self.events.push(Event::Thud { pos: t.point, speed: t.approach, soft: tags & TAG_SOFT != 0 });
                }
            }
            if t.approach > BAUBLE_BREAK_SPEED && tags & TAG_SOFT == 0 {
                for id in [t.a, t.b] {
                    if let Role::Cargo(c) = self.actors[id].role {
                        if self.cargo_kinds[c] == CargoKind::Bauble && self.world.bodies[id].alive {
                            self.world.bodies[id].alive = false;
                            self.events.push(Event::Shatter { pos: self.world.bodies[id].pos });
                            self.outcome = Some(Outcome::Broken);
                        }
                    }
                }
            }
        }
        self.world.touches = touches;

        // Anything that moves can ring a bell.
        for (i, bell) in self.bells.iter().enumerate() {
            if self.rung[i] {
                continue;
            }
            let hit = self.actors.iter().any(|a| {
                let b = &self.world.bodies[a.body];
                a.reach > 0.0 && b.alive && b.is_dynamic() && (b.pos - *bell).length() < a.reach + 0.2
            });
            if hit {
                self.rung[i] = true;
                self.events.push(Event::Bell { index: i });
            }
        }

        if self.outcome.is_some() {
            return;
        }
        let delivered = self
            .cargo_bodies
            .iter()
            .zip(&self.in_sack)
            .all(|(id, inside)| *inside && self.world.bodies[*id].vel.length() < 1.0);
        self.won_for = if delivered { self.won_for + dt } else { 0.0 };
        let moving = self
            .world
            .bodies
            .iter()
            .any(|b| b.alive && b.is_dynamic() && (b.vel.length() > 0.06 || b.omega.abs() > 0.15));
        self.still_for = if moving { 0.0 } else { self.still_for + dt };
        if self.won_for > 0.3 {
            self.outcome = Some(Outcome::Won);
        } else if self.still_for > 1.2 {
            self.outcome = Some(Outcome::Settled);
        } else if self.time > TIME_LIMIT {
            self.outcome = Some(Outcome::TimedOut);
        }
    }

    /// Run to the end and report how it went.
    pub fn run_to_end(&mut self) -> Outcome {
        loop {
            self.step();
            if let Some(o) = self.outcome {
                return o;
            }
        }
    }
}

/// Stars for a finished run: one for delivering, one for every bell, one for staying on par.
pub fn stars(level: &Level, machine: &Machine) -> u8 {
    if machine.outcome != Some(Outcome::Won) {
        return 0;
    }
    let bells = machine.rung.iter().all(|r| *r);
    let par = machine.player_parts().len() <= level.par as usize;
    1 + bells as u8 + par as u8
}

/// Nudge `part` to the nearest grid spot where it fits among `placed` on `level`, searching
/// outwards up to `radius`. `None` if there is nowhere close.
pub fn nearest_free(level: &Level, placed: &[Part], part: Part, radius: f32) -> Option<Part> {
    let base = part.snapped();
    let steps = (radius / SNAP).round() as i32;
    let mut offsets: Vec<(i32, i32)> = (-steps..=steps).flat_map(|x| (-steps..=steps).map(move |y| (x, y))).collect();
    offsets.sort_by_key(|(x, y)| (x * x + y * y, *y, *x));
    let mut layout = placed.to_vec();
    layout.push(base);
    let idx = level.fixed.len() + placed.len();
    for (dx, dy) in offsets {
        let mut cand = base;
        cand.pos += Vec2::new(dx as f32, dy as f32) * SNAP;
        let cand = cand.snapped();
        if (cand.pos - base.pos).length() > radius + 1e-3 {
            continue;
        }
        *layout.last_mut().unwrap() = cand;
        if !Machine::new(level, &layout).conflicts()[idx] {
            return Some(cand);
        }
    }
    None
}
