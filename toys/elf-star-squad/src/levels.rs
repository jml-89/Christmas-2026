//! The four trees the Elf Star Squad has to crown, from a cottage fir to the North Pole giant.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelId {
    CottageFir = 0,
    VillageSpruce = 1,
    WorkshopPine = 2,
    NorthPoleGiant = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct LevelSpec {
    /// Elves in the finished tower, including the anchor elf and the Star Bearer.
    pub tower_height: usize,
    /// Half-width of the balloon's sweep across the tower (world units).
    pub sweep_amp: f32,
    /// Sweep angular rate at the start of the level (rad/s).
    pub sweep_rate: f32,
    /// Extra sweep rate added for every elf already in the tower.
    pub sweep_rate_per_elf: f32,
    /// Peak gust strength (0 = dead calm).
    pub wind: f32,
    /// Chance (0..1) that a recruit is a wide baker or a tiny apprentice instead of a regular elf.
    pub odd_elf_chance: f32,
}

impl LevelId {
    pub const ALL: [LevelId; 4] = [
        LevelId::CottageFir,
        LevelId::VillageSpruce,
        LevelId::WorkshopPine,
        LevelId::NorthPoleGiant,
    ];

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            LevelId::CottageFir => "Cottage Fir",
            LevelId::VillageSpruce => "Village Spruce",
            LevelId::WorkshopPine => "Workshop Pine",
            LevelId::NorthPoleGiant => "North Pole Giant",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            LevelId::CottageFir => "A calm night and a little fir: six elves tall",
            LevelId::VillageSpruce => "A light breeze over the village square: nine elves tall",
            LevelId::WorkshopPine => "Gusts whistle round the workshop: twelve elves tall",
            LevelId::NorthPoleGiant => "The great tree in a blizzard: sixteen elves tall",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            LevelId::CottageFir => "elf-star-squad-best-0",
            LevelId::VillageSpruce => "elf-star-squad-best-1",
            LevelId::WorkshopPine => "elf-star-squad-best-2",
            LevelId::NorthPoleGiant => "elf-star-squad-best-3",
        }
    }

    pub fn spec(self) -> LevelSpec {
        match self {
            LevelId::CottageFir => LevelSpec {
                tower_height: 6,
                sweep_amp: 2.2,
                sweep_rate: 1.1,
                sweep_rate_per_elf: 0.02,
                wind: 0.0,
                odd_elf_chance: 0.0,
            },
            LevelId::VillageSpruce => LevelSpec {
                tower_height: 9,
                sweep_amp: 2.4,
                sweep_rate: 1.25,
                sweep_rate_per_elf: 0.025,
                wind: 0.7,
                odd_elf_chance: 0.25,
            },
            LevelId::WorkshopPine => LevelSpec {
                tower_height: 12,
                sweep_amp: 2.6,
                sweep_rate: 1.4,
                sweep_rate_per_elf: 0.03,
                wind: 1.5,
                odd_elf_chance: 0.4,
            },
            LevelId::NorthPoleGiant => LevelSpec {
                tower_height: 16,
                sweep_amp: 2.8,
                sweep_rate: 1.5,
                sweep_rate_per_elf: 0.03,
                wind: 2.4,
                odd_elf_chance: 0.5,
            },
        }
    }
}
