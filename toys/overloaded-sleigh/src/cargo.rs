use engine::sim::Rng;

/// Playable loading shifts selectable from the top bar or keys 1-3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShiftMode {
    CalmShift,
    BlizzardRush,
    FruitcakeExpress,
}

impl ShiftMode {
    pub const ALL: [ShiftMode; 3] = [
        ShiftMode::CalmShift,
        ShiftMode::BlizzardRush,
        ShiftMode::FruitcakeExpress,
    ];

    pub fn index(self) -> usize {
        match self {
            ShiftMode::CalmShift => 0,
            ShiftMode::BlizzardRush => 1,
            ShiftMode::FruitcakeExpress => 2,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn short_name(self) -> &'static str {
        match self {
            ShiftMode::CalmShift => "Calm Shift",
            ShiftMode::BlizzardRush => "Blizzard Rush",
            ShiftMode::FruitcakeExpress => "Fruitcake Express",
        }
    }

    pub fn storage_suffix(self) -> &'static str {
        match self {
            ShiftMode::CalmShift => "calm",
            ShiftMode::BlizzardRush => "blizzard",
            ShiftMode::FruitcakeExpress => "fruitcake",
        }
    }

    pub fn score_mult(self) -> f32 {
        match self {
            ShiftMode::CalmShift => 1.0,
            ShiftMode::BlizzardRush => 1.35,
            ShiftMode::FruitcakeExpress => 1.60,
        }
    }

    pub fn swing_speed_scale(self) -> f32 {
        match self {
            ShiftMode::CalmShift => 1.0,
            ShiftMode::BlizzardRush => 1.18,
            ShiftMode::FruitcakeExpress => 1.10,
        }
    }

    pub fn wind_scale(self) -> f32 {
        match self {
            ShiftMode::CalmShift => 0.78,
            ShiftMode::BlizzardRush => 1.55,
            ShiftMode::FruitcakeExpress => 1.15,
        }
    }
}

/// Seven festive holiday cargo types with distinct physical weight, shape, grip, and wind catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CargoKind {
    GiftBox,
    LongParcel,
    Fruitcake,
    Snowman,
    PineTree,
    GingerbreadHouse,
    OrnamentCrate,
}

#[derive(Clone, Copy, Debug)]
pub struct CargoSpec {
    pub name: &'static str,
    pub tag: &'static str,
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    pub mass: f32,
    /// Effective support grip ratio (higher = steadier edge tolerance, lower = more slippery).
    pub grip: f32,
    /// Relative cross-section catching horizontal wind gusts.
    pub wind_area: f32,
    pub points: u32,
    pub bouncy: bool,
}

impl CargoKind {
    pub const ALL: [CargoKind; 7] = [
        CargoKind::GiftBox,
        CargoKind::LongParcel,
        CargoKind::Fruitcake,
        CargoKind::Snowman,
        CargoKind::PineTree,
        CargoKind::GingerbreadHouse,
        CargoKind::OrnamentCrate,
    ];

    pub const fn spec(self) -> CargoSpec {
        match self {
            CargoKind::GiftBox => CargoSpec {
                name: "Gift Box",
                tag: "Balanced",
                width: 1.58,
                height: 1.02,
                depth: 1.24,
                mass: 1.10,
                grip: 0.96,
                wind_area: 1.00,
                points: 100,
                bouncy: false,
            },
            CargoKind::LongParcel => CargoSpec {
                name: "Ski Box",
                tag: "Wide Bridge",
                width: 2.28,
                height: 0.72,
                depth: 1.14,
                mass: 1.28,
                grip: 0.98,
                wind_area: 1.38,
                points: 110,
                bouncy: false,
            },
            CargoKind::Fruitcake => CargoSpec {
                name: "Grandma's Fruitcake",
                tag: "3x Heavy!",
                width: 1.26,
                height: 0.76,
                depth: 1.06,
                mass: 3.35,
                grip: 0.98,
                wind_area: 0.50,
                points: 165,
                bouncy: false,
            },
            CargoKind::Snowman => CargoSpec {
                name: "Jolly Snowman",
                tag: "Tall & Bouncy",
                width: 1.24,
                height: 1.52,
                depth: 1.20,
                mass: 1.05,
                grip: 0.91,
                wind_area: 1.22,
                points: 145,
                bouncy: true,
            },
            CargoKind::PineTree => CargoSpec {
                name: "Potted Spruce",
                tag: "Tall Sail",
                width: 1.34,
                height: 1.64,
                depth: 1.30,
                mass: 0.95,
                grip: 0.92,
                wind_area: 1.52,
                points: 150,
                bouncy: false,
            },
            CargoKind::GingerbreadHouse => CargoSpec {
                name: "Gingerbread Cottage",
                tag: "Sturdy & Cozy",
                width: 1.76,
                height: 1.16,
                depth: 1.26,
                mass: 1.65,
                grip: 0.97,
                wind_area: 1.05,
                points: 135,
                bouncy: false,
            },
            CargoKind::OrnamentCrate => CargoSpec {
                name: "Golden Snowglobe",
                tag: "2x Pts • Slick",
                width: 1.16,
                height: 1.12,
                depth: 1.16,
                mass: 1.35,
                grip: 0.85,
                wind_area: 0.85,
                points: 220,
                bouncy: true,
            },
        }
    }

