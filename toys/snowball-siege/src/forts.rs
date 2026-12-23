#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FortId {
    GingerbreadGate = 0,
    FrostingTower = 1,
    MarshmallowBastion = 2,
    CandyCitadel = 3,
    KrampusKeep = 4,
}

impl FortId {
    pub const ALL: [FortId; 5] = [
        FortId::GingerbreadGate,
        FortId::FrostingTower,
        FortId::MarshmallowBastion,
        FortId::CandyCitadel,
        FortId::KrampusKeep,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::from_index((self as usize) + 1)
    }

    pub fn name(self) -> &'static str {
        match self {
            FortId::GingerbreadGate => "Gingerbread Gate",
            FortId::FrostingTower => "Frosting Spire",
            FortId::MarshmallowBastion => "Marshmallow Bastion",
            FortId::CandyCitadel => "Candy Citadel",
            FortId::KrampusKeep => "Krampus Keep",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            FortId::GingerbreadGate => "Cookie Arch • Brittle Ice • 1 Bomb",
            FortId::FrostingTower => "Stone Parapet • 3-Story Spire • Headwind",
            FortId::MarshmallowBastion => "Bouncy Deflectors • Ice Skylight • Tailwind",
            FortId::CandyCitadel => "Twin Keeps • Armored Captains • Strong Headwind",
            FortId::KrampusKeep => "Layered Fortress • Dual Magazine • Alpine Gale",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            FortId::GingerbreadGate => "snowball_siege_v2_gatehouse",
            FortId::FrostingTower => "snowball_siege_v2_watchtower",
            FortId::MarshmallowBastion => "snowball_siege_v2_bastion",
            FortId::CandyCitadel => "snowball_siege_v2_citadel",
            FortId::KrampusKeep => "snowball_siege_v2_krampus",
        }
    }

    pub fn shot_limit(self) -> u8 {
        match self {
            FortId::GingerbreadGate => 4,
            FortId::FrostingTower => 4,
            FortId::MarshmallowBastion => 4,
            FortId::CandyCitadel => 5,
            FortId::KrampusKeep => 5,
        }
    }

    /// Tactical Ornament Bombs included within the shot limit (no longer infinite!).
    pub fn bomb_limit(self) -> u8 {
        match self {
            FortId::GingerbreadGate => 1,
            FortId::FrostingTower => 1,
            FortId::MarshmallowBastion => 2,
            FortId::CandyCitadel => 2,
            FortId::KrampusKeep => 2,
        }
    }

    /// Horizontal arctic wind acceleration (m/s^2) pushing projectiles in flight.
    /// Negative = headwind (pushes left/short), Positive = tailwind (carries right/long).
    pub fn base_wind_x(self) -> f32 {
        match self {
            FortId::GingerbreadGate => 0.0,
            FortId::FrostingTower => -0.65,
            FortId::MarshmallowBastion => 0.85,
            FortId::CandyCitadel => -1.15,
            FortId::KrampusKeep => 1.35,
        }
    }

    /// Subtle gust amplitude oscillating around `base_wind_x`.
    pub fn wind_gust_amp(self) -> f32 {
        match self {
            FortId::GingerbreadGate => 0.0,
            FortId::FrostingTower => 0.14,
            FortId::MarshmallowBastion => 0.18,
            FortId::CandyCitadel => 0.24,
            FortId::KrampusKeep => 0.30,
        }
    }

    /// Timing gauge sweep speed multiplier (brisker on harder forts).
    pub fn meter_speed_scale(self) -> f32 {
        match self {
            FortId::GingerbreadGate => 1.00,
            FortId::FrostingTower => 1.08,
            FortId::MarshmallowBastion => 1.15,
            FortId::CandyCitadel => 1.22,
            FortId::KrampusKeep => 1.30,
        }
    }

    pub fn blueprint(self) -> FortBlueprint {
        match self {
            FortId::GingerbreadGate => build_gingerbread_gate(),
            FortId::FrostingTower => build_frosting_tower(),
            FortId::MarshmallowBastion => build_marshmallow_bastion(),
            FortId::CandyCitadel => build_candy_citadel(),
            FortId::KrampusKeep => build_krampus_keep(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMaterial {
    Gingerbread,
    Ice,
    CandyBeam,
    FruitcakeStone,
    Marshmallow,
    OrnamentKeg,
}

/// Physical & structural material properties driving rigid-body contact, friction,
/// bounce, fracture, and damage multipliers.
#[derive(Clone, Copy, Debug)]
pub struct MaterialProps {
    pub density: f32,
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub restitution: f32,
    pub base_hp: f32,
    pub snowball_dmg_mult: f32,
    pub blast_dmg_mult: f32,
    pub impact_dmg_mult: f32,
    pub crush_threshold: f32,
    pub fracturable: bool,
    pub break_score: u32,
}

impl BlockMaterial {
    pub const fn props(self) -> MaterialProps {
        match self {
            // Crumbly baked masonry: heavy friction, ductile shock absorption, fractures into chunks
            BlockMaterial::Gingerbread => MaterialProps {
                density: 2.1,
                static_friction: 0.72,
                dynamic_friction: 0.56,
                restitution: 0.08,
                base_hp: 76.0,
                snowball_dmg_mult: 1.05,
                blast_dmg_mult: 1.05,
                impact_dmg_mult: 1.00,
                crush_threshold: 30.0,
                fracturable: true,
                break_score: 150,
            },
            // Slick glacial crystal: ultra-low friction (slides!), brittle against snowballs & heavy drops
            BlockMaterial::Ice => MaterialProps {
                density: 1.25,
                static_friction: 0.09,
                dynamic_friction: 0.05,
                restitution: 0.20,
                base_hp: 25.0,
                snowball_dmg_mult: 1.95,
                blast_dmg_mult: 1.35,
                impact_dmg_mult: 1.50,
                crush_threshold: 16.0,
                fracturable: true,
                break_score: 120,
            },
            // Elastic peppermint timber: springy lintels that snap cleanly into two halves under bend/impact
            BlockMaterial::CandyBeam => MaterialProps {
                density: 1.65,
                static_friction: 0.48,
                dynamic_friction: 0.36,
                restitution: 0.30,
                base_hp: 54.0,
                snowball_dmg_mult: 1.00,
                blast_dmg_mult: 1.15,
                impact_dmg_mult: 1.20,
                crush_threshold: 25.0,
                fracturable: true,
                break_score: 160,
            },
            // Dense armored fruitcake masonry: resists snowballs, crushes lower floors if undercut, cracked by bombs
            BlockMaterial::FruitcakeStone => MaterialProps {
                density: 3.9,
                static_friction: 0.80,
                dynamic_friction: 0.66,
                restitution: 0.05,
                base_hp: 135.0,
                snowball_dmg_mult: 0.36,
                blast_dmg_mult: 1.65,
                impact_dmg_mult: 0.72,
                crush_threshold: 54.0,
                fracturable: false,
                break_score: 260,
            },
            // Pillowy bouncy cushion: high restitution deflects snowballs (enables bank shots!), roasted by blasts
            BlockMaterial::Marshmallow => MaterialProps {
                density: 0.72,
                static_friction: 0.56,
                dynamic_friction: 0.42,
                restitution: 0.78,
                base_hp: 42.0,
                snowball_dmg_mult: 0.16,
                blast_dmg_mult: 2.40,
                impact_dmg_mult: 0.28,
                crush_threshold: 44.0,
                fracturable: false,
                break_score: 140,
            },
            // Fragile pressurized powder keg: triggers chain-reaction fuse & shockwave blast
            BlockMaterial::OrnamentKeg => MaterialProps {
                density: 1.45,
                static_friction: 0.52,
                dynamic_friction: 0.40,
                restitution: 0.14,
                base_hp: 13.0,
                snowball_dmg_mult: 1.45,
                blast_dmg_mult: 2.10,
                impact_dmg_mult: 1.60,
                crush_threshold: 10.0,
                fracturable: false,
                break_score: 300,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElfKind {
    Scout,
    /// Wears a festive tin-gold kettle helmet that absorbs the first glancing blow!
    ArmoredCaptain,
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
    pub kind: ElfKind,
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

/// Fort 1: Gingerbread Gate — clean non-overlapping double arch, brittle ice front wall & upper pillars,
/// heavy Fruitcake keystone ready to drop onto Tinsel, courtyard keg, calm air.
fn build_gingerbread_gate() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Brittle front ice picket shielding the courtyard keg
    b.push(block_on(5.6, 0.0, 0.52, 1.15, Ice));

    // Ground story pillars (height 2.2) — reinforced Fruitcake Stone center pier prevents cheap 1-shot domino!
    b.push(block_on(6.8, 0.0, 0.52, 2.2, Gingerbread));
    b.push(block_on(9.4, 0.0, 0.56, 2.2, FruitcakeStone));
    b.push(block_on(12.0, 0.0, 0.52, 2.2, Gingerbread));

    // Explosive Ornament Keg tucked in the left bay
    b.push(block_on(8.1, 0.0, 0.68, 0.78, OrnamentKeg));

    // Non-overlapping horizontal candy lintels (gap 0.06 cleanly over center pillar at 9.4)
    b.push(block_on(8.08, 2.2, 2.58, 0.36, CandyBeam));
    b.push(block_on(10.72, 2.2, 2.58, 0.36, CandyBeam));

    // Second story: brittle ice outer walls + inner gingerbread piers (y = 2.56..4.21)
    b.push(block_on(7.35, 2.56, 0.46, 1.65, Ice));
    b.push(block_on(9.05, 2.56, 0.44, 1.65, Gingerbread));
    b.push(block_on(9.75, 2.56, 0.44, 1.65, Gingerbread));
    b.push(block_on(11.45, 2.56, 0.46, 1.65, Ice));

    // Upper roof beams (y = 4.21..4.55)
    b.push(block_on(8.20, 4.21, 2.18, 0.34, Gingerbread));
    b.push(block_on(10.60, 4.21, 2.18, 0.34, Gingerbread));

    // Heavy Fruitcake keystone perched atop the left ice bay!
    b.push(block_on(8.20, 4.55, 0.80, 0.64, FruitcakeStone));

    let elves = vec![
        ElfSpawn {
            x: 10.72,
            y: 0.0,
            name: "Crumb",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 8.20,
            y: 2.56,
            name: "Tinsel",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 10.60,
            y: 4.55,
            name: "Capt. Pip",
            archetype: 2,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 2: Frosting Spire — Fruitcake Stone + Marshmallow front parapet, tall 3-story ice/cookie spire,
/// marshmallow-roofed rear hut, and an Armored Captain at the summit under a headwind!
fn build_frosting_tower() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Front armored parapet at x = 5.9 (stone base + bouncy marshmallow crown!)
    b.push(block_on(5.9, 0.0, 0.68, 1.65, FruitcakeStone));
    b.push(block_on(5.9, 1.65, 0.62, 0.95, Marshmallow));

    // Tall 3-story spire centered at x = 9.7
    // Story 1: brittle ice pillars + keg inside (y = 0..2.1)
    b.push(block_on(8.35, 0.0, 0.52, 2.1, Ice));
    b.push(block_on(11.05, 0.0, 0.52, 2.1, Ice));
    b.push(block_on(9.70, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(9.70, 2.1, 3.30, 0.36, CandyBeam));

    // Story 2 (y = 2.46..4.26)
    b.push(block_on(8.60, 2.46, 0.50, 1.80, Gingerbread));
    b.push(block_on(10.80, 2.46, 0.50, 1.80, Gingerbread));
    b.push(block_on(9.70, 4.26, 2.80, 0.34, CandyBeam));

    // Story 3 ice belfry crowned with heavy Fruitcake Stone (y = 4.60..6.41)
    b.push(block_on(8.85, 4.60, 0.44, 1.45, Ice));
    b.push(block_on(10.55, 4.60, 0.44, 1.45, Ice));
    b.push(block_on(9.70, 6.05, 2.30, 0.36, FruitcakeStone));

    // Rear bunker with marshmallow cushion roof (x = 12.2..13.8)
    b.push(block_on(12.20, 0.0, 0.48, 1.75, Gingerbread));
    b.push(block_on(13.80, 0.0, 0.48, 1.75, Gingerbread));
    b.push(block_on(13.00, 1.75, 2.12, 0.34, Marshmallow));

    let elves = vec![
        ElfSpawn {
            x: 9.70,
            y: 2.46,
            name: "Bramble",
            archetype: 3,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.70,
            y: 4.60,
            name: "Nutmeg",
            archetype: 4,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.70,
            y: 6.41,
            name: "Capt. Jingle",
            archetype: 1,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 13.00,
            y: 0.0,
            name: "Snicker",
            archetype: 0,
            kind: ElfKind::Scout,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 3: Marshmallow Bastion — bouncy marshmallow front shield & roof deflect careless shots;
/// target the fragile ice skylight & central ice pillar, bank shots, or blast through with Bombs!
fn build_marshmallow_bastion() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Tall bouncy marshmallow front buffer on a heavy stone plinth
    b.push(block_on(5.80, 0.0, 0.64, 1.45, FruitcakeStone));
    b.push(block_on(5.80, 1.45, 0.68, 1.55, Marshmallow));

    // Main Bastion ground piers (outer stone, crucial brittle ice center!)
    b.push(block_on(7.55, 0.0, 0.54, 2.10, FruitcakeStone));
    b.push(block_on(10.20, 0.0, 0.50, 2.10, Ice));
    b.push(block_on(12.85, 0.0, 0.54, 2.10, FruitcakeStone));

    // Ground courtyard keg in left bay
    b.push(block_on(8.85, 0.0, 0.68, 0.78, OrnamentKeg));

    // Non-overlapping candy beams (gap 0.10 centered over 10.20)
    b.push(block_on(8.75, 2.10, 2.80, 0.36, CandyBeam));
    b.push(block_on(11.65, 2.10, 2.80, 0.36, CandyBeam));

    // Story 2: bouncy marshmallow left wall, twin ice inner struts, gingerbread rear wall
    b.push(block_on(7.75, 2.46, 0.52, 1.70, Marshmallow));
    b.push(block_on(9.75, 2.46, 0.44, 1.70, Ice));
    b.push(block_on(10.65, 2.46, 0.44, 1.70, Ice));
    b.push(block_on(12.65, 2.46, 0.52, 1.70, Gingerbread));

    // Upper keg perched inside the right bay below the ice skylight!
    b.push(block_on(11.65, 2.46, 0.64, 0.74, OrnamentKeg));

    // Upper roofs: bouncy marshmallow on left, brittle ice skylight on right!
    b.push(block_on(8.75, 4.16, 2.42, 0.36, Marshmallow));
    b.push(block_on(11.65, 4.16, 2.42, 0.36, Ice));

    // Heavy stone ballast perched atop the marshmallow roof
    b.push(block_on(8.75, 4.52, 0.90, 0.70, FruitcakeStone));

    let elves = vec![
        ElfSpawn {
            x: 11.55,
            y: 0.0,
            name: "Mallow",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 8.75,
            y: 2.46,
            name: "Puff",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 11.65,
            y: 4.52,
            name: "Capt. Glaze",
            archetype: 3,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 13.95,
            y: 0.0,
            name: "Smores",
            archetype: 4,
            kind: ElfKind::Scout,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 4: Candy Citadel — armored twin keeps joined by an ice-pillared candy bridge
/// beneath a marshmallow canopy, guarded by two Armored Captains in a strong headwind!
fn build_candy_citadel() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // West Bunker (x = 5.68..8.50)
    b.push(block_on(5.95, 0.0, 0.54, 2.05, FruitcakeStone));
    b.push(block_on(8.25, 0.0, 0.50, 2.05, Gingerbread));
    b.push(block_on(7.10, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(7.10, 2.05, 2.80, 0.36, CandyBeam));
    b.push(block_on(6.25, 2.41, 0.46, 1.60, Ice));
    b.push(block_on(7.95, 2.41, 0.46, 1.60, Ice));
    b.push(block_on(7.10, 4.01, 2.30, 0.34, Gingerbread));

    // Central Bridge (x = 8.65..11.15, clean gap from both bunkers!)
    b.push(block_on(9.05, 0.0, 0.44, 2.05, Ice));
    b.push(block_on(10.75, 0.0, 0.44, 2.05, Ice));
    b.push(block_on(9.90, 2.05, 2.50, 0.36, CandyBeam));
    b.push(block_on(9.10, 2.41, 0.40, 1.40, Gingerbread));
    b.push(block_on(10.70, 2.41, 0.40, 1.40, Gingerbread));
    b.push(block_on(9.90, 3.81, 2.10, 0.34, Marshmallow));

    // East Citadel Keep (x = 11.30..14.12)
    b.push(block_on(11.55, 0.0, 0.50, 2.05, Gingerbread));
    b.push(block_on(13.85, 0.0, 0.54, 2.05, FruitcakeStone));
    b.push(block_on(12.70, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(12.70, 2.05, 2.80, 0.36, CandyBeam));
    b.push(block_on(11.80, 2.41, 0.48, 1.75, Gingerbread));
    b.push(block_on(13.60, 2.41, 0.48, 1.75, Gingerbread));
    b.push(block_on(12.70, 4.16, 2.40, 0.36, FruitcakeStone));
    b.push(block_on(12.70, 4.52, 0.88, 0.88, Ice));

    let elves = vec![
        ElfSpawn {
            x: 7.10,
            y: 2.41,
            name: "Gingersnap",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.90,
            y: 0.0,
            name: "Fudge",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.90,
            y: 2.41,
            name: "Capt. Mistle",
            archetype: 3,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 12.70,
            y: 2.41,
            name: "Crackle",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 12.70,
            y: 5.40,
            name: "Capt. Frost",
            archetype: 4,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 5: Krampus Keep — grand finale! Outer stone barbican, sunken explosive magazine with
/// heavy stone drop-ceiling, towering 3-story inner keep, 6 elves (2 Armored Captains), alpine gale!
fn build_krampus_keep() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Outer Barbican (x = 4.92..7.25)
    b.push(block_on(5.20, 0.0, 0.56, 2.20, FruitcakeStone));
    b.push(block_on(7.00, 0.0, 0.48, 2.20, Ice));
    b.push(block_on(6.10, 2.20, 2.30, 0.34, CandyBeam));
    b.push(block_on(6.10, 2.54, 0.85, 0.72, Marshmallow));

    // Central Magazine (x = 7.52..10.48)
    b.push(block_on(7.75, 0.0, 0.46, 1.90, Ice));
    b.push(block_on(10.25, 0.0, 0.46, 1.90, Ice));
    b.push(block_on(9.00, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(9.00, 1.90, 2.94, 0.36, CandyBeam));
    b.push(block_on(8.00, 2.26, 0.46, 1.60, Gingerbread));
    b.push(block_on(10.00, 2.26, 0.46, 1.60, Gingerbread));
    b.push(block_on(9.00, 3.86, 2.50, 0.36, FruitcakeStone));

    // Inner Keep (x = 10.93..14.27)
    b.push(block_on(11.20, 0.0, 0.54, 2.20, FruitcakeStone));
    b.push(block_on(14.00, 0.0, 0.54, 2.20, FruitcakeStone));
    b.push(block_on(12.60, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(12.60, 2.20, 3.32, 0.36, CandyBeam));

    b.push(block_on(11.50, 2.56, 0.48, 1.80, Ice));
    b.push(block_on(13.70, 2.56, 0.48, 1.80, Gingerbread));
    b.push(block_on(12.60, 4.36, 2.72, 0.36, CandyBeam));

    b.push(block_on(11.80, 4.72, 0.42, 1.40, Ice));
    b.push(block_on(13.40, 4.72, 0.42, 1.40, Ice));
    b.push(block_on(12.60, 6.12, 2.12, 0.36, Marshmallow));

    let elves = vec![
        ElfSpawn {
            x: 6.10,
            y: 0.0,
            name: "Cinder",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.00,
            y: 2.26,
            name: "Brimstone",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.00,
            y: 4.22,
            name: "Capt. Coal",
            archetype: 4,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 12.60,
            y: 2.56,
            name: "Soot",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 12.60,
            y: 4.72,
            name: "Grumble",
            archetype: 3,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 12.60,
            y: 6.48,
            name: "Gen. Kramp",
            archetype: 1,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    FortBlueprint { blocks: b, elves }
}
