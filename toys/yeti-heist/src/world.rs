//! Endless, deterministic multi-tier alpine sky: stars arranged both horizontally and
//! vertically in non-linear constellations, threaded with high-altitude streams of presents.

use engine::sim::Rng;
use glam::Vec2;

pub const GIFT_STYLES: u8 = 6;

/// Deep snow valley floor below the sky: missing the stars drops you here.
pub const SNOW_Y: f32 = 0.0;
/// Starting mountain peak perch height.
pub const START_Y: f32 = 14.0;

/// Minimum distance between any two stars so targeting stays crisp and unambiguous.
pub const MIN_ANCHOR_SEP: f32 = 7.0;

/// Low-tier safety highway vertical band.
pub const LOW_Y_MIN: f32 = 15.0;
pub const LOW_Y_MAX: f32 = 22.0;
/// Low-tier horizontal spacing at the start vs. deep into a fast run.
pub const LOW_GAP_MIN: f32 = 13.5;
pub const LOW_GAP_MAX: f32 = 18.0;
pub const LOW_GAP_MIN_FAR: f32 = 17.5;
pub const LOW_GAP_MAX_FAR: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StarKind {
    /// Classic radiant golden sky star.
    Normal,
    /// Super Comet Star at key vertical launches & high peaks: extra slingshot kick.
    Boost,
}

#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub id: u32,
    pub pos: Vec2,
    pub kind: StarKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftKind {
    Small,
    Medium,
    Big,
}

impl GiftKind {
    /// Base points before altitude and stream multipliers.
    pub fn value(self) -> u32 {
        match self {
            GiftKind::Small => 15,
            GiftKind::Medium => 35,
            GiftKind::Big => 80,
        }
    }

