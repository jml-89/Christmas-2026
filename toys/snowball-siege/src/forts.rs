#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FortId {
    GingerbreadGate = 0,
    FrostingTower = 1,
    CandyCitadel = 2,
}

impl FortId {
    pub const ALL: [FortId; 3] = [
        FortId::GingerbreadGate,
        FortId::FrostingTower,
        FortId::CandyCitadel,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::from_index((self as usize) + 1)
    }

    pub fn name(self) -> &'static str {
        match self {
            FortId::GingerbreadGate => "Gingerbread Gatehouse",
            FortId::FrostingTower => "Frosting Watchtower",
            FortId::CandyCitadel => "Candy Citadel",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            FortId::GingerbreadGate => "Cookie Arch • Ornament Keg Inside",
            FortId::FrostingTower => "3-Story Ice Spire • Front Parapet",
            FortId::CandyCitadel => "Twin Bunkers • Chain-Reaction Bridge",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            FortId::GingerbreadGate => "snowball_siege_best_gatehouse",
            FortId::FrostingTower => "snowball_siege_best_watchtower",
            FortId::CandyCitadel => "snowball_siege_best_citadel",
        }
    }

    pub fn shot_limit(self) -> u8 {
        match self {
            FortId::GingerbreadGate => 4,
            FortId::FrostingTower => 5,
            FortId::CandyCitadel => 5,
        }
    }

    pub fn blueprint(self) -> FortBlueprint {
        match self {
            FortId::GingerbreadGate => build_gingerbread_gate(),
            FortId::FrostingTower => build_frosting_tower(),
            FortId::CandyCitadel => build_candy_citadel(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMaterial {
    Gingerbread,
    Ice,
    CandyBeam,
    OrnamentKeg,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockSpec {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub material: BlockMaterial,
}

#[derive(Clone, Copy, Debug)]
pub struct ElfSpawn {
    pub x: f32,
    pub y: f32,
    pub name: &'static str,
    pub archetype: u8,
}

#[derive(Clone, Debug)]
pub struct FortBlueprint {
    pub blocks: Vec<BlockSpec>,
    pub elves: Vec<ElfSpawn>,
}

/// Helper to place a block whose bottom sits cleanly at `bottom_y`.
fn block_on(x: f32, bottom_y: f32, w: f32, h: f32, material: BlockMaterial) -> BlockSpec {
    BlockSpec {
        x,
        y: bottom_y + h * 0.5,
        w,
        h,
        material,
    }
}

/// Fort 1: Classic Gingerbread Gatehouse — twin cookie towers, ice skylight, courtyard keg, 3 elves.
fn build_gingerbread_gate() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Ground story pillars (height 2.2)
    b.push(block_on(7.0, 0.0, 0.52, 2.2, Gingerbread));
    b.push(block_on(9.4, 0.0, 0.52, 2.2, Gingerbread));
    b.push(block_on(11.8, 0.0, 0.52, 2.2, Gingerbread));

    // Explosive Ornament Keg tucked right in the left gatehouse bay!
    b.push(block_on(8.2, 0.0, 0.68, 0.78, OrnamentKeg));

    // Main horizontal lintel beams spanning both bays (bottom y = 2.2, h = 0.36 -> top = 2.56)
    b.push(block_on(8.2, 2.2, 2.95, 0.36, CandyBeam));
    b.push(block_on(10.6, 2.2, 2.95, 0.36, CandyBeam));

    // Second story brittle ice walls + center gingerbread turret (bottom y = 2.56, h = 1.65 -> top = 4.21)
    b.push(block_on(7.35, 2.56, 0.46, 1.65, Ice));
    b.push(block_on(9.4, 2.56, 0.50, 1.65, Gingerbread));
    b.push(block_on(11.45, 2.56, 0.46, 1.65, Ice));

    // Upper roof beams (bottom y = 4.21, h = 0.34 -> top = 4.55)
    b.push(block_on(8.35, 4.21, 2.65, 0.34, Gingerbread));
    b.push(block_on(10.45, 4.21, 2.65, 0.34, Gingerbread));

    // Center pinnacle ice block + top finial
    b.push(block_on(9.4, 4.55, 0.85, 0.85, Ice));

    let elves = vec![
        ElfSpawn {
            x: 10.6,
            y: 0.0,
            name: "Crumb",
            archetype: 0,
        },
        ElfSpawn {
            x: 8.35,
            y: 2.56,
            name: "Tinsel",
            archetype: 1,
        },
        ElfSpawn {
            x: 10.45,
            y: 4.55,
            name: "Pip",
            archetype: 2,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 2: Frosting Watchtower — front defensive snow-cookie parapet + tall 3-story ice spire!
fn build_frosting_tower() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Front shield parapet at x = 6.2 (blocks careless low line-drives unless you smash through!)
    b.push(block_on(6.1, 0.0, 0.65, 1.75, Gingerbread));
    b.push(block_on(6.1, 1.75, 0.58, 1.15, Ice));

    // Tall 3-story spire centered at x = 9.8
    // Story 1: brittle ice pillars + keg inside! (y = 0..2.1)
    b.push(block_on(8.5, 0.0, 0.52, 2.1, Ice));
    b.push(block_on(11.1, 0.0, 0.52, 2.1, Ice));
    b.push(block_on(9.8, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(9.8, 2.1, 3.25, 0.36, CandyBeam));

    // Story 2 (y = 2.46..4.26)
    b.push(block_on(8.75, 2.46, 0.48, 1.80, Gingerbread));
    b.push(block_on(10.85, 2.46, 0.48, 1.80, Gingerbread));
    b.push(block_on(9.8, 4.26, 2.75, 0.34, CandyBeam));

    // Story 3 ice belfry (y = 4.60..6.05)
    b.push(block_on(9.0, 4.60, 0.42, 1.45, Ice));
    b.push(block_on(10.6, 4.60, 0.42, 1.45, Ice));
    b.push(block_on(9.8, 6.05, 2.25, 0.32, Gingerbread));

    // Rear courtyard mini-hut (x = 12.6)
    b.push(block_on(12.2, 0.0, 0.44, 1.55, Gingerbread));
    b.push(block_on(13.5, 0.0, 0.44, 1.55, Gingerbread));
    b.push(block_on(12.85, 1.55, 1.85, 0.32, Ice));

    let elves = vec![
        ElfSpawn {
            x: 9.8,
            y: 2.46,
            name: "Bramble",
            archetype: 3,
        },
        ElfSpawn {
            x: 9.8,
            y: 4.60,
            name: "Nutmeg",
            archetype: 4,
        },
        ElfSpawn {
            x: 9.8,
            y: 6.37,
            name: "Jingle",
            archetype: 1,
        },
        ElfSpawn {
            x: 12.85,
            y: 0.0,
            name: "Snicker",
            archetype: 0,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 3: Candy Citadel — twin fortified bunkers joined by a suspended candy bridge & dual kegs!
fn build_candy_citadel() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // West bunker (x = 6.2..8.4)
    b.push(block_on(6.2, 0.0, 0.50, 2.0, Gingerbread));
    b.push(block_on(8.4, 0.0, 0.50, 2.0, Gingerbread));
    b.push(block_on(7.3, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(7.3, 2.0, 2.80, 0.36, CandyBeam));
    b.push(block_on(6.45, 2.36, 0.44, 1.55, Ice));
    b.push(block_on(8.15, 2.36, 0.44, 1.55, Ice));
    b.push(block_on(7.3, 3.91, 2.35, 0.32, Gingerbread));

    // Central high candy-cane bridge spanning x = 8.4..11.2 at y = 2.0
    b.push(block_on(9.8, 0.0, 0.46, 2.0, Ice));
    b.push(block_on(9.8, 2.0, 2.60, 0.36, CandyBeam));

    // East citadel keep (x = 11.2..13.6)
    b.push(block_on(11.2, 0.0, 0.50, 2.0, Gingerbread));
    b.push(block_on(13.4, 0.0, 0.50, 2.0, Gingerbread));
    b.push(block_on(12.3, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(12.3, 2.0, 2.80, 0.36, CandyBeam));
    b.push(block_on(11.45, 2.36, 0.46, 1.75, Gingerbread));
    b.push(block_on(13.15, 2.36, 0.46, 1.75, Gingerbread));
    b.push(block_on(12.3, 4.11, 2.40, 0.34, CandyBeam));
    b.push(block_on(12.3, 4.45, 0.90, 0.90, Ice));

    let elves = vec![
        ElfSpawn {
            x: 7.3,
            y: 2.36,
            name: "Gingersnap",
            archetype: 0,
        },
        ElfSpawn {
            x: 9.1,
            y: 0.0,
            name: "Fudge",
            archetype: 2,
        },
        ElfSpawn {
            x: 9.8,
            y: 2.36,
            name: "Mistle",
            archetype: 3,
        },
        ElfSpawn {
            x: 12.3,
            y: 2.36,
            name: "Crackle",
            archetype: 1,
        },
        ElfSpawn {
            x: 12.3,
            y: 5.35,
            name: "Frostbite",
            archetype: 4,
        },
    ];

    FortBlueprint { blocks: b, elves }
}
