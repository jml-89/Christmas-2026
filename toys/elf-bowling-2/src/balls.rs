/// The 6 selectable Workshop Special Balls in Elf Bowling 2.
/// Every ball shares the 4-tap swing and adds a skill-timed 5th-tap Mid-Roll Power!
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BallKind {
    /// Splits into 3 (or 5 with Mega Split) live rigid-body bowling balls mid-roll!
    TripleSplit = 0,
    /// Physically grows bigger & heavier as it rolls (resists wind!); 5th tap triggers Mega Slam shockwave!
    Avalanche = 1,
    /// Festive explosive orb; requires a timed 5th tap right in the pocket to detonate!
    CrackerBomb = 2,
    /// Bouncy golden star ball with 1 built-in Edge-Save bounce; 5th tap curves sharply toward elves!
    StarPinball = 3,
    /// Rolls like any other ball until the 5th tap opens a singularity that drags the rack into one heap, then bursts!
    BlackHole = 4,
    /// The bigger-is-better ball: 5th tap inflates it to well over twice the size and three times the weight!
    JumboJingle = 5,
}

impl BallKind {
    pub const ALL: [BallKind; 6] = [
        BallKind::TripleSplit,
        BallKind::Avalanche,
        BallKind::CrackerBomb,
        BallKind::StarPinball,
        BallKind::BlackHole,
        BallKind::JumboJingle,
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
            BallKind::BlackHole => "Black Hole Bauble",
            BallKind::JumboJingle => "Jumbo Jingle",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "Split",
            BallKind::Avalanche => "Snowball",
            BallKind::CrackerBomb => "Bomb",
            BallKind::StarPinball => "Pinball",
            BallKind::BlackHole => "Hole",
            BallKind::JumboJingle => "Jumbo",
        }
    }

    pub fn power_verb(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "SPLIT!",
            BallKind::Avalanche => "MEGA SLAM!",
            BallKind::CrackerBomb => "DETONATE!",
            BallKind::StarPinball => "MAGNET CURVE!",
            BallKind::BlackHole => "SINGULARITY!",
            BallKind::JumboJingle => "EMBIGGEN!",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "Time your split for wide lanes or twin islands — side balls can fall off!",
            BallKind::Avalanche => "Heavy wind-cutter that grows as it rolls — 5th tap for Mega Slam!",
            BallKind::CrackerBomb => "No auto-fuse! Time your 5th tap in the pocket to detonate!",
            BallKind::StarPinball => "1 Edge-Save bounce off rails/cliffs — 5th tap curves toward nearby elves!",
            BallKind::BlackHole => {
                "5th tap in the middle of the rack: everything nearby is dragged in, then blown out!"
            }
            BallKind::JumboJingle => "5th tap just before the rack to inflate into a lane-filling steamroller!",
        }
    }

    pub fn accent_css(self) -> &'static str {
        match self {
            BallKind::TripleSplit => "#38bdf8",
            BallKind::Avalanche => "#a5f3fc",
            BallKind::CrackerBomb => "#f43f5e",
            BallKind::StarPinball => "#fbbf24",
            BallKind::BlackHole => "#a78bfa",
            BallKind::JumboJingle => "#4ade80",
        }
    }

    /// Base radius multiplier relative to standard `BALL_RADIUS`.
    pub fn base_radius_scale(self) -> f32 {
        match self {
            BallKind::TripleSplit => 0.98,
            BallKind::Avalanche => 0.90, // starts nimble, swells up to 1.32x
            BallKind::CrackerBomb => 1.00,
            BallKind::StarPinball => 0.95,
            BallKind::BlackHole => 0.94,
            BallKind::JumboJingle => 1.04, // before the 5th tap makes it 2.3x bigger again
        }
    }

    /// Base mass multiplier relative to standard `BALL_MASS`.
    pub fn base_mass_scale(self) -> f32 {
        match self {
            BallKind::TripleSplit => 0.94,
            BallKind::Avalanche => 1.05, // grows up to ~2.35x and resists crosswind!
            BallKind::CrackerBomb => 0.90,
            BallKind::StarPinball => 0.86,
            BallKind::BlackHole => 1.00,
            BallKind::JumboJingle => 1.08,
        }
    }

    /// Base speed multiplier.
    pub fn speed_mult(self) -> f32 {
        match self {
            BallKind::TripleSplit => 1.00,
            BallKind::Avalanche => 0.93,
            BallKind::CrackerBomb => 0.96,
            BallKind::StarPinball => 1.06,
            BallKind::BlackHole => 0.98,
            BallKind::JumboJingle => 0.95,
        }
    }

    /// Number of built-in edge-save bounces before the ball can gutter or fall off a sky-edge.
    pub fn built_in_edge_saves(self) -> u8 {
        match self {
            BallKind::StarPinball => 1,
            _ => 0,
        }
    }

    /// Primary accent RGB for spark trails & burst FX.
    pub fn trail_rgb(self) -> [f32; 3] {
        match self {
            BallKind::TripleSplit => [0.28, 0.84, 1.0],
            BallKind::Avalanche => [0.88, 0.96, 1.0],
            BallKind::CrackerBomb => [1.0, 0.32, 0.24],
            BallKind::StarPinball => [1.0, 0.84, 0.24],
            BallKind::BlackHole => [0.66, 0.44, 1.0],
            BallKind::JumboJingle => [0.36, 0.95, 0.50],
        }
    }
}