    /// Visual & collision radius — generous and bright against the dark sky.
    pub fn radius(self) -> f32 {
        match self {
            GiftKind::Small => 0.48,
            GiftKind::Medium => 0.64,
            GiftKind::Big => 0.84,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Gift {
    pub id: u32,
    pub pos: Vec2,
    pub kind: GiftKind,
    pub style: u8,
    pub stream_id: u32,
}

/// Altitude tier multiplier: the higher you climb, the richer every present scores.
pub fn altitude_multiplier(y: f32) -> u32 {
    if y >= 102.0 {
        5
    } else if y >= 72.0 {
        4
    } else if y >= 46.0 {
        3
    } else if y >= 24.0 {
        2
    } else {
        1
    }
}

pub fn altitude_zone_name(y: f32) -> &'static str {
    if y >= 102.0 {
        "Starlight"
    } else if y >= 72.0 {
        "Aurora"
    } else if y >= 46.0 {
        "High Sky"
    } else if y >= 24.0 {
        "Cloud Deck"
    } else {
        "Valley"
    }
}

/// 0 at the start of a run, 1 once the sky opens up for huge high-speed leaps.
pub fn spread(x: f32) -> f32 {
    ((x - 80.0) / 1400.0).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    VerticalLadder,
    SplitHighways,
    SkyArch,
    DiamondCluster,
    AuroraSpire,
}

#[derive(Clone, Debug)]
pub struct World {
    pub anchors: Vec<Anchor>,
    pub gifts: Vec<Gift>,
    rng: Rng,
    next_id: u32,
    next_stream_id: u32,
    /// Horizontal cursor for the dependable base low-sky star line.
    low_cursor: f32,
    low_prev_y: f32,
    /// Horizontal cursor for layered mid/high/aurora non-linear sky formations.
    sector_cursor: f32,
    sector_index: u32,
    /// Highest altitude band generated so far for dynamic limitless climbing.
    extra_bands: Vec<f32>,
}

impl World {
    pub fn new(seed: u64) -> Self {
        let mut w = Self {
            anchors: Vec::new(),
            gifts: Vec::new(),
            rng: Rng::new(seed),
            next_id: 1,
            next_stream_id: 1,
            low_cursor: 0.0,
            low_prev_y: 20.0,
            sector_cursor: 48.0,
            sector_index: 0,
            extra_bands: Vec::new(),
        };
        w.seed_opening();
        w.extend(110.0, 60.0);
        w
    }

    fn id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn stream_id(&mut self) -> u32 {
        let id = self.next_stream_id;
        self.next_stream_id += 1;
        id
    }

    /// Place an anchor if it does not crowd an existing star.
    fn push_anchor(&mut self, pos: Vec2, kind: StarKind) -> bool {
        if pos.y < 12.0 {
            return false;
        }
        if self
            .anchors
            .iter()
            .any(|a| a.pos.distance_squared(pos) < MIN_ANCHOR_SEP * MIN_ANCHOR_SEP)
        {
            return false;
        }
        let id = self.id();
        self.anchors.push(Anchor { id, pos, kind });
        true
    }

    fn push_gift(&mut self, pos: Vec2, kind: GiftKind, stream_id: u32) {
        if pos.y < 6.5 {
            return;
        }
        // Keep gifts clear of star cores so stars always read unmistakably.
        if self
            .anchors
            .iter()
            .any(|a| a.pos.distance_squared(pos) < 2.2 * 2.2)
        {
            return;
        }
        let id = self.id();
        let style = (self.rng.next_u64() % GIFT_STYLES as u64) as u8;
        self.gifts.push(Gift {
            id,
            pos,
            kind,
            style,
            stream_id,
        });
    }

    /// Place a flowing ribbon of presents along a quadratic Bézier curve `(p0 -> ctrl -> p2)`.
    /// Higher curves automatically upgrade to richer Medium and Big presents.
    fn push_stream(&mut self, p0: Vec2, ctrl: Vec2, p2: Vec2, count: usize) {
        if count == 0 {
            return;
        }
        let sid = self.stream_id();
        let peak_i = count / 2;
        for i in 0..count {
            let t = if count == 1 {
                0.5
            } else {
                i as f32 / (count - 1) as f32
            };
            let inv = 1.0 - t;
            let pos = p0 * (inv * inv) + ctrl * (2.0 * inv * t) + p2 * (t * t);
            let kind = self.pick_gift_kind(pos.y, i == peak_i || i == count - 1);
            self.push_gift(pos, kind, sid);
        }
    }

    fn pick_gift_kind(&mut self, y: f32, is_accent: bool) -> GiftKind {
        let r = self.rng.next_f32();
        if y >= 72.0 {
            if is_accent || r < 0.45 {
                GiftKind::Big
            } else {
                GiftKind::Medium
            }
        } else if y >= 46.0 {
            if is_accent && r < 0.7 {
                GiftKind::Big
            } else if r < 0.65 {
                GiftKind::Medium
            } else {
                GiftKind::Small
            }
        } else if y >= 24.0 {
            if is_accent && r < 0.45 {
                GiftKind::Medium
            } else if r < 0.25 {
                GiftKind::Medium
            } else {
                GiftKind::Small
            }
        } else {
            GiftKind::Small
        }
    }

    /// Hand-crafted opening sequence so the very first 2 swings immediately teach both
    /// horizontal speed-building AND vertical climbing into a glowing stream of presents.
    fn seed_opening(&mut self) {
        // First welcoming star right ahead of the starting mountain peak at (0, 14).
        self.push_anchor(Vec2::new(9.5, 22.0), StarKind::Normal);
        // Second low star ahead for rhythmic horizontal momentum.
        self.push_anchor(Vec2::new(24.0, 21.0), StarKind::Normal);
        // Early vertical climber star right above the upswing!
        self.push_anchor(Vec2::new(28.5, 33.0), StarKind::Boost);
        // Third low star + an inviting mid-sky star.
        self.push_anchor(Vec2::new(39.0, 19.5), StarKind::Normal);
        self.push_anchor(Vec2::new(44.5, 42.0), StarKind::Normal);

        // Gentle teaser stream off the first swing rising toward the climber star.
        self.push_stream(
            Vec2::new(15.0, 17.5),
            Vec2::new(21.5, 25.5),
            Vec2::new(26.5, 29.0),
            4,
        );
        // Rewarding mid-sky ribbon flowing out from the first Boost Star!
        self.push_stream(
            Vec2::new(32.5, 34.5),
            Vec2::new(38.0, 41.5),
            Vec2::new(43.0, 38.0),
            6,
        );

        self.low_cursor = 54.0;
        self.low_prev_y = 19.5;
        self.sector_cursor = 52.0;
    }

    /// Generate stars and high present streams ahead of `to_x` and above `max_y`.
    pub fn extend(&mut self, to_x: f32, max_y: f32) {
        while self.low_cursor < to_x + 30.0 {
            self.gen_low_star();
        }
        while self.sector_cursor < to_x + 40.0 {
            self.gen_sector();
        }
        // Dynamic limitless upper sky: if the player climbs into the stratosphere,
        // keep populating radiant star bands above them!
        let needed_bands = (((max_y + 42.0) - 108.0) / 30.0).ceil().max(0.0) as usize;
        while self.extra_bands.len() < needed_bands {
            self.extra_bands.push((to_x - 70.0).max(0.0));
        }
        for band_idx in 0..self.extra_bands.len() {
            let base_y = 108.0 + band_idx as f32 * 30.0;
            let mut cursor = self.extra_bands[band_idx].max(to_x - 85.0);
            while cursor < to_x + 40.0 {
                let y = base_y + self.rng.range_f32(4.0, 22.0);
                let kind = if self.rng.next_f32() < 0.38 {
                    StarKind::Boost
                } else {
                    StarKind::Normal
                };
                self.push_anchor(Vec2::new(cursor, y), kind);
                let gap = self.rng.range_f32(18.0, 26.0);
                // High-altitude jackpot ribbon soaring between stratosphere stars!
                let p0 = Vec2::new(cursor + 3.0, y + 1.0);
                let ctrl = Vec2::new(cursor + gap * 0.5, y + self.rng.range_f32(7.0, 12.0));
                let p2 = Vec2::new(cursor + gap - 3.0, y + 1.5);
                self.push_stream(p0, ctrl, p2, 7);
                cursor += gap;
            }
            self.extra_bands[band_idx] = cursor;
        }
    }

    /// Discard entities far behind the camera to keep memory bounded.
    pub fn prune(&mut self, min_x: f32) {
        self.anchors.retain(|a| a.pos.x >= min_x);
        self.gifts.retain(|g| g.pos.x >= min_x);
    }

    fn gen_low_star(&mut self) {
        let x = self.low_cursor;
        let s = spread(x);
        let y = (self.low_prev_y + self.rng.range_f32(-3.2, 3.2)).clamp(LOW_Y_MIN, LOW_Y_MAX);
        self.push_anchor(Vec2::new(x, y), StarKind::Normal);
        self.low_prev_y = y;

        // Occasional modest teaser arc down low that curves upward to invite climbing.
        if self.rng.next_f32() < 0.25 {
            self.push_stream(
                Vec2::new(x + 3.0, y - 4.5),
                Vec2::new(x + 7.5, y - 1.0),
                Vec2::new(x + 11.0, y + 3.0),
                3,
            );
        }

        let lo = LOW_GAP_MIN + (LOW_GAP_MIN_FAR - LOW_GAP_MIN) * s;
        let hi = LOW_GAP_MAX + (LOW_GAP_MAX_FAR - LOW_GAP_MAX) * s;
        self.low_cursor += self.rng.range_f32(lo, hi);
    }

    fn pick_pattern(&mut self) -> Pattern {
        // Ensure a varied mix of vertical climbs and sweeping high-altitude set-pieces.
        let patterns = [
            Pattern::VerticalLadder,
            Pattern::SplitHighways,
            Pattern::SkyArch,
            Pattern::DiamondCluster,
            Pattern::AuroraSpire,
        ];
        let idx = ((self.sector_index as usize) + (self.rng.next_u64() as usize % 3)) % patterns.len();
        patterns[idx]
    }

    fn gen_sector(&mut self) {
        let x0 = self.sector_cursor;
        let pat = self.pick_pattern();
        self.sector_index += 1;

        let width = match pat {
            Pattern::VerticalLadder => self.gen_vertical_ladder(x0),
            Pattern::SplitHighways => self.gen_split_highways(x0),
            Pattern::SkyArch => self.gen_sky_arch(x0),
            Pattern::DiamondCluster => self.gen_diamond_cluster(x0),
            Pattern::AuroraSpire => self.gen_aurora_spire(x0),
        };
        self.sector_cursor = x0 + width;
    }

    /// Steep vertical climbing ladder of stars (Low -> Mid -> High -> Aurora) paired with
    /// an ascending stream of presents and a high-altitude launch ribbon out the top.
    fn gen_vertical_ladder(&mut self, x0: f32) -> f32 {
        let rungs = 4;
        let mut cx = x0 + 6.0;
        let mut cy = 27.0;
        let mut prev = Vec2::new(cx - 5.0, 20.0);
        for i in 0..rungs {
            let kind = if i == rungs - 1 || i == 1 {
                StarKind::Boost
            } else {
                StarKind::Normal
            };
            let pos = Vec2::new(cx, cy);
            self.push_anchor(pos, kind);

            // Ascending stream tucked right beside each climb rung.
            let p0 = prev + Vec2::new(2.5, 2.0);
            let p2 = pos + Vec2::new(3.5, 3.0);
            let ctrl = (p0 + p2) * 0.5 + Vec2::new(4.0, 1.5);
            self.push_stream(p0, ctrl, p2, 4);

            prev = pos;
            cx += self.rng.range_f32(5.0, 8.5);
            cy += self.rng.range_f32(11.0, 14.5);
        }

        // High-altitude exit star + sweeping rainbow stream out of the top!
        let exit = Vec2::new(cx + 15.0, cy - 3.0);
        self.push_anchor(exit, StarKind::Normal);
        self.push_stream(
            prev + Vec2::new(3.0, 3.0),
            Vec2::new((prev.x + exit.x) * 0.5, prev.y + 11.0),
            exit + Vec2::new(4.0, 2.0),
            8,
        );

        // Also place a mid-sky companion star further along so mid-altitude fliers flow cleanly.
        let mid_x = cx + 10.0;
        self.push_anchor(Vec2::new(mid_x, 35.0), StarKind::Normal);
        self.push_stream(
            Vec2::new(mid_x - 8.0, 32.0),
            Vec2::new(mid_x + 4.0, 40.0),
            Vec2::new(mid_x + 14.0, 34.0),
            6,
        );

        (exit.x - x0) + 16.0
    }

    /// Non-linear forked lanes: a brisk Mid Highway (~34m) AND a High Sky Highway (~58m),
    /// each laced with parabolic fling streams of presents.
    fn gen_split_highways(&mut self, x0: f32) -> f32 {
        let len = 68.0;
        let mid_y = self.rng.range_f32(31.0, 38.0);
        let high_y = self.rng.range_f32(54.0, 64.0);

        // Mid highway (3 stars)
        let mut mx = x0 + 8.0;
        for i in 0..3 {
            let y = mid_y + if i % 2 == 1 { 3.5 } else { -1.5 };
            let kind = if i == 0 { StarKind::Boost } else { StarKind::Normal };
            self.push_anchor(Vec2::new(mx, y), kind);
            let next_x = mx + self.rng.range_f32(17.5, 22.0);
            self.push_stream(
                Vec2::new(mx + 3.5, y - 2.0),
                Vec2::new((mx + next_x) * 0.5, y + 6.5),
                Vec2::new(next_x - 3.0, y + 1.0),
                6,
            );
            mx = next_x;
        }

        // High highway (3 wider-spaced soaring stars + rich high-value present streams!)
        let mut hx = x0 + 12.0;
        for i in 0..3 {
            let y = high_y + if i == 1 { 6.0 } else { 0.0 };
            let kind = if i == 1 { StarKind::Boost } else { StarKind::Normal };
            self.push_anchor(Vec2::new(hx, y), kind);
            let next_x = hx + self.rng.range_f32(20.0, 25.0);
            self.push_stream(
                Vec2::new(hx + 3.0, y + 1.5),
                Vec2::new((hx + next_x) * 0.5, y + 10.5),
                Vec2::new(next_x - 3.0, y + 2.0),
                8,
            );
            hx = next_x;
        }

        // Extra Aurora bonus star hovering above the fork crest!
        let apex_x = x0 + len * 0.52;
        let apex_y = high_y + 22.0;
        self.push_anchor(Vec2::new(apex_x, apex_y), StarKind::Boost);
        self.push_stream(
            Vec2::new(apex_x - 10.0, apex_y + 2.0),
            Vec2::new(apex_x, apex_y + 10.0),
            Vec2::new(apex_x + 12.0, apex_y + 1.0),
            7,
        );

        len
    }

    /// Giant cathedral arch of stars sweeping up to ~65m and curving back down, crowned with
    /// a dense rainbow stream of presents riding the ballistic crest.
    fn gen_sky_arch(&mut self, x0: f32) -> f32 {
        let span = 64.0;
        let peak_y = self.rng.range_f32(54.0, 68.0);
        let pts = [
            (0.08, 0.45, StarKind::Boost),
            (0.28, 0.78, StarKind::Normal),
            (0.50, 1.00, StarKind::Boost),
            (0.72, 0.80, StarKind::Normal),
            (0.92, 0.50, StarKind::Normal),
        ];
        let mut coords = Vec::with_capacity(pts.len());
        for (fx, fy, kind) in pts {
            let p = Vec2::new(x0 + span * fx, 16.0 + (peak_y - 16.0) * fy);
            self.push_anchor(p, kind);
            coords.push(p);
        }
        // Grand crest ribbon arching OVER the top of the cathedral!
        self.push_stream(
            coords[0] + Vec2::new(2.0, 6.0),
            coords[2] + Vec2::new(0.0, 12.0),
            coords[4] + Vec2::new(-2.0, 6.0),
            11,
        );
        // Inner swooping stream tucked underneath the arch.
        self.push_stream(
            coords[1] + Vec2::new(2.0, -5.0),
            coords[2] + Vec2::new(0.0, -7.0),
            coords[3] + Vec2::new(-2.0, -5.0),
            6,
        );

        span + 10.0
    }

    /// Vertical-and-horizontal sky jungle-gym: staggered diamond constellation where players
    /// can weave steeply upward or rip diagonally across fast streams.
    fn gen_diamond_cluster(&mut self, x0: f32) -> f32 {
        let cx = x0 + 30.0;
        let cy = self.rng.range_f32(42.0, 52.0);
        let left = Vec2::new(cx - 18.0, cy);
        let top = Vec2::new(cx, cy + 19.0);
        let mid = Vec2::new(cx, cy - 11.0);
        let right = Vec2::new(cx + 18.0, cy + 2.0);
        let crown = Vec2::new(cx + 8.0, cy + 34.0);

        self.push_anchor(left, StarKind::Normal);
        self.push_anchor(mid, StarKind::Boost);
        self.push_anchor(top, StarKind::Boost);
        self.push_anchor(right, StarKind::Normal);
        self.push_anchor(crown, StarKind::Boost);

        // Diagonal upward stream from left -> top -> crown
        self.push_stream(
            left + Vec2::new(3.0, 3.0),
            Vec2::new(cx - 5.0, cy + 16.0),
            top + Vec2::new(-2.0, 3.0),
            6,
        );
        self.push_stream(
            top + Vec2::new(3.0, 3.0),
            Vec2::new(cx + 9.0, cy + 29.0),
            crown + Vec2::new(8.0, 4.0),
            7,
        );
        // Fast center-line stream from mid -> right
        self.push_stream(
            mid + Vec2::new(3.0, 2.0),
            Vec2::new(cx + 10.0, cy - 1.0),
            right + Vec2::new(-2.0, -2.0),
            5,
        );

        62.0
    }

    /// Towering Aurora Spire climbing all the way into the 75-105m Aurora zone with
    /// jackpot Big-present ribbons!
    fn gen_aurora_spire(&mut self, x0: f32) -> f32 {
        let base_x = x0 + 14.0;
        let nodes = [
            (Vec2::new(base_x, 32.0), StarKind::Boost),
            (Vec2::new(base_x + 7.0, 48.0), StarKind::Normal),
            (Vec2::new(base_x + 15.0, 64.0), StarKind::Boost),
            (Vec2::new(base_x + 24.0, 81.0), StarKind::Boost),
            (Vec2::new(base_x + 39.0, 92.0), StarKind::Normal),
            (Vec2::new(base_x + 56.0, 86.0), StarKind::Boost),
        ];
        for (p, k) in nodes {
            self.push_anchor(p, k);
        }
        // Steep shimmering ascent ribbon
        self.push_stream(
            Vec2::new(base_x + 3.0, 38.0),
            Vec2::new(base_x + 16.0, 60.0),
            Vec2::new(base_x + 22.0, 77.0),
            7,
        );
        // Huge Aurora jackpot stream high across the northern lights!
        self.push_stream(
            Vec2::new(base_x + 27.0, 85.0),
            Vec2::new(base_x + 42.0, 102.0),
            Vec2::new(base_x + 59.0, 91.0),
            10,
        );
        // Mid-tier parallel safety-and-speed line underneath at ~38m
        self.push_anchor(Vec2::new(base_x + 26.0, 38.0), StarKind::Normal);
        self.push_anchor(Vec2::new(base_x + 46.0, 40.0), StarKind::Normal);
        self.push_stream(
            Vec2::new(base_x + 29.0, 40.0),
            Vec2::new(base_x + 36.0, 46.0),
            Vec2::new(base_x + 43.0, 41.0),
            5,
        );

        74.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic_and_non_overlapping() {
        let mut a = World::new(42);
        let mut b = World::new(42);
        a.extend(500.0, 90.0);
        b.extend(500.0, 90.0);
        assert_eq!(a.anchors.len(), b.anchors.len());
        assert_eq!(a.gifts.len(), b.gifts.len());
        for (x, y) in a.anchors.iter().zip(&b.anchors) {
            assert_eq!(x.pos, y.pos);
            assert_eq!(x.kind, y.kind);
        }
        for i in 0..a.anchors.len() {
            for j in (i + 1)..a.anchors.len() {
                let d = a.anchors[i].pos.distance(a.anchors[j].pos);
                assert!(
                    d >= MIN_ANCHOR_SEP - 0.01,
                    "anchors too close: {d} at {:?} and {:?}",
                    a.anchors[i].pos,
                    a.anchors[j].pos
                );
            }
        }
    }

    #[test]
    fn stars_and_present_streams_span_multiple_vertical_tiers() {
        let mut w = World::new(7);
        w.extend(600.0, 90.0);
        let low_stars = w.anchors.iter().filter(|a| a.pos.y < 24.0).count();
        let mid_stars = w
            .anchors
            .iter()
            .filter(|a| (24.0..50.0).contains(&a.pos.y))
            .count();
        let high_stars = w.anchors.iter().filter(|a| a.pos.y >= 50.0).count();
        assert!(low_stars >= 20, "low highway stars: {low_stars}");
        assert!(mid_stars >= 10, "mid tier stars: {mid_stars}");
        assert!(high_stars >= 10, "high tier stars: {high_stars}");

        // Presents are concentrated higher up in streams!
        let high_gifts = w.gifts.iter().filter(|g| g.pos.y >= 24.0).count();
        let low_gifts = w.gifts.iter().filter(|g| g.pos.y < 24.0).count();
        assert!(
            high_gifts > low_gifts * 3,
            "presents should live mostly higher up: high={high_gifts}, low={low_gifts}"
        );
    }

    #[test]
    fn stratosphere_extends_dynamically_above_high_altitude() {
        let mut w = World::new(19);
        w.extend(200.0, 140.0);
        let strat_stars = w.anchors.iter().filter(|a| a.pos.y >= 110.0).count();
        assert!(
            strat_stars >= 4,
            "should generate stratosphere stars when climbing high: {strat_stars}"
        );
    }

    #[test]
    fn prune_discards_behind_min_x() {
        let mut w = World::new(5);
        w.extend(400.0, 80.0);
        w.prune(180.0);
        assert!(w.anchors.iter().all(|a| a.pos.x >= 180.0));
        assert!(w.gifts.iter().all(|g| g.pos.x >= 180.0));
    }
}
