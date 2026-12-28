use glam::Vec2;

/// Fixed-timestep accumulator with frame-delta clamping so tab switches never explode physics.
#[derive(Clone, Debug)]
pub struct FixedTimestep {
    dt: f32,
    max_frame_dt: f32,
    accumulator: f32,
}

impl FixedTimestep {
    pub fn new(dt: f32) -> Self {
        Self {
            dt,
            max_frame_dt: 0.1,
            accumulator: 0.0,
        }
    }

    pub fn dt(&self) -> f32 {
        self.dt
    }

    pub fn advance(&mut self, frame_dt: f32, mut step_fn: impl FnMut(f32)) -> u32 {
        let clamped = frame_dt.clamp(0.0, self.max_frame_dt);
        self.accumulator += clamped;
        let mut steps = 0;
        while self.accumulator >= self.dt {
            step_fn(self.dt);
            self.accumulator -= self.dt;
            steps += 1;
        }
        steps
    }

    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }
}

/// Deterministic XorShift64 PRNG for repeatable simulations and replays.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Seeds are scrambled (one SplitMix64 round) before use. XorShift moves a small state only
    /// a little per step, so taking the seed as the state would start every stream seeded
    /// below about a million at almost exactly `0.0`, with neighbouring seeds in step.
    pub fn new(seed: u64) -> Self {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        Self {
            // XorShift never leaves zero; only one seed in 2^64 scrambles to it.
            state: if z == 0 { 0x9E37_79B9_7F4A_7C15 } else { z },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns a float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

/// Output of a drag-flick gesture on normalized screen coordinates `(0..1, 0..1)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlickPreview {
    /// Normalized throw power in `[0.0, 1.0]`.
    pub power: f32,
    /// Horizontal aim angle in radians (negative = left, positive = right).
    pub aim_angle: f32,
    /// Normalized lateral spin in `[-1.0, 1.0]` (negative = hook left, positive = hook right).
    pub spin: f32,
    /// Whether the gesture exceeds the minimum threshold to actually launch.
    pub is_valid_throw: bool,
}

#[derive(Clone, Copy, Debug)]
struct DragSample {
    pos: Vec2,
    time_s: f32,
}

/// Tracks a mouse or touch drag-flick gesture (drag upward toward the pins to throw,
/// curl the end of your stroke left/right to add hook spin).
#[derive(Clone, Debug, Default)]
pub struct DragFlickTracker {
    active: bool,
    start: Vec2,
    samples: Vec<DragSample>,
}

impl DragFlickTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn start_pos(&self) -> Vec2 {
        self.start
    }

    pub fn begin(&mut self, norm_pos: Vec2, time_s: f32) {
        self.active = true;
        self.start = norm_pos;
        self.samples.clear();
        self.samples.push(DragSample { pos: norm_pos, time_s });
    }

    pub fn update(&mut self, norm_pos: Vec2, time_s: f32) {
        if !self.active {
            return;
        }
        self.samples.push(DragSample { pos: norm_pos, time_s });
        if self.samples.len() > 64 {
            self.samples.remove(0);
        }
    }

    pub fn preview(&self) -> Option<FlickPreview> {
        if !self.active || self.samples.is_empty() {
            return None;
        }
        let end = *self.samples.last()?;
        let delta = end.pos - self.start;
        // Screen Y increases downward, so dragging upward produces negative delta.y.
        let upward = -delta.y;

        if upward <= 0.015 {
            return Some(FlickPreview {
                power: 0.0,
                aim_angle: 0.0,
                spin: 0.0,
                is_valid_throw: false,
            });
        }

        // Combine drag distance and recent flick velocity so both deliberate drags and quick flicks feel great.
        let dist_power = ((upward - 0.03) / 0.36).clamp(0.0, 1.0);

        let recent_start = self
            .samples
            .iter()
            .rev()
            .find(|s| (end.time_s - s.time_s) >= 0.06)
            .copied()
            .unwrap_or(self.samples[0]);
        let dt = (end.time_s - recent_start.time_s).max(0.016);
        let recent_up_vel = (-(end.pos.y - recent_start.pos.y) / dt).max(0.0);
        let vel_power = ((recent_up_vel - 0.25) / 1.8).clamp(0.0, 1.0);

        let power = (dist_power * 0.65 + vel_power * 0.35).clamp(0.18, 1.0);

        // Aim angle from overall drag vector (clamped to +/- 17 deg)
        let raw_angle = (delta.x / upward.max(0.08)).atan();
        let aim_angle = raw_angle.clamp(-0.30, 0.30);

        // Spin from stroke curvature: compare recent horizontal slope vs overall horizontal slope
        let mid_idx = self.samples.len() / 2;
        let mid = self.samples[mid_idx];
        let first_half = mid.pos - self.start;
        let second_half = end.pos - mid.pos;
        let curvature = if (-first_half.y) > 0.02 && (-second_half.y) > 0.02 {
            let slope1 = first_half.x / (-first_half.y).max(0.04);
            let slope2 = second_half.x / (-second_half.y).max(0.04);
            ((slope2 - slope1) * 0.85).clamp(-1.0, 1.0)
        } else {
            0.0
        };

        let is_valid_throw = upward >= 0.055;

        Some(FlickPreview {
            power,
            aim_angle,
            spin: curvature,
            is_valid_throw,
        })
    }

    pub fn end(&mut self, norm_pos: Vec2, time_s: f32) -> Option<FlickPreview> {
        if !self.active {
            return None;
        }
        self.update(norm_pos, time_s);
        let preview = self.preview();
        self.active = false;
        self.samples.clear();
        preview.filter(|p| p.is_valid_throw)
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.samples.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small seeds (`1..=1000`, the range every test sweep uses) must give as varied a stream
    /// as large ones: each of the first few draws should cover `[0, 1)` evenly across seeds.
    #[test]
    fn small_seeds_give_well_spread_early_draws() {
        const SEEDS: u64 = 1000;
        const BUCKETS: usize = 10;
        for draw in 0..4 {
            let mut hist = [0u32; BUCKETS];
            for seed in 1..=SEEDS {
                let mut rng = Rng::new(seed);
                let mut v = 0.0;
                for _ in 0..=draw {
                    v = rng.next_f32();
                }
                assert!((0.0..1.0).contains(&v));
                hist[(v * BUCKETS as f32) as usize] += 1;
            }
            // 100 expected per bucket; a fair generator stays well inside 60..=140.
            assert!(
                hist.iter().all(|&n| (60..=140).contains(&n)),
                "draw {draw} is unevenly spread over seeds 1..={SEEDS}: {hist:?}"
            );
        }
    }

    /// Neighbouring seeds must not give neighbouring streams.
    #[test]
    fn neighbouring_seeds_are_uncorrelated() {
        let first = |seed| Rng::new(seed).next_f32();
        let n = 2000u64;
        let mean_gap = (1..=n).map(|s| (first(s) - first(s + 1)).abs()).sum::<f32>() / n as f32;
        // Independent uniform draws differ by 1/3 on average.
        assert!((0.28..0.39).contains(&mean_gap), "mean gap {mean_gap}");
    }

    #[test]
    fn zero_seed_still_produces_a_stream() {
        let mut rng = Rng::new(0);
        let a = rng.next_u64();
        let b = rng.next_u64();
        assert!(a != 0 && b != 0 && a != b);
    }

    #[test]
    fn straight_upward_flick_has_zero_aim_and_spin() {
        let mut tracker = DragFlickTracker::new();
        tracker.begin(Vec2::new(0.5, 0.85), 0.0);
        tracker.update(Vec2::new(0.5, 0.65), 0.08);
        let flick = tracker.end(Vec2::new(0.5, 0.45), 0.16).expect("valid upward flick");
        assert!(flick.power > 0.7);
        assert!(flick.aim_angle.abs() < 1e-4);
        assert!(flick.spin.abs() < 1e-4);
    }

    #[test]
    fn curved_flick_left_produces_negative_spin() {
        let mut tracker = DragFlickTracker::new();
        tracker.begin(Vec2::new(0.5, 0.85), 0.0);
        tracker.update(Vec2::new(0.52, 0.65), 0.07);
        tracker.update(Vec2::new(0.44, 0.48), 0.14);
        let flick = tracker.end(Vec2::new(0.38, 0.38), 0.19).expect("valid curved flick");
        assert!(flick.spin < -0.2, "expected left hook spin, got {}", flick.spin);
    }

    #[test]
    fn tiny_tap_is_ignored() {
        let mut tracker = DragFlickTracker::new();
        tracker.begin(Vec2::new(0.5, 0.85), 0.0);
        let flick = tracker.end(Vec2::new(0.5, 0.83), 0.05);
        assert!(flick.is_none());
    }
}
