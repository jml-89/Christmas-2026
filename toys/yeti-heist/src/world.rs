//! Endless, deterministic downhill getaway course: a rolling snow slope built from smooth
//! cosine-eased hills, dotted with present trails and split into legs by yeti stash caves.

use engine::sim::Rng;
use glam::Vec2;

pub const GIFT_STYLES: u8 = 6;
/// Gravity used for the reference flight arcs that present trails are laid along.
pub const TRAIL_GRAVITY: f32 = 20.0;
/// Length of the flat landing pad in front of every stash cave.
pub const STASH_PAD: f32 = 30.0;

/// A zero-slope knot of the slope profile (alternating crests, valleys and flats).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Gift {
    pub id: u32,
    pub pos: Vec2,
    /// Golden presents sit on the bold lines and are worth five ordinary ones.
    pub gold: bool,
    pub style: u8,
}

/// A yeti cave on the course: sliding past it banks everything in the sack.
#[derive(Clone, Copy, Debug)]
pub struct Stash {
    /// 1-based number of this stash along the run.
    pub number: u32,
    pub x: f32,
    pub y: f32,
}

/// Distance between stash `n - 1` (or the summit) and stash `n` (1-based).
pub fn leg_length(n: u32) -> f32 {
    (240.0 + 75.0 * n.saturating_sub(1) as f32).min(560.0)
}

#[derive(Clone, Debug)]
pub struct World {
    pub keys: Vec<Key>,
    pub gifts: Vec<Gift>,
    pub stashes: Vec<Stash>,
    rng: Rng,
    next_id: u32,
    /// Number of stash pads generated so far.
    stashes_made: u32,
    next_stash_x: f32,
    /// Absolute index (not offset by pruning) of the next segment to lay presents on.
    decor_abs: usize,
    /// Number of keys pruned off the front so far.
    pruned: usize,
    features_made: u32,
    last_feature: u8,
}

impl World {
    pub fn new(seed: u64) -> Self {
        let mut w = Self {
            keys: vec![Key { x: -260.0, y: 0.0 }, Key { x: 0.0, y: 0.0 }],
            gifts: Vec::new(),
            stashes: Vec::new(),
            rng: Rng::new(seed),
            next_id: 1,
            stashes_made: 0,
            next_stash_x: leg_length(1),
            decor_abs: 1,
            pruned: 0,
            features_made: 0,
            last_feature: 0,
        };
        // Hand-shaped opening: one long friendly plunge, then two easy hills to learn on.
        w.push(30.0, -11.0);
        w.push(17.0, 4.5);
        w.push(24.0, -8.0);
        w.push(16.0, 4.5);
        w.extend(240.0);
        w
    }

    fn seg_index(&self, x: f32) -> usize {
        let i = self.keys.partition_point(|k| k.x <= x);
        i.saturating_sub(1).min(self.keys.len().saturating_sub(2))
    }

    fn seg(&self, x: f32) -> (Key, Key, f32) {
        let i = self.seg_index(x);
        let (a, b) = (self.keys[i], self.keys[i + 1]);
        let t = ((x - a.x) / (b.x - a.x).max(1e-3)).clamp(0.0, 1.0);
        (a, b, t)
    }

    /// Height of the snow surface at `x`.
    pub fn height(&self, x: f32) -> f32 {
        let (a, b, t) = self.seg(x);
        a.y + (b.y - a.y) * 0.5 * (1.0 - (std::f32::consts::PI * t).cos())
    }

    /// dy/dx of the snow surface at `x` (negative = downhill for a rightward slide).
    pub fn slope(&self, x: f32) -> f32 {
        let (a, b, t) = self.seg(x);
        let dx = (b.x - a.x).max(1e-3);
        (b.y - a.y) * std::f32::consts::PI / (2.0 * dx) * (std::f32::consts::PI * t).sin()
    }

