/// The 4 selectable Workshop Special Balls in Elf Bowling 2.
/// Every ball shares the intuitive 4-tap swing and adds a signature 5th-tap Mid-Roll Power!
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BallKind {
    /// Splits into 3 (or 5 with Mega Split) live rigid-body bowling balls mid-roll!
    TripleSplit = 0,
    /// Physically grows bigger & heavier as it rolls; 5th tap triggers Mega Slam shockwave!
    Avalanche = 1,
    /// Festive explosive orb; 5th tap detonates a radial blast (also auto-pops on hard elf hit).
    CrackerBomb = 2,
    /// Bouncy golden star ball that ricochets off side walls instead of guttering; 5th tap magnet-snaps at elves!
    StarPinball = 3,
}

impl BallKind {
    pub const ALL: [BallKind; 4] = [
        BallKind::TripleSplit,
        BallKind::Avalanche,
        BallKind::CrackerBomb,
        BallKind::StarPinball,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::from_index((self as usize) + 1)
    }

    pub fn prev(self) -> Self {
        Self::from_index((self as usize + Self::ALL.len() - 1) % Self::ALL.len())
    }

    pub fn name(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "Triple Split",
            BallKind::Avalanche => "Avalanche",
            BallKind::CrackerBomb => "Cracker Bomb",
            BallKind::StarPinball => "Star Pinball",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "Split",
            BallKind::Avalanche => "Snowball",
            BallKind::CrackerBomb => "Bomb",
            BallKind::StarPinball => "Pinball",
        }
    }

    pub fn power_verb(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "SPLIT!",
            BallKind::Avalanche => "MEGA SLAM!",
            BallKind::CrackerBomb => "DETONATE!",
            BallKind::StarPinball => "MAGNET SNAP!",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "Tap mid-roll to burst into 3 live bowling balls!",
            BallKind::Avalanche => "Grows bigger as it rolls — tap mid-roll for a Mega Slam shockwave!",
            BallKind::CrackerBomb => "Tap right near the elves to detonate a festive blast!",
            BallKind::StarPinball => "Bounces off walls (no gutters!) — tap to Magnet-Snap at elves!",
        }
    }

    pub fn accent_css(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "#38bdf8",
            BallKind::Avalanche => "#a5f3fc",
            BallKind::CrackerBomb => "#f43f5e",
            BallKind::StarPinball => "#fbbf24",
        }
    }

    /// Base radius multiplier relative to standard `BALL_RADIUS`.
    pub fn base_radius_scale(self) -> f32 {
        match self {
            BallKind::TripleSplit => 1.00,
            BallKind::Avalanche => 0.90, // starts nimble, swells up to 1.55x!
            BallKind::CrackerBomb => 1.04,
            BallKind::StarPinball => 0.96,
        }
    }

    /// Base mass multiplier relative to standard `BALL_MASS`.
    pub fn base_mass_scale(self) -> f32 {
        match self {
            BallKind::TripleSplit => 0.98,
            BallKind::Avalanche => 0.95, // grows up to 2.6x!
            BallKind::CrackerBomb => 0.92,
            BallKind::StarPinball => 0.90,
        }
    }

    /// Base speed multiplier.
    pub fn speed_mult(self) -> f32 {
        match self {
            BallKind::TripleSplit => 1.02,
            BallKind::Avalanche => 0.96,
            BallKind::CrackerBomb => 0.98,
            BallKind::StarPinball => 1.08,
        }
    }

    /// Whether this ball inherently bounces off lane side-rails even when the stage has open gutters.
    pub fn has_built_in_rail_bounce(self) -> bool {
        matches!(self, BallKind::StarPinball)
    }

    /// Primary accent RGB for spark trails & burst FX.
    pub fn trail_rgb(self) -> [f32; 3] {
        match self {
            BallKind::TripleSplit => [0.28, 0.84, 1.0],
            BallKind::Avalanche => [0.88, 0.96, 1.0],
            BallKind::CrackerBomb => [1.0, 0.32, 0.24],
            BallKind::StarPinball => [1.0, 0.84, 0.24],
        }
    }
}
