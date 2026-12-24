//! Endless, deterministic rooftop skyline: buildings, star-lantern anchors, presents and
//! getaway sleds are generated ahead of the yeti and pruned behind the waking town.

use engine::sim::Rng;
use glam::Vec2;

pub const GIFT_STYLES: u8 = 6;
pub const BUILDING_STYLES: u8 = 5;

/// Star lanterns hang at least this far above any roof or chimney beneath them.
pub const ANCHOR_CLEARANCE: f32 = 8.5;
/// Spacing between lanterns at the start of a run: wide enough that the yeti has to carry
/// momentum through the air from one to the next.
pub const ANCHOR_GAP_MIN: f32 = 11.5;
pub const ANCHOR_GAP_MAX: f32 = 16.5;
/// Spacing once the run has opened up: every hop is a big swing and some are real leaps.
pub const ANCHOR_GAP_MIN_FAR: f32 = 13.0;
pub const ANCHOR_GAP_MAX_FAR: f32 = 19.5;
/// Lanterns hang anywhere in this band (roof clearance permitting).
pub const ANCHOR_Y_MIN: f32 = 15.0;
pub const ANCHOR_Y_MAX: f32 = 18.4;

/// The opening perch the yeti starts on.
pub const START_TOP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftKind {
    Small,
    Medium,
    Big,
}

impl GiftKind {
    /// How much the present weighs in the sack.
    pub fn weight(self) -> u32 {
        match self {
            GiftKind::Small => 1,
            GiftKind::Medium => 2,
            GiftKind::Big => 4,
        }
    }

    /// Points when banked. Big presents pay better per unit of weight.
    pub fn value(self) -> u32 {
        match self {
            GiftKind::Small => 10,
            GiftKind::Medium => 25,
            GiftKind::Big => 60,
        }
    }