    /// d²y/dx² of the snow surface at `x` (negative over crests).
    pub fn second_derivative(&self, x: f32) -> f32 {
        let (a, b, t) = self.seg(x);
        let dx = (b.x - a.x).max(1e-3);
        let pi = std::f32::consts::PI;
        (b.y - a.y) * pi * pi / (2.0 * dx * dx) * (pi * t).cos()
    }

    /// Roughly where the next not-yet-generated stash pad will be built.
    pub fn planned_stash_x(&self) -> f32 {
        self.next_stash_x
    }

    pub fn end_x(&self) -> f32 {
        self.keys.last().map(|k| k.x).unwrap_or(0.0)
    }

    fn push(&mut self, dx: f32, dy: f32) {
        let last = *self.keys.last().expect("terrain always has keys");
        self.keys.push(Key {
            x: last.x + dx,
            y: last.y + dy,
        });
    }

    /// Make sure terrain, presents and stashes exist out to `to_x`.
    pub fn extend(&mut self, to_x: f32) {
        while self.end_x() < to_x + 120.0 {
            self.gen_feature();
        }
        // Presents are laid one segment at a time, a few segments behind the terrain front so
        // every reference flight arc has real snow to land on.
        while self.decor_abs + 4 < self.pruned + self.keys.len() {
            let i = self.decor_abs - self.pruned;
            self.decorate_segment(i);
            self.decor_abs += 1;
        }
    }

    /// Discard everything far behind `min_x`.
    pub fn prune(&mut self, min_x: f32) {
        let mut drop = 0;
        while drop + 3 < self.keys.len()
            && self.keys[drop + 1].x < min_x
            && self.pruned + drop + 1 < self.decor_abs
        {
            drop += 1;
        }
        if drop > 0 {
            self.keys.drain(0..drop);
            self.pruned += drop;
        }
        self.gifts.retain(|g| g.pos.x >= min_x);
        self.stashes.retain(|s| s.x >= min_x - 40.0);
    }

    fn gen_feature(&mut self) {
        if self.end_x() + 30.0 >= self.next_stash_x {
            self.gen_stash_pad();
            return;
        }
        let leg = self.stashes_made;
        let amp = 1.0 + 0.04 * leg.min(12) as f32;
        self.features_made += 1;

        // Feature mix: the first leg is all friendly hills; later legs fold in cliffs,
        // kickers, rollers and frozen lakes.
        let mut roll = self.rng.next_f32();
        if leg == 0 {
            roll *= 0.62;
        }
        let mut kind: u8 = if roll < 0.50 {
            0
        } else if roll < 0.64 {
            1
        } else if roll < 0.78 {
            2
        } else if roll < 0.90 {
            3
        } else {
            4
        };
        if kind != 0 && kind == self.last_feature {
            kind = 0;
        }
        self.last_feature = kind;

        match kind {
            // Classic hill: dive down, soar off the far side.
            0 => {
                let drop = self.rng.range_f32(6.0, 11.0) * amp;
                let rise = self.rng.range_f32(3.5, 6.5) * amp;
                let run_d = self.rng.range_f32(18.0, 27.0) * amp;
                let run_u = self.rng.range_f32(13.0, 19.0) * amp;
                self.push(run_d, -drop);
                self.push(run_u, rise.min(drop - 1.5));
            }
            // Rollers: three quick bumps that reward a tight rhythm.
            1 => {
                for _ in 0..3 {
                    let drop = self.rng.range_f32(3.6, 5.0);
                    let run_d = self.rng.range_f32(10.5, 13.0);
                    let run_u = self.rng.range_f32(8.5, 10.5);
                    self.push(run_d, -drop);
                    self.push(run_u, drop - 1.2);
                }
            }
            // Cliff: a huge plunge for huge speed.
            2 => {
                let drop = self.rng.range_f32(15.0, 21.0) * amp;
                let run_u = self.rng.range_f32(15.0, 19.0);
                let rise = self.rng.range_f32(5.0, 7.5);
                self.push(drop * 1.55, -drop);
                self.push(run_u, rise);
            }
            // Kicker: a steep lip that throws you sky high.
            3 => {
                let drop = self.rng.range_f32(9.0, 12.0) * amp;
                let run_d = self.rng.range_f32(20.0, 25.0);
                let rise = self.rng.range_f32(7.5, 9.5);
                self.push(run_d, -drop);
                self.push(rise * 1.75, rise);
            }
            // Frozen lake: nothing to pump — carry your speed across.
            _ => {
                let run_d = self.rng.range_f32(17.0, 21.0);
                let drop = self.rng.range_f32(6.5, 8.5);
                let lake = self.rng.range_f32(20.0, 29.0);
                let run_u = self.rng.range_f32(12.0, 15.0);
                let rise = self.rng.range_f32(3.0, 4.5);
                self.push(run_d, -drop);
                self.push(lake, 0.0);
                self.push(run_u, rise);
            }
        }
    }