    /// Normalized mass in `[0.0, 1.0]` for audio pitch & camera thump scaling.
    pub fn mass_norm(self) -> f32 {
        ((self.spec().mass - 0.85) / 2.6).clamp(0.0, 1.0)
    }
}

/// Number of festive gift-wrap color styles for GiftBox and LongParcel.
pub const GIFT_STYLES: u8 = 4;

/// Pick the next cargo kind and color style based on stack progress and shift mode.
pub fn pick_next_cargo(
    rng: &mut Rng,
    stack_len: usize,
    mode: ShiftMode,
    prev: Option<CargoKind>,
) -> (CargoKind, u8) {
    let style = (rng.next_u64() % GIFT_STYLES as u64) as u8;

    // First two drops are always friendly foundation builders.
    if stack_len == 0 {
        let kind = match rng.next_u64() % 3 {
            0 => CargoKind::LongParcel,
            1 => CargoKind::GingerbreadHouse,
            _ => CargoKind::GiftBox,
        };
        return (kind, style);
    }

    let weights: [(CargoKind, f32); 7] = match mode {
        ShiftMode::CalmShift => {
            if stack_len < 3 {
                [
                    (CargoKind::GiftBox, 3.2),
                    (CargoKind::LongParcel, 2.4),
                    (CargoKind::GingerbreadHouse, 2.2),
                    (CargoKind::Snowman, 1.2),
                    (CargoKind::PineTree, 0.9),
                    (CargoKind::Fruitcake, 0.8),
                    (CargoKind::OrnamentCrate, 0.6),
                ]
            } else {
                [
                    (CargoKind::GiftBox, 2.3),
                    (CargoKind::LongParcel, 1.8),
                    (CargoKind::GingerbreadHouse, 1.8),
                    (CargoKind::Fruitcake, 1.6),
                    (CargoKind::Snowman, 1.5),
                    (CargoKind::PineTree, 1.4),
                    (CargoKind::OrnamentCrate, 1.2),
                ]
            }
        }
        ShiftMode::BlizzardRush => [
            (CargoKind::GiftBox, 1.8),
            (CargoKind::LongParcel, 1.7),
            (CargoKind::GingerbreadHouse, 1.5),
            (CargoKind::Fruitcake, 1.9),
            (CargoKind::Snowman, 1.6),
            (CargoKind::PineTree, 1.8),
            (CargoKind::OrnamentCrate, 1.7),
        ],
        ShiftMode::FruitcakeExpress => [
            (CargoKind::GiftBox, 1.0),
            (CargoKind::LongParcel, 1.4),
            (CargoKind::GingerbreadHouse, 1.2),
            (CargoKind::Fruitcake, 3.4),
            (CargoKind::Snowman, 2.1),
            (CargoKind::PineTree, 1.9),
            (CargoKind::OrnamentCrate, 1.4),
        ],
    };

    let mut total = 0.0_f32;
    for &(k, w) in &weights {
        let adj = if Some(k) == prev { w * 0.35 } else { w };
        total += adj;
    }

    let mut pick = rng.range_f32(0.0, total);
    for &(k, w) in &weights {
        let adj = if Some(k) == prev { w * 0.35 } else { w };
        if pick <= adj {
            return (k, style);
        }
        pick -= adj;
    }

    (CargoKind::GiftBox, style)
}

/// Altitude zones & festive rank titles as the sleigh stack climbs into the sky.
pub fn altitude_zone(height_m: f32) -> (usize, &'static str, &'static str) {
    if height_m < 6.0 {
        (0, "Workshop Courtyard", "Workshop Rookie")
    } else if height_m < 13.0 {
        (1, "Pine Canopy", "Pine-Top Loader")
    } else if height_m < 21.0 {
        (2, "Cloud Deck", "Cloud Captain")
    } else if height_m < 30.0 {
        (3, "Aurora Borealis", "Aurora Architect")
    } else {
        (4, "North Star Summit", "North Star Legend")
    }
}
