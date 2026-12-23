use engine::sim::Rng;
use glam::{Vec2, Vec3};

use crate::forts::{BlockMaterial, BlockSpec, FortId};

pub const GRAVITY: f32 = 12.2;
pub const CATAPULT_PIVOT: Vec2 = Vec2::new(-10.8, 0.95);
pub const LAUNCH_ORIGIN: Vec2 = Vec2::new(-10.2, 2.35);

pub const SNOWBALL_RADIUS: f32 = 0.42;
pub const SNOWBALL_MASS: f32 = 5.8;
pub const BOMB_RADIUS: f32 = 0.38;
pub const BOMB_MASS: f32 = 4.2;

pub const ELF_RADIUS: f32 = 0.34;
pub const ELF_MASS: f32 = 1.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmmoKind {
    Snowball,
    OrnamentBomb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaunchCommand {
    pub angle_rad: f32,
    pub power: f32,
    pub ammo: AmmoKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiegePhase {
    Aiming,
    InFlight,
    Settling,
    Victory,
    OutOfAmmo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SiegeEvent {
    CatapultFired { ammo: AmmoKind },
    BlockImpact { pos: Vec2, intensity: f32, icy: bool },
    BlockBroken { pos: Vec2, material: BlockMaterial },
    Explosion { pos: Vec2, radius: f32 },
    ElfKnocked { elf_id: usize, pos: Vec2 },
    Victory { bonus: u32 },
    OutOfAmmo,
}

#[derive(Clone, Debug)]
pub struct Projectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub radius: f32,
    pub mass: f32,
    pub inv_mass: f32,
    pub ammo: AmmoKind,
    pub active: bool,
    pub impacted: bool,
    pub age: f32,
}

impl Projectile {
    fn from_launch(cmd: LaunchCommand) -> Self {
        let power = cmd.power.clamp(0.0, 1.0);
        let speed = 10.6 + power * 10.2;
        let dir = Vec2::new(cmd.angle_rad.cos(), cmd.angle_rad.sin());
        let (radius, mass) = match cmd.ammo {
            AmmoKind::Snowball => (SNOWBALL_RADIUS, SNOWBALL_MASS),
            AmmoKind::OrnamentBomb => (BOMB_RADIUS, BOMB_MASS),
        };
        Self {
            pos: LAUNCH_ORIGIN,
            vel: dir * speed,
            angle: 0.0,
            ang_vel: -4.5 - power * 5.0,
            radius,
            mass,
            inv_mass: 1.0 / mass,
            ammo: cmd.ammo,
            active: true,
            impacted: false,
            age: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BlockBody {
    pub id: usize,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub half: Vec2,
    pub material: BlockMaterial,
    pub mass: f32,
    pub inv_mass: f32,
    pub inv_inertia: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub destroyed: bool,
    pub awake: bool,
}

impl BlockBody {
    fn from_spec(id: usize, spec: BlockSpec) -> Self {
        let area = (spec.w * spec.h).max(0.1);
        let (density, hp) = match spec.material {
            BlockMaterial::Gingerbread => (2.0, 56.0),
            BlockMaterial::Ice => (1.35, 22.0),
            BlockMaterial::CandyBeam => (1.75, 44.0),
            BlockMaterial::OrnamentKeg => (1.5, 11.0),
        };
        let mass = (area * density).clamp(0.8, 6.5);
        let inertia = mass * (spec.w * spec.w + spec.h * spec.h) / 12.0;
        Self {
            id,
            pos: Vec2::new(spec.x, spec.y),
            vel: Vec2::ZERO,
            angle: 0.0,
            ang_vel: 0.0,
            half: Vec2::new(spec.w * 0.5, spec.h * 0.5),
            material: spec.material,
            mass,
            inv_mass: 1.0 / mass,
            inv_inertia: 1.0 / inertia.max(0.05),
            hp,
            max_hp: hp,
            destroyed: false,
            awake: false,
        }
    }

    pub fn friction(&self) -> f32 {
        match self.material {
            BlockMaterial::Ice => 0.24,
            BlockMaterial::Gingerbread => 0.62,
            BlockMaterial::CandyBeam => 0.55,
            BlockMaterial::OrnamentKeg => 0.50,
        }
    }

    fn axes(&self) -> (Vec2, Vec2) {
        let (s, c) = self.angle.sin_cos();
        (Vec2::new(c, s), Vec2::new(-s, c))
    }

    fn world_corners(&self) -> [Vec2; 4] {
        let (ax, ay) = self.axes();
        let ex = ax * self.half.x;
        let ey = ay * self.half.y;
        [
            self.pos - ex - ey,
            self.pos + ex - ey,
            self.pos + ex + ey,
            self.pos - ex + ey,
        ]
    }

    fn velocity_at(&self, pt: Vec2) -> Vec2 {
        let r = pt - self.pos;
        self.vel + Vec2::new(-self.ang_vel * r.y, self.ang_vel * r.x)
    }

    fn apply_impulse(&mut self, j: Vec2, pt: Vec2) {
        let r = pt - self.pos;
        self.vel += j * self.inv_mass;
        self.ang_vel += cross2(r, j) * self.inv_inertia;
    }

    pub fn damage_ratio(&self) -> f32 {
        (1.0 - (self.hp / self.max_hp).clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug)]
pub struct ElfTarget {
    pub id: usize,
    pub name: &'static str,
    pub archetype: u8,
    pub home_pos: Vec2,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub radius: f32,
    pub knocked: bool,
    pub awake: bool,
    pub idle_phase: f32,
}

#[derive(Clone, Debug)]
pub struct SiegeSim {
    pub fort: FortId,
    pub phase: SiegePhase,
    pub blocks: Vec<BlockBody>,
    pub elves: Vec<ElfTarget>,
    pub projectile: Option<Projectile>,
    pub shots_left: u8,
    pub shots_fired: u8,
    pub score: u32,
    pub elapsed: f32,
    pub catapult_arm_anim: f32,
    settle_timer: f32,
    flight_timer: f32,
    pending_blasts: Vec<(Vec2, f32, f32)>,
    events: Vec<SiegeEvent>,
    rng: Rng,
}

impl SiegeSim {
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            fort: FortId::GingerbreadGate,
            phase: SiegePhase::Aiming,
            blocks: Vec::new(),
            elves: Vec::new(),
            projectile: None,
            shots_left: 4,
            shots_fired: 0,
            score: 0,
            elapsed: 0.0,
            catapult_arm_anim: 0.0,
            settle_timer: 0.0,
            flight_timer: 0.0,
            pending_blasts: Vec::new(),
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.load_fort(FortId::GingerbreadGate);
        sim
    }

    pub fn load_fort(&mut self, fort: FortId) {
        self.fort = fort;
        self.phase = SiegePhase::Aiming;
        self.projectile = None;
        self.shots_left = fort.shot_limit();
        self.shots_fired = 0;
        self.score = 0;
        self.settle_timer = 0.0;
        self.flight_timer = 0.0;
        self.catapult_arm_anim = 0.0;
        self.pending_blasts.clear();
        self.events.clear();

        let bp = fort.blueprint();
        self.blocks = bp
            .blocks
            .into_iter()
            .enumerate()
            .map(|(i, spec)| BlockBody::from_spec(i, spec))
            .collect();

        self.elves = bp
            .elves
            .into_iter()
            .enumerate()
            .map(|(i, spawn)| {
                let p = Vec2::new(spawn.x, spawn.y + ELF_RADIUS);
                ElfTarget {
                    id: i,
                    name: spawn.name,
                    archetype: spawn.archetype,
                    home_pos: p,
                    pos: p,
                    vel: Vec2::ZERO,
                    angle: 0.0,
                    ang_vel: 0.0,
                    radius: ELF_RADIUS,
                    knocked: false,
                    awake: false,
                    idle_phase: self.rng.range_f32(0.0, std::f32::consts::TAU),
                }
            })
            .collect();
    }

    pub fn remaining_elves(&self) -> usize {
        self.elves.iter().filter(|e| !e.knocked).count()
    }

    pub fn drain_events(&mut self) -> Vec<SiegeEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn fire(&mut self, cmd: LaunchCommand) -> bool {
        if self.phase != SiegePhase::Aiming || self.shots_left == 0 {
            return false;
        }
        self.shots_left -= 1;
        self.shots_fired += 1;
        self.projectile = Some(Projectile::from_launch(cmd));
        self.phase = SiegePhase::InFlight;
        self.flight_timer = 0.0;
        self.settle_timer = 0.0;
        self.catapult_arm_anim = 1.0;
        self.events.push(SiegeEvent::CatapultFired { ammo: cmd.ammo });
        true
    }

    /// Optional mid-air detonation when the player taps while an Ornament Bomb is in flight!
    pub fn detonate_active_bomb(&mut self) -> bool {
        let Some(proj) = self.projectile.as_mut() else {
            return false;
        };
        if !proj.active || proj.ammo != AmmoKind::OrnamentBomb {
            return false;
        }
        let pos = proj.pos;
        proj.active = false;
        self.pending_blasts.push((pos, 4.1, 30.0));
        self.phase = SiegePhase::Settling;
        true
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        if self.catapult_arm_anim > 0.0 {
            self.catapult_arm_anim = (self.catapult_arm_anim - dt * 2.4).max(0.0);
        }

        let sub_dt = dt * 0.5;
        for _ in 0..2 {
            self.process_pending_blasts();
            self.integrate_bodies(sub_dt);
            for _ in 0..5 {
                self.resolve_block_ground();
                self.resolve_block_block();
                self.resolve_projectile_collisions();
                self.resolve_elf_collisions();
            }
            self.cleanup_destroyed_blocks();
        }

        if matches!(self.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            self.flight_timer += dt;

            if let Some(proj) = &self.projectile {
                let done_proj = !proj.active
                    || proj.pos.x > 21.0
                    || proj.pos.x < -16.0
                    || proj.pos.y < -3.0
                    || (proj.impacted && proj.vel.length() < 0.45)
                    || proj.age > 5.5;
                if done_proj && self.phase == SiegePhase::InFlight {
                    self.phase = SiegePhase::Settling;
                }
            } else if self.phase == SiegePhase::InFlight {
                self.phase = SiegePhase::Settling;
            }

            if self.phase == SiegePhase::Settling {
                let max_block_v = self
                    .blocks
                    .iter()
                    .filter(|b| !b.destroyed && b.awake)
                    .map(|b| b.vel.length() + b.ang_vel.abs() * 0.4)
                    .fold(0.0_f32, f32::max);
                let max_elf_v = self
                    .elves
                    .iter()
                    .filter(|e| e.awake)
                    .map(|e| e.vel.length())
                    .fold(0.0_f32, f32::max);
                let calm = (max_block_v < 0.35 && max_elf_v < 0.35 && self.pending_blasts.is_empty())
                    || self.flight_timer > 6.5;
                if calm {
                    self.settle_timer += dt;
                    if self.settle_timer >= 0.55 || self.flight_timer > 7.2 {
                        self.projectile = None;
                        if self.remaining_elves() == 0 {
                            let bonus = (self.shots_left as u32) * 400;
                            self.score += bonus;
                            self.phase = SiegePhase::Victory;
                            self.events.push(SiegeEvent::Victory { bonus });
                        } else if self.shots_left == 0 {
                            self.phase = SiegePhase::OutOfAmmo;
                            self.events.push(SiegeEvent::OutOfAmmo);
                        } else {
                            self.phase = SiegePhase::Aiming;
                        }
                    }
                } else {
                    self.settle_timer = 0.0;
                }
            }
        }
    }

    fn wake_region(&mut self, center: Vec2, radius: f32) {
        let r2 = radius * radius;
        for b in &mut self.blocks {
            if !b.destroyed && !b.awake && b.pos.distance_squared(center) <= r2 {
                b.awake = true;
            }
        }
        for e in &mut self.elves {
            if !e.awake && e.pos.distance_squared(center) <= r2 {
                e.awake = true;
            }
        }
    }

    fn wake_above(&mut self, x: f32, y: f32, half_x: f32) {
        for b in &mut self.blocks {
            if !b.destroyed && !b.awake && b.pos.y >= y - 0.1 && (b.pos.x - x).abs() <= half_x + b.half.x + 0.35 {
                b.awake = true;
            }
        }
        for e in &mut self.elves {
            if !e.awake && e.pos.y >= y - 0.1 && (e.pos.x - x).abs() <= half_x + e.radius + 0.35 {
                e.awake = true;
            }
        }
    }

    fn process_pending_blasts(&mut self) {
        if self.pending_blasts.is_empty() {
            return;
        }
        let blasts = std::mem::take(&mut self.pending_blasts);
        for (origin, radius, force) in blasts {
            self.events.push(SiegeEvent::Explosion { pos: origin, radius });
            self.wake_region(origin, radius * 1.45);

            for b in &mut self.blocks {
                if b.destroyed {
                    continue;
                }
                let diff = b.pos - origin;
                let dist = diff.length();
                if dist > radius {
                    continue;
                }
                b.awake = true;
                let falloff = (1.0 - dist / radius).powf(0.85);
                let dir = if dist > 1e-3 {
                    (diff / dist + Vec2::new(0.0, 0.35)).normalize()
                } else {
                    Vec2::Y
                };
                b.vel += dir * (force * falloff * b.inv_mass * 0.72);
                b.ang_vel += (diff.x.signum() * -5.5) * falloff;
                b.hp -= 52.0 * falloff;
            }

            for e in &mut self.elves {
                let diff = e.pos - origin;
                let dist = diff.length();
                if dist > radius * 1.1 {
                    continue;
                }
                e.awake = true;
                let falloff = (1.0 - dist / (radius * 1.1)).clamp(0.1, 1.0);
                let dir = if dist > 1e-3 {
                    (diff / dist + Vec2::new(0.0, 0.55)).normalize()
                } else {
                    Vec2::Y
                };
                e.vel += dir * (force * falloff * 0.48);
                e.ang_vel += if diff.x >= 0.0 { -12.0 } else { 12.0 };
                if !e.knocked && falloff > 0.20 {
                    e.knocked = true;
                    self.score += 500;
                    self.events.push(SiegeEvent::ElfKnocked {
                        elf_id: e.id,
                        pos: e.pos,
                    });
                }
            }
        }
    }

    fn integrate_bodies(&mut self, dt: f32) {
        if let Some(proj) = &mut self.projectile {
            if proj.active {
                proj.age += dt;
                proj.vel.y -= GRAVITY * dt;
                proj.pos += proj.vel * dt;
                proj.angle += proj.ang_vel * dt;
            }
        }

        for b in &mut self.blocks {
            if b.destroyed || !b.awake {
                continue;
            }
            b.vel.y -= GRAVITY * dt;
            b.pos += b.vel * dt;
            b.angle += b.ang_vel * dt;
            let lin_damp = (1.0 - 0.14 * dt).max(0.0);
            let ang_damp = (1.0 - 0.45 * dt).max(0.0);
            b.vel *= lin_damp;
            b.ang_vel *= ang_damp;
        }

        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            e.vel.y -= GRAVITY * dt;
            e.pos += e.vel * dt;
            e.angle += e.ang_vel * dt;
            e.vel *= (1.0 - 0.18 * dt).max(0.0);
            e.ang_vel *= (1.0 - 0.65 * dt).max(0.0);
        }
    }

    fn resolve_block_ground(&mut self) {
        for b in &mut self.blocks {
            if b.destroyed || !b.awake {
                continue;
            }
            let corners = b.world_corners();
            let mut max_pen = 0.0_f32;
            let mut sum_pt = Vec2::ZERO;
            let mut count = 0;
            for c in corners {
                if c.y < 0.0 {
                    max_pen = max_pen.max(-c.y);
                }
            }
            if max_pen <= 0.0 {
                continue;
            }
            for c in corners {
                if c.y < -max_pen + 0.04 && c.y <= 0.0 {
                    sum_pt += Vec2::new(c.x, 0.0);
                    count += 1;
                }
            }
            let contact = if count > 0 {
                sum_pt / (count as f32)
            } else {
                Vec2::new(b.pos.x, 0.0)
            };
            b.pos.y += (max_pen - 0.003).max(0.0) * 0.72;

            let v_pt = b.velocity_at(contact);
            let vn = v_pt.y;
            if vn < 0.0 {
                let r = contact - b.pos;
                let rn = cross2(r, Vec2::Y);
                let denom = b.inv_mass + rn * rn * b.inv_inertia;
                let e = if -vn > 1.8 { 0.16 } else { 0.0 };
                let jn = -(1.0 + e) * vn / denom.max(1e-5);
                b.apply_impulse(Vec2::new(0.0, jn), contact);

                // Ground friction
                let v_after = b.velocity_at(contact);
                let rt = cross2(r, Vec2::X);
                let t_denom = b.inv_mass + rt * rt * b.inv_inertia;
                let mu = b.friction();
                let jt = (-v_after.x / t_denom.max(1e-5)).clamp(-mu * jn, mu * jn);
                b.apply_impulse(Vec2::new(jt, 0.0), contact);

                if -vn > 4.2 {
                    b.hp -= (-vn - 4.0) * 6.5;
                }
            }
            // Extra grounding stability for nearly horizontal blocks resting flat on snow
            if count >= 2 && b.vel.length() < 0.18 && b.ang_vel.abs() < 0.45 {
                b.vel.x *= 0.85;
                b.ang_vel *= 0.70;
            }
        }
    }

    fn resolve_block_block(&mut self) {
        let n = self.blocks.len();
        let mut wake_list: Vec<(f32, f32, f32)> = Vec::new();
        for i in 0..n {
            if self.blocks[i].destroyed {
                continue;
            }
            for j in (i + 1)..n {
                if self.blocks[j].destroyed {
                    continue;
                }
                if !self.blocks[i].awake && !self.blocks[j].awake {
                    continue;
                }
                let Some((normal, pen, contact)) = sat_obb_obb(&self.blocks[i], &self.blocks[j])
                else {
                    continue;
                };

                let a_awake = self.blocks[i].awake;
                let b_awake = self.blocks[j].awake;
                let va = self.blocks[i].velocity_at(contact);
                let vb = self.blocks[j].velocity_at(contact);
                let rel_v = vb - va;
                let vn = rel_v.dot(normal);

                if !a_awake || !b_awake {
                    if vn.abs() > 0.35 || pen > 0.025 {
                        self.blocks[i].awake = true;
                        self.blocks[j].awake = true;
                        wake_list.push((
                            self.blocks[i].pos.x,
                            self.blocks[i].pos.y,
                            self.blocks[i].half.x,
                        ));
                        wake_list.push((
                            self.blocks[j].pos.x,
                            self.blocks[j].pos.y,
                            self.blocks[j].half.x,
                        ));
                    } else {
                        continue;
                    }
                }

                let inv_ma = self.blocks[i].inv_mass;
                let inv_mb = self.blocks[j].inv_mass;
                let inv_sum = inv_ma + inv_mb;

                // Baumgarte positional correction with tiny slop to prevent resting jitter
                let corr = (pen - 0.005).max(0.0) * 0.45 / inv_sum;
                self.blocks[i].pos -= normal * (corr * inv_ma);
                self.blocks[j].pos += normal * (corr * inv_mb);

                if vn >= 0.0 {
                    continue;
                }

                let ra = contact - self.blocks[i].pos;
                let rb = contact - self.blocks[j].pos;
                let rna = cross2(ra, normal);
                let rnb = cross2(rb, normal);
                let denom =
                    inv_sum + rna * rna * self.blocks[i].inv_inertia + rnb * rnb * self.blocks[j].inv_inertia;
                let rest = if -vn > 2.2 { 0.14 } else { 0.0 };
                let jn = -(1.0 + rest) * vn / denom.max(1e-5);
                let j_vec = normal * jn;

                self.blocks[i].apply_impulse(-j_vec, contact);
                self.blocks[j].apply_impulse(j_vec, contact);

                // Coulomb tangential friction
                let tangent = Vec2::new(-normal.y, normal.x);
                let vt = (self.blocks[j].velocity_at(contact) - self.blocks[i].velocity_at(contact))
                    .dot(tangent);
                let rta = cross2(ra, tangent);
                let rtb = cross2(rb, tangent);
                let t_denom =
                    inv_sum + rta * rta * self.blocks[i].inv_inertia + rtb * rtb * self.blocks[j].inv_inertia;
                let mu = (self.blocks[i].friction() + self.blocks[j].friction()) * 0.5;
                let jt = (-vt / t_denom.max(1e-5)).clamp(-mu * jn, mu * jn);
                let jt_vec = tangent * jt;
                self.blocks[i].apply_impulse(-jt_vec, contact);
                self.blocks[j].apply_impulse(jt_vec, contact);

                // Structural impact damage on heavy block-on-block smashes
                let impact = -vn;
                if impact > 2.6 {
                    let dmg = (impact - 2.4) * 5.8;
                    self.blocks[i].hp -= dmg;
                    self.blocks[j].hp -= dmg;
                    if impact > 3.8 {
                        let icy = self.blocks[i].material == BlockMaterial::Ice
                            || self.blocks[j].material == BlockMaterial::Ice;
                        self.events.push(SiegeEvent::BlockImpact {
                            pos: contact,
                            intensity: (impact / 10.0).clamp(0.2, 0.9),
                            icy,
                        });
                    }
                }
            }
        }
        for (x, y, hx) in wake_list {
            self.wake_above(x, y, hx);
        }
    }

    fn resolve_projectile_collisions(&mut self) {
        let Some(mut proj) = self.projectile.take() else {
            return;
        };
        if !proj.active {
            self.projectile = Some(proj);
            return;
        }

        // 1. Projectile vs Ground (`y = 0.0`)
        if proj.pos.y < proj.radius {
            let impact_vy = -proj.vel.y;
            proj.pos.y = proj.radius;
            proj.impacted = true;
            if proj.ammo == AmmoKind::OrnamentBomb && impact_vy > 2.0 {
                proj.active = false;
                self.pending_blasts.push((proj.pos, 4.1, 30.0));
                self.projectile = Some(proj);
                return;
            }
            if impact_vy > 1.5 {
                proj.vel.y = impact_vy * 0.34;
                proj.vel.x *= 0.80;
                proj.ang_vel = -proj.vel.x / proj.radius;
            } else {
                proj.vel.y = 0.0;
                proj.vel.x *= 0.96;
                proj.ang_vel = -proj.vel.x / proj.radius;
            }
        }

        // 2. Projectile vs Fort Blocks
        let mut wake_centers: Vec<Vec2> = Vec::new();
        for b in &mut self.blocks {
            if b.destroyed {
                continue;
            }
            let Some((normal, pen, contact)) = circle_vs_obb(proj.pos, proj.radius, b) else {
                continue;
            };
            proj.impacted = true;
            b.awake = true;
            wake_centers.push(b.pos);

            if proj.ammo == AmmoKind::OrnamentBomb {
                proj.active = false;
                self.pending_blasts.push((contact, 4.1, 30.0));
                break;
            }

            // Positional separation
            let inv_sum = proj.inv_mass + b.inv_mass;
            proj.pos -= normal * (pen * proj.inv_mass / inv_sum);
            b.pos += normal * (pen * b.inv_mass / inv_sum);

            let rel_v = b.velocity_at(contact) - proj.vel;
            let vn = rel_v.dot(normal);
            if vn < 0.0 {
                let rb = contact - b.pos;
                let rnb = cross2(rb, normal);
                let denom = inv_sum + rnb * rnb * b.inv_inertia;
                let restitution = 0.28;
                let jn = -(1.0 + restitution) * vn / denom.max(1e-5);
                let j_vec = normal * jn;

                proj.vel -= j_vec * proj.inv_mass;
                b.apply_impulse(j_vec, contact);
                proj.ang_vel = -proj.vel.x / proj.radius;

                let hit_speed = -vn;
                let dmg = hit_speed * 5.2;
                b.hp -= dmg;
                if hit_speed > 1.8 {
                    self.events.push(SiegeEvent::BlockImpact {
                        pos: contact,
                        intensity: (hit_speed / 12.0).clamp(0.25, 1.0),
                        icy: b.material == BlockMaterial::Ice,
                    });
                }
            }
        }

        // 3. Projectile vs Garrison Elves
        if proj.active {
            for e in &mut self.elves {
                let diff = e.pos - proj.pos;
                let min_d = proj.radius + e.radius;
                let dist_sq = diff.length_squared();
                if dist_sq >= min_d * min_d || dist_sq < 1e-6 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                proj.impacted = true;
                e.awake = true;
                wake_centers.push(e.pos);

                if proj.ammo == AmmoKind::OrnamentBomb {
                    proj.active = false;
                    self.pending_blasts.push((e.pos, 4.1, 30.0));
                    break;
                }

                e.pos += normal * (min_d - dist);
                e.vel += (normal * 8.5 + proj.vel * 0.55) + Vec2::new(0.0, 2.5);
                e.ang_vel += -14.0;
                proj.vel *= 0.85;
                if !e.knocked {
                    e.knocked = true;
                    self.score += 500;
                    self.events.push(SiegeEvent::ElfKnocked {
                        elf_id: e.id,
                        pos: e.pos,
                    });
                }
            }
        }

        self.projectile = Some(proj);
        for c in wake_centers {
            self.wake_region(c, 3.0);
        }
    }

    fn resolve_elf_collisions(&mut self) {
        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            // Ground collision for elves
            if e.pos.y < e.radius {
                let impact_vy = -e.vel.y;
                e.pos.y = e.radius;
                if impact_vy > 1.4 {
                    e.vel.y = impact_vy * 0.30;
                    e.vel.x *= 0.78;
                    if !e.knocked && impact_vy > 3.6 {
                        e.knocked = true;
                        self.score += 500;
                        self.events.push(SiegeEvent::ElfKnocked {
                            elf_id: e.id,
                            pos: e.pos,
                        });
                    }
                } else {
                    e.vel.y = 0.0;
                    e.vel.x *= 0.90;
                }
            }

            // Block collisions for elves (supports them on floors & crushes/knocks them when blocks fall!)
            for b in &mut self.blocks {
                if b.destroyed {
                    continue;
                }
                let Some((normal, pen, contact)) = circle_vs_obb(e.pos, e.radius, b) else {
                    continue;
                };
                // `normal` points from elf toward block; push elf opposite normal
                e.pos -= normal * (pen * 0.85);
                let rel_v = b.velocity_at(contact) - e.vel;
                let vn = rel_v.dot(normal);
                if vn < 0.0 {
                    let impact = -vn;
                    let elf_inv = 1.0 / ELF_MASS;
                    let jn = -(1.0 + 0.15) * vn / (elf_inv + b.inv_mass);
                    e.vel -= normal * (jn * elf_inv);
                    if b.awake {
                        b.apply_impulse(normal * jn * 0.45, contact);
                    }
                    if !e.knocked && impact > 2.35 {
                        e.knocked = true;
                        e.ang_vel += if e.vel.x >= 0.0 { -11.0 } else { 11.0 };
                        self.score += 500;
                        self.events.push(SiegeEvent::ElfKnocked {
                            elf_id: e.id,
                            pos: e.pos,
                        });
                    }
                }
            }

            // Falling far off their starting perch onto the snow also knocks out an elf!
            if !e.knocked && (e.pos.distance(e.home_pos) > 1.45 || e.vel.length() > 3.6) {
                e.knocked = true;
                e.ang_vel += if e.vel.x >= 0.0 { -9.0 } else { 9.0 };
                self.score += 500;
                self.events.push(SiegeEvent::ElfKnocked {
                    elf_id: e.id,
                    pos: e.pos,
                });
            }
        }
    }

    fn cleanup_destroyed_blocks(&mut self) {
        let mut newly_broken: Vec<(Vec2, Vec2, BlockMaterial)> = Vec::new();
        for b in &mut self.blocks {
            if b.destroyed || b.hp > 0.0 {
                continue;
            }
            b.destroyed = true;
            let pts = match b.material {
                BlockMaterial::Ice => 100,
                BlockMaterial::Gingerbread | BlockMaterial::CandyBeam => 150,
                BlockMaterial::OrnamentKeg => 300,
            };
            self.score += pts;
            self.events.push(SiegeEvent::BlockBroken {
                pos: b.pos,
                material: b.material,
            });
            newly_broken.push((b.pos, b.half, b.material));
        }

        for (pos, half, mat) in newly_broken {
            self.wake_above(pos.x, pos.y, half.x);
            self.wake_region(pos, 2.4);
            if mat == BlockMaterial::OrnamentKeg {
                self.pending_blasts.push((pos, 4.2, 32.0));
            }
        }
    }

    /// Predict pure ballistic 3D preview points for the glowing catapult trajectory ribbon!
    pub fn predict_trajectory(cmd: LaunchCommand, count: usize) -> Vec<Vec3> {
        let mut proj = Projectile::from_launch(cmd);
        let dt = 1.0 / 60.0;
        let mut pts = Vec::with_capacity(count);
        let mut step = 0;

        while pts.len() < count && step < 260 {
            proj.vel.y -= GRAVITY * dt;
            proj.pos += proj.vel * dt;
            step += 1;
            if proj.pos.y <= 0.12 || proj.pos.x > 16.5 {
                pts.push(Vec3::new(proj.pos.x, proj.pos.y.max(0.14), 0.0));
                break;
            }
            if step % 4 == 0 {
                pts.push(Vec3::new(proj.pos.x, proj.pos.y, 0.0));
            }
        }
        pts
    }
}

#[inline]
fn cross2(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

/// 2D Separating Axis Theorem OBB-vs-OBB collision returning `(normal A->B, penetration, contact_pt)`.
fn sat_obb_obb(a: &BlockBody, b: &BlockBody) -> Option<(Vec2, f32, Vec2)> {
    let (ax, ay) = a.axes();
    let (bx, by) = b.axes();
    let axes = [ax, ay, bx, by];

    let diff = b.pos - a.pos;
    let mut min_overlap = f32::MAX;
    let mut best_axis = Vec2::Y;

    for axis in axes {
        let proj_a = a.half.x * ax.dot(axis).abs() + a.half.y * ay.dot(axis).abs();
        let proj_b = b.half.x * bx.dot(axis).abs() + b.half.y * by.dot(axis).abs();
        let dist = diff.dot(axis).abs();
        let overlap = proj_a + proj_b - dist;
        if overlap <= 0.0 {
            return None;
        }
        if overlap < min_overlap {
            min_overlap = overlap;
            best_axis = if diff.dot(axis) < 0.0 { -axis } else { axis };
        }
    }

    // Contact point: average deepest supporting vertices of B along -best_axis and A along +best_axis
    let ca = deepest_support_average(a, best_axis);
    let cb = deepest_support_average(b, -best_axis);
    let contact = (ca + cb) * 0.5;
    Some((best_axis, min_overlap, contact))
}

fn deepest_support_average(body: &BlockBody, dir: Vec2) -> Vec2 {
    let corners = body.world_corners();
    let mut best_dot = f32::NEG_INFINITY;
    for c in corners {
        best_dot = best_dot.max(c.dot(dir));
    }
    let mut sum = Vec2::ZERO;
    let mut count = 0;
    for c in corners {
        if c.dot(dir) >= best_dot - 0.03 {
            sum += c;
            count += 1;
        }
    }
    if count > 0 {
        sum / (count as f32)
    } else {
        body.pos
    }
}

/// Circle-vs-OBB collision returning `(normal circle->obb, penetration, contact_pt)`.
fn circle_vs_obb(center: Vec2, radius: f32, obb: &BlockBody) -> Option<(Vec2, f32, Vec2)> {
    let (ax, ay) = obb.axes();
    let rel = center - obb.pos;
    let local_x = rel.dot(ax);
    let local_y = rel.dot(ay);

    let clamped_x = local_x.clamp(-obb.half.x, obb.half.x);
    let clamped_y = local_y.clamp(-obb.half.y, obb.half.y);

    let closest = obb.pos + ax * clamped_x + ay * clamped_y;
    let diff = closest - center;
    let dist_sq = diff.length_squared();

    if dist_sq >= radius * radius {
        return None;
    }

    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        Some((diff / dist, radius - dist, closest))
    } else {
        // Circle center is inside the OBB: push out along shallowest local axis
        let dx = obb.half.x - local_x.abs();
        let dy = obb.half.y - local_y.abs();
        let (normal, pen) = if dx < dy {
            let n = if local_x >= 0.0 { -ax } else { ax };
            (n, dx + radius)
        } else {
            let n = if local_y >= 0.0 { -ay } else { ay };
            (n, dy + radius)
        };
        Some((normal, pen, closest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fort_stays_completely_stable_before_launch() {
        for fort in FortId::ALL {
            let mut sim = SiegeSim::new(42);
            sim.load_fort(fort);
            let initial_positions: Vec<Vec2> = sim.blocks.iter().map(|b| b.pos).collect();
            for _ in 0..180 {
                sim.step(1.0 / 120.0);
            }
            for (b, init) in sim.blocks.iter().zip(initial_positions.iter()) {
                assert!(
                    b.pos.distance(*init) < 1e-4,
                    "fort {fort:?} block {} drifted before launch",
                    b.id
                );
            }
            assert_eq!(sim.remaining_elves(), sim.elves.len());
        }
    }

    #[test]
    fn snowball_impact_demolishes_blocks_and_topples_fort() {
        let mut sim = SiegeSim::new(7);
        sim.load_fort(FortId::GingerbreadGate);
        assert!(sim.fire(LaunchCommand {
            angle_rad: 30.0_f32.to_radians(),
            power: 0.62,
            ammo: AmmoKind::Snowball,
        }));

        let mut saw_impact = false;
        for _ in 0..720 {
            sim.step(1.0 / 120.0);
            for ev in sim.drain_events() {
                if matches!(
                    ev,
                    SiegeEvent::BlockImpact { .. }
                        | SiegeEvent::BlockBroken { .. }
                        | SiegeEvent::Explosion { .. }
                ) {
                    saw_impact = true;
                }
            }
            if sim.phase == SiegePhase::Aiming || sim.phase == SiegePhase::Victory {
                break;
            }
        }

        assert!(saw_impact, "expected snowball to smash into the gingerbread gatehouse");
        let awake_or_broken = sim.blocks.iter().filter(|b| b.awake || b.destroyed).count();
        assert!(
            awake_or_broken >= 4,
            "expected fort blocks to wake/collapse on impact, got {awake_or_broken}"
        );
    }

    #[test]
    fn ornament_bomb_blast_destroys_fort_and_knocks_elves() {
        let mut sim = SiegeSim::new(9);
        sim.load_fort(FortId::GingerbreadGate);
        sim.fire(LaunchCommand {
            angle_rad: 36.0_f32.to_radians(),
            power: 0.56,
            ammo: AmmoKind::OrnamentBomb,
        });

        let mut saw_explosion = false;
        for _ in 0..840 {
            sim.step(1.0 / 120.0);
            for ev in sim.drain_events() {
                if matches!(ev, SiegeEvent::Explosion { .. }) {
                    saw_explosion = true;
                }
            }
            if matches!(sim.phase, SiegePhase::Aiming | SiegePhase::Victory | SiegePhase::OutOfAmmo) {
                break;
            }
        }

        assert!(saw_explosion, "expected ornament bomb to detonate on the fort");
        assert!(
            sim.score >= 500,
            "expected ornament bomb blast to score demolition/elf points, got {}",
            sim.score
        );
        assert!(
            sim.remaining_elves() < sim.elves.len(),
            "expected ornament bomb blast to knock out at least one garrison elf"
        );
    }

    #[test]
    fn trajectory_preview_matches_flight_arc() {
        let cmd = LaunchCommand {
            angle_rad: 42.0_f32.to_radians(),
            power: 0.55,
            ammo: AmmoKind::Snowball,
        };
        let pts = SiegeSim::predict_trajectory(cmd, 24);
        assert!(pts.len() >= 10);
        let max_y = pts.iter().map(|p| p.y).fold(0.0_f32, f32::max);
        assert!(max_y > LAUNCH_ORIGIN.y + 3.0, "expected parabolic apex above launch");
        assert!(pts.last().unwrap().x > 5.0, "expected preview to reach fort range");
    }
}