    fn gen_stash_pad(&mut self) {
        self.push(22.0, -6.5);
        let pad = *self.keys.last().expect("terrain always has keys");
        self.push(STASH_PAD, 0.0);
        self.push(15.0, 4.0);
        self.stashes_made += 1;
        self.stashes.push(Stash {
            number: self.stashes_made,
            x: pad.x + 12.0,
            y: pad.y,
        });
        self.next_stash_x = pad.x + 12.0 + leg_length(self.stashes_made + 1);
        self.last_feature = 0;
    }

    fn near_stash(&self, x: f32) -> bool {
        self.stashes.iter().any(|s| (x - s.x).abs() < 16.0)
    }

    fn push_gift(&mut self, pos: Vec2, gold: bool) {
        if self.near_stash(pos.x) {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let style = (self.rng.next_u64() % GIFT_STYLES as u64) as u8;
        self.gifts.push(Gift {
            id,
            pos,
            gold,
            style,
        });
    }

    fn decorate_segment(&mut self, i: usize) {
        let (a, b) = (self.keys[i], self.keys[i + 1]);
        let dy = b.y - a.y;
        let dx = b.x - a.x;
        if a.x < 4.0 {
            return;
        }
        if dy >= 2.5 {
            // Launch ramp: lay presents along the flight of a yeti leaving the lip at a
            // reference speed. Faster references make higher, richer arcs.
            if self.rng.next_f32() < 0.82 {
                let fast = self.rng.next_f32() < 0.4;
                let v = if fast {
                    self.rng.range_f32(27.0, 32.0)
                } else {
                    self.rng.range_f32(20.0, 26.0)
                };
                let x0 = a.x + dx * 0.56;
                let m = self.slope(x0);
                let c = 1.0 / (1.0 + m * m).sqrt();
                let p0 = Vec2::new(x0, self.height(x0) + 1.0);
                let vel = Vec2::new(c, m * c) * v;
                let apex_t = vel.y / TRAIL_GRAVITY;
                let mut pts = Vec::new();
                for k in 0..11 {
                    let t = 0.30 + 0.15 * k as f32;
                    let p = p0 + vel * t - Vec2::Y * (0.5 * TRAIL_GRAVITY * t * t);
                    if p.x > self.end_x() - 5.0 {
                        break;
                    }
                    if t > apex_t && p.y - self.height(p.x) < 1.8 {
                        break;
                    }
                    pts.push((t, p));
                }
                if pts.len() >= 3 {
                    let apex_k = pts
                        .iter()
                        .enumerate()
                        .min_by(|x, y| {
                            (x.1.0 - apex_t).abs().total_cmp(&(y.1.0 - apex_t).abs())
                        })
                        .map(|(k, _)| k)
                        .unwrap_or(0);
                    for (k, (_, p)) in pts.into_iter().enumerate() {
                        self.push_gift(p, fast && k == apex_k);
                    }
                }
            }
        } else if dy <= -5.0 {
            // Dive line hugging the downslope.
            if self.rng.next_f32() < 0.5 {
                let n = 5;
                for k in 0..n {
                    let t = 0.30 + 0.5 * k as f32 / (n - 1) as f32;
                    let x = a.x + dx * t;
                    let gold = k == n - 1 && -dy >= 14.0;
                    self.push_gift(Vec2::new(x, self.height(x) + 1.1), gold);
                }
            }
        } else if dy.abs() < 0.01 && dx > 18.0 && dx < STASH_PAD - 1.0 {
            // Frozen lake: a low ribbon to hoover up while you carry your speed.
            let n = (dx / 4.5) as usize;
            for k in 1..n {
                let x = a.x + dx * k as f32 / n as f32;
                self.push_gift(Vec2::new(x, a.y + 1.1), false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic() {
        let mut a = World::new(42);
        let mut b = World::new(42);
        a.extend(3000.0);
        b.extend(3000.0);
        assert_eq!(a.keys, b.keys);
        assert_eq!(a.gifts.len(), b.gifts.len());
        assert_eq!(a.stashes.len(), b.stashes.len());
    }

    #[test]
    fn slope_is_smooth_trends_downhill_and_never_too_steep() {
        for seed in 1..=8 {
            let mut w = World::new(seed);
            w.extend(4000.0);
            assert!(w.height(4000.0) < -250.0, "course must descend the mountain");
            let mut x = 0.0;
            let mut prev = w.height(0.0);
            while x < 4000.0 {
                x += 0.5;
                let h = w.height(x);
                assert!((h - prev).abs() < 0.75, "surface jump at x={x}");
                assert!(w.slope(x).abs() < 1.15, "too steep at x={x}: {}", w.slope(x));
                prev = h;
            }
        }
    }

    #[test]
    fn analytic_slope_matches_finite_difference() {
        let mut w = World::new(9);
        w.extend(800.0);
        let mut x = 3.0;
        while x < 800.0 {
            let fd = (w.height(x + 0.01) - w.height(x - 0.01)) / 0.02;
            assert!((fd - w.slope(x)).abs() < 0.02, "slope mismatch at {x}");
            x += 7.3;
        }
    }

    #[test]
    fn stashes_sit_on_flat_pads_at_growing_intervals() {
        let mut w = World::new(5);
        w.extend(3000.0);
        assert!(w.stashes.len() >= 5);
        assert!(w.stashes[0].x > 180.0 && w.stashes[0].x < 330.0);
        let mut prev = 0.0;
        let mut prev_gap = 0.0;
        for s in &w.stashes {
            assert!(w.slope(s.x).abs() < 1e-3, "stash must be on a flat pad");
            assert!((w.height(s.x) - s.y).abs() < 1e-3);
            let gap = s.x - prev;
            assert!(gap > prev_gap - 60.0, "legs should not shrink much");
            prev = s.x;
            prev_gap = gap;
        }
    }

    #[test]
    fn presents_float_above_the_snow_and_include_gold() {
        let mut w = World::new(11);
        w.extend(3000.0);
        assert!(w.gifts.len() > 150, "course should be rich: {}", w.gifts.len());
        assert!(w.gifts.iter().any(|g| g.gold));
        for g in &w.gifts {
            assert!(g.pos.y > w.height(g.pos.x) + 0.8, "buried present at {:?}", g.pos);
        }
    }

    #[test]
    fn prune_keeps_terrain_queryable() {
        let mut w = World::new(5);
        w.extend(1500.0);
        let h = w.height(900.0);
        w.prune(800.0);
        assert!(w.keys.len() >= 3);
        assert!((w.height(900.0) - h).abs() < 1e-4);
        assert!(w.gifts.iter().all(|g| g.pos.x >= 800.0));
        w.extend(2500.0);
        assert!(w.end_x() > 2500.0);
    }
}