    pub fn radius(self) -> f32 {
        match self {
            GiftKind::Small => 0.30,
            GiftKind::Medium => 0.44,
            GiftKind::Big => 0.62,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Chimney {
    pub x: f32,
    pub half_w: f32,
    pub h: f32,
}

#[derive(Clone, Debug)]
pub struct Building {
    pub id: u32,
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub style: u8,
    pub chimney: Option<Chimney>,
}

#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub id: u32,
    pub pos: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub struct Gift {
    pub id: u32,
    pub pos: Vec2,
    pub kind: GiftKind,
    pub style: u8,
    /// Floats under a balloon instead of sitting on a roof.
    pub balloon: bool,
}

/// The yeti's getaway sled: swing past it to bank the sack.
#[derive(Clone, Copy, Debug)]
pub struct Sled {
    pub id: u32,
    /// Point on the roof surface under the sled.
    pub pos: Vec2,
    /// Each sled pays out its homecoming once.
    pub visited: bool,
}

#[derive(Clone, Debug)]
pub struct World {
    pub buildings: Vec<Building>,
    pub anchors: Vec<Anchor>,
    pub gifts: Vec<Gift>,
    pub sleds: Vec<Sled>,
    rng: Rng,
    next_id: u32,
    build_cursor: f32,
    prev_top: f32,
    anchor_cursor: f32,
    next_sled_x: f32,
}

/// 0 at the start of a run, 1 once the skyline is at its meanest.
pub fn difficulty(x: f32) -> f32 {
    ((x - 120.0) / 1800.0).clamp(0.0, 1.0)
}

/// 0 at the start of a run, 1 once the lanterns are spread for the biggest swings. Opens
/// up much sooner than the skyline gets mean.
pub fn spread(x: f32) -> f32 {
    ((x - 60.0) / 1200.0).clamp(0.0, 1.0)
}

impl World {
    pub fn new(seed: u64) -> Self {
        let mut w = Self {
            buildings: Vec::new(),
            anchors: Vec::new(),
            gifts: Vec::new(),
            sleds: Vec::new(),
            rng: Rng::new(seed),
            next_id: 1,
            build_cursor: 1.2,
            prev_top: 4.0,
            anchor_cursor: 5.5,
            next_sled_x: 90.0,
        };
        // Starting perch: a tall tower the first swing drops away from.
        let id = w.id();
        w.buildings.push(Building {
            id,
            x0: -4.0,
            x1: 1.2,
            top: START_TOP,
            style: 0,
            chimney: None,
        });
        w.build_cursor = 7.0;
        w.extend(70.0);
        w
    }

    fn id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Highest solid surface within `pad` of `x` (0 over a street gap).
    pub fn top_near(&self, x: f32, pad: f32) -> f32 {
        let mut top: f32 = 0.0;
        for b in &self.buildings {
            if b.x1 < x - pad || b.x0 > x + pad {
                continue;
            }
            top = top.max(b.top);
            if let Some(c) = b.chimney {
                if (c.x - x).abs() < pad + c.half_w {
                    top = top.max(b.top + c.h);
                }
            }
        }
        top
    }

    /// Generate the skyline out to `to_x`.
    pub fn extend(&mut self, to_x: f32) {
        while self.build_cursor < to_x + 14.0 {
            self.gen_building();
        }
        while self.anchor_cursor < to_x {
            self.gen_anchor();
        }
    }

    /// Drop everything wholly left of `min_x`.
    pub fn prune(&mut self, min_x: f32) {
        self.buildings.retain(|b| b.x1 >= min_x);
        self.anchors.retain(|a| a.pos.x >= min_x);
        self.gifts.retain(|g| g.pos.x >= min_x);
        self.sleds.retain(|s| s.pos.x >= min_x);
    }

    fn pick_kind(&mut self, d: f32) -> GiftKind {
        let r = self.rng.next_f32();
        let big = 0.14 + 0.10 * d;
        if r < big {
            GiftKind::Big
        } else if r < big + 0.32 {
            GiftKind::Medium
        } else {
            GiftKind::Small
        }
    }

    fn push_gift(&mut self, x: f32, surface_y: f32, kind: GiftKind, balloon: bool) {
        let id = self.id();
        let style = (self.rng.next_u64() % GIFT_STYLES as u64) as u8;
        self.gifts.push(Gift {
            id,
            pos: Vec2::new(x, surface_y + kind.radius()),
            kind,
            style,
            balloon,
        });
    }

    fn gen_building(&mut self) {
        let d = difficulty(self.build_cursor);
        let gap = self.rng.range_f32(1.6, 3.2 + 2.2 * d);
        let mut w = self.rng.range_f32(5.0, 9.0);
        let swing = 1.8 + 0.8 * d;
        let mut top = (self.prev_top + self.rng.range_f32(-swing, swing)).clamp(3.0, 7.5);
        let x0 = self.build_cursor + gap;
        let id = self.id();
        let style = (self.rng.next_u64() % BUILDING_STYLES as u64) as u8;

        let is_sled = x0 >= self.next_sled_x;
        let mut chimney = None;
        if is_sled {
            w = w.max(7.5);
            top = top.min(6.0);
            let sid = self.id();
            self.sleds.push(Sled {
                id: sid,
                pos: Vec2::new(x0 + w * 0.5, top),
                visited: false,
            });
            self.next_sled_x = x0 + self.rng.range_f32(120.0, 160.0) + 50.0 * d;
        } else {
            if self.rng.next_f32() < 0.55 {
                chimney = Some(Chimney {
                    x: self.rng.range_f32(x0 + 1.0, x0 + w - 1.0),
                    half_w: 0.5,
                    h: self.rng.range_f32(0.9, 1.5),
                });
            }
            // A present perched on the chimney pot is the easy pick.
            if let Some(c) = chimney {
                if self.rng.next_f32() < 0.5 {
                    let kind = self.pick_kind(d);
                    self.push_gift(c.x, top + c.h, kind, false);
                }
            }
            let n = match self.rng.next_f32() {
                r if r < 0.22 => 0,
                r if r < 0.72 => 1,
                _ => 2,
            };
            for i in 0..n {
                let lo = x0 + 0.8 + (w - 1.6) * (i as f32 / n as f32);
                let hi = x0 + 0.8 + (w - 1.6) * ((i + 1) as f32 / n as f32);
                let gx = self.rng.range_f32(lo, hi);
                if let Some(c) = chimney {
                    if (gx - c.x).abs() < c.half_w + 0.8 {
                        continue;
                    }
                }
                let kind = self.pick_kind(d);
                self.push_gift(gx, top, kind, false);
            }
        }
        // Balloon presents drift over the street gaps along a safe, high line.
        if self.rng.next_f32() < 0.42 {
            let y = self.rng.range_f32(8.4, 12.5);
            let kind = if self.rng.next_f32() < 0.25 { GiftKind::Medium } else { GiftKind::Small };
            self.push_gift(x0 - gap * 0.5, y, kind, true);
        }

        self.buildings.push(Building {
            id,
            x0,
            x1: x0 + w,
            top,
            style,
            chimney,
        });
        self.prev_top = top;
        self.build_cursor = x0 + w;
    }

    fn gen_anchor(&mut self) {
        let s = spread(self.anchor_cursor);
        let x = self.anchor_cursor;
        let floor = self.top_near(x, 2.0) + ANCHOR_CLEARANCE;
        let y = self.rng.range_f32(ANCHOR_Y_MIN, ANCHOR_Y_MAX).max(floor);
        let id = self.id();
        self.anchors.push(Anchor {
            id,
            pos: Vec2::new(x, y),
        });
        // A garland of balloon presents along the swing arc under some lanterns.
        if x > 12.0 && self.rng.next_f32() < 0.4 {
            let r = self.rng.range_f32(6.0, 7.5);
            for ang in [-0.62_f32, 0.0, 0.62] {
                let gx = x + r * ang.sin();
                let gy = y - r * ang.cos();
                if gy > self.top_near(gx, 1.0) + 1.6 {
                    self.push_gift(gx, gy, GiftKind::Small, true);
                }
            }
        }
        let lo = ANCHOR_GAP_MIN + (ANCHOR_GAP_MIN_FAR - ANCHOR_GAP_MIN) * s;
        let hi = ANCHOR_GAP_MAX + (ANCHOR_GAP_MAX_FAR - ANCHOR_GAP_MAX) * s;
        self.anchor_cursor += self.rng.range_f32(lo, hi);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic_and_ordered() {
        let mut a = World::new(7);
        let mut b = World::new(7);
        a.extend(600.0);
        b.extend(600.0);
        assert_eq!(a.buildings.len(), b.buildings.len());
        for (x, y) in a.buildings.iter().zip(&b.buildings) {
            assert_eq!(x.x0, y.x0);
            assert_eq!(x.top, y.top);
        }
        for pair in a.buildings.windows(2) {
            assert!(pair[1].x0 > pair[0].x1, "buildings must not overlap");
        }
        assert!(a.sleds.len() >= 3, "sleds should recur along the run");
    }

    #[test]
    fn anchors_clear_the_rooftops_and_stay_in_reach() {
        let mut w = World::new(99);
        w.extend(2000.0);
        for a in &w.anchors {
            assert!(a.pos.y >= w.top_near(a.pos.x, 2.0) + ANCHOR_CLEARANCE - 0.1);
            assert!(
                a.pos.y <= ANCHOR_Y_MAX + 0.1,
                "lamp posts only reach so high"
            );
        }
        for pair in w.anchors.windows(2) {
            let gap = pair[1].pos.x - pair[0].pos.x;
            assert!(
                gap >= ANCHOR_GAP_MIN && gap <= ANCHOR_GAP_MAX_FAR,
                "anchor spacing {gap}"
            );
        }
        let mean_gap = |from: f32, to: f32| {
            let xs: Vec<f32> = w
                .anchors
                .iter()
                .map(|a| a.pos.x)
                .filter(|x| (from..to).contains(x))
                .collect();
            (xs[xs.len() - 1] - xs[0]) / (xs.len() - 1) as f32
        };
        assert!(
            mean_gap(1300.0, 2000.0) > mean_gap(0.0, 300.0) + 1.0,
            "late lanterns spread out"
        );
    }

    #[test]
    fn prune_discards_the_past() {
        let mut w = World::new(3);
        w.extend(400.0);
        w.prune(200.0);
        assert!(w.buildings.iter().all(|b| b.x1 >= 200.0));
        assert!(w.gifts.iter().all(|g| g.pos.x >= 200.0));
    }
}
