//! Fort level data: one [`FortDef`] per fort (name, wind, loadout, par, challenge, preview fraction,
//! intro line and blueprint builder), block materials and blueprints. Pure data, no physics.

use crate::ammo::Loadout;
use crate::scoring::Challenge;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FortId {
    GingerbreadGate = 0,
    FrostingTower = 1,
    MarshmallowBastion = 2,
    CandyCitadel = 3,
    GlacialFortress = 4,
    KrampusKeep = 5,
}

/// Everything that defines a fort level. Add a fort by adding a `FortId` variant and one entry to
/// [`FORTS`]; nothing else in the crate matches on `FortId`.
#[derive(Clone, Copy, Debug)]
pub struct FortDef {
    pub id: FortId,
    pub name: &'static str,
    pub subtitle: &'static str,
    /// One-line briefing shown when the fort loads.
    pub intro: &'static str,
    /// Per-shot wind (horizontal acceleration, m/s²) is latched uniformly from this range.
    /// Negative = headwind (pushes shots short), positive = tailwind.
    pub wind_min: f32,
    pub wind_max: f32,
    /// Explicit ammunition for the fort.
    pub loadout: Loadout,
    /// Clearing in this many shots or fewer earns the second star.
    pub par_shots: u8,
    /// Optional challenge for the third star.
    pub challenge: Option<Challenge>,
    /// Fraction (0..=1) of the predicted flight shown by the aim preview.
    pub preview_fraction: f32,
    pub blueprint: fn() -> FortBlueprint,
}

/// The single fort table, in campaign order.
pub static FORTS: [FortDef; FortId::COUNT] = [
    FortDef {
        id: FortId::GingerbreadGate,
        name: "Gingerbread Gate",
        subtitle: "Close Range • Twin Arch & Belfry • Calm Air",
        intro: "Drag back to aim. Crack the ice, drop the roof on them!",
        wind_min: 0.0,
        wind_max: 0.0,
        loadout: Loadout::new(5, 0, 1, 0),
        par_shots: 3,
        challenge: Some(Challenge::NoBombs),
        preview_fraction: 1.0,
        blueprint: build_gingerbread_gate,
    },
    FortDef {
        id: FortId::FrostingTower,
        name: "Frosting Spire",
        subtitle: "Mid Range • 4-Story Spire • Light Headwind",
        intro: "Splitters shred ice galleries. Tap in flight to split!",
        wind_min: -0.85,
        wind_max: -0.45,
        loadout: Loadout::new(3, 2, 1, 0),
        par_shots: 4,
        challenge: Some(Challenge::MultiKo(2)),
        preview_fraction: 0.6,
        blueprint: build_frosting_tower,
    },
    FortDef {
        id: FortId::MarshmallowBastion,
        name: "Marshmallow Bastion",
        subtitle: "Close-Mid • Bouncy Rampart • Tailwind",
        intro: "Marshmallow bounces snowballs. Icicles punch straight through.",
        wind_min: 0.55,
        wind_max: 1.05,
        loadout: Loadout::new(2, 1, 1, 2),
        par_shots: 4,
        challenge: Some(Challenge::KegChain(2)),
        preview_fraction: 0.6,
        blueprint: build_marshmallow_bastion,
    },
    FortDef {
        id: FortId::CandyCitadel,
        name: "Candy Citadel",
        subtitle: "Long Range • 3-Wing Citadel • Strong Headwind",
        intro: "Three wings, two kegs. Stone roofs need an Icicle dive.",
        wind_min: -1.25,
        wind_max: -0.75,
        loadout: Loadout::new(3, 1, 2, 2),
        par_shots: 5,
        challenge: Some(Challenge::KegChain(2)),
        preview_fraction: 0.6,
        blueprint: build_candy_citadel,
    },
    FortDef {
        id: FortId::GlacialFortress,
        name: "Glacial Fortress",
        subtitle: "Far Range • Alpine Ice Vaults • Shifting Tailwind",
        intro: "Ice everywhere and a shifting tailwind. Watch the pennant each shot.",
        wind_min: 0.6,
        wind_max: 1.45,
        loadout: Loadout::new(3, 2, 2, 1),
        par_shots: 5,
        challenge: Some(Challenge::MultiKo(3)),
        preview_fraction: 0.55,
        blueprint: build_glacial_fortress,
    },
    FortDef {
        id: FortId::KrampusKeep,
        name: "Krampus Keep",
        subtitle: "Extreme Range • 4-Story Mega-Keep • Alpine Gale",
        intro: "The gale swings every shot. Make every tap count.",
        wind_min: -1.5,
        wind_max: -0.7,
        loadout: Loadout::new(3, 2, 2, 2),
        par_shots: 6,
        challenge: Some(Challenge::ShotsAtMost(5)),
        preview_fraction: 0.55,
        blueprint: build_krampus_keep,
    },
];

impl FortId {
    pub const COUNT: usize = 6;

    pub const ALL: [FortId; FortId::COUNT] = [
        FortId::GingerbreadGate,
        FortId::FrostingTower,
        FortId::MarshmallowBastion,
        FortId::CandyCitadel,
        FortId::GlacialFortress,
        FortId::KrampusKeep,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// `None` past the last fort (no wrapping).
    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    /// The next fort in the campaign, or `None` after the last one.
    pub fn next(self) -> Option<Self> {
        Self::from_index(self.index() + 1)
    }

    pub fn prev(self) -> Option<Self> {
        self.index().checked_sub(1).and_then(Self::from_index)
    }

    /// The fort's full definition.
    pub fn def(self) -> &'static FortDef {
        &FORTS[self.index()]
    }

    pub fn name(self) -> &'static str {
        self.def().name
    }

    pub fn subtitle(self) -> &'static str {
        self.def().subtitle
    }

    pub fn blueprint(self) -> FortBlueprint {
        (self.def().blueprint)()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMaterial {
    Gingerbread = 0,
    Ice = 1,
    CandyBeam = 2,
    FruitcakeStone = 3,
    Marshmallow = 4,
    OrnamentKeg = 5,
    /// Static terrain: infinite mass, never moves, never sleeps or wakes, immune to all damage,
    /// and ignored when computing the fort's bounds.
    Bedrock = 6,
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
    pub blast_dmg_mult: f32,
    pub impact_dmg_mult: f32,
    pub crush_threshold: f32,
    pub fracturable: bool,
    pub break_score: u32,
}

impl BlockMaterial {
    pub const COUNT: usize = 7;

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Static terrain never moves and cannot be damaged.
    #[inline]
    pub const fn is_static(self) -> bool {
        matches!(self, BlockMaterial::Bedrock)
    }

    pub const fn props(self) -> MaterialProps {
        match self {
            // Crumbly baked masonry: heavy friction, ductile shock absorption, fractures into chunks
            BlockMaterial::Gingerbread => MaterialProps {
                density: 2.1,
                static_friction: 0.72,
                dynamic_friction: 0.56,
                restitution: 0.08,
                base_hp: 82.0,
                blast_dmg_mult: 1.05,
                impact_dmg_mult: 1.00,
                crush_threshold: 32.0,
                fracturable: true,
                break_score: 150,
            },
            // Slick glacial crystal: ultra-low friction (slides!), brittle against snowballs & heavy drops
            BlockMaterial::Ice => MaterialProps {
                density: 1.25,
                static_friction: 0.09,
                dynamic_friction: 0.05,
                restitution: 0.20,
                base_hp: 26.0,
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
                base_hp: 58.0,
                blast_dmg_mult: 1.15,
                impact_dmg_mult: 1.20,
                crush_threshold: 26.0,
                fracturable: true,
                break_score: 160,
            },
            // Dense armored fruitcake masonry: resists snowballs, crushes lower floors if undercut, cracked by bombs
            BlockMaterial::FruitcakeStone => MaterialProps {
                density: 3.9,
                static_friction: 0.80,
                dynamic_friction: 0.66,
                restitution: 0.05,
                base_hp: 150.0,
                blast_dmg_mult: 1.65,
                impact_dmg_mult: 0.70,
                crush_threshold: 58.0,
                fracturable: false,
                break_score: 260,
            },
            // Pillowy bouncy cushion: high restitution deflects snowballs (enables bank shots!), roasted by blasts
            BlockMaterial::Marshmallow => MaterialProps {
                density: 0.72,
                static_friction: 0.56,
                dynamic_friction: 0.42,
                restitution: 0.80,
                base_hp: 46.0,
                blast_dmg_mult: 2.40,
                impact_dmg_mult: 0.28,
                crush_threshold: 46.0,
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
                blast_dmg_mult: 2.10,
                impact_dmg_mult: 1.60,
                crush_threshold: 10.0,
                fracturable: false,
                break_score: 300,
            },
            // Frozen bedrock / packed-snow terrain: static, indestructible, grippy
            BlockMaterial::Bedrock => MaterialProps {
                density: 4.0,
                static_friction: 0.78,
                dynamic_friction: 0.62,
                restitution: 0.05,
                base_hp: 1.0e9,
                blast_dmg_mult: 0.0,
                impact_dmg_mult: 0.0,
                crush_threshold: 1.0e9,
                fracturable: false,
                break_score: 0,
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

impl FortBlueprint {
    /// Returns `(min_x, max_x, max_y)` enclosing every dynamic block and elf in the fort
    /// (static Bedrock terrain is ignored).
    pub fn bounds(&self) -> (f32, f32, f32) {
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = 0.0_f32;
        for b in &self.blocks {
            if b.material.is_static() {
                continue;
            }
            min_x = min_x.min(b.x - b.w * 0.5);
            max_x = max_x.max(b.x + b.w * 0.5);
            max_y = max_y.max(b.y + b.h * 0.5);
        }
        for e in &self.elves {
            min_x = min_x.min(e.x - 0.4);
            max_x = max_x.max(e.x + 0.4);
            max_y = max_y.max(e.y + 1.0);
        }
        if min_x > max_x {
            (6.0, 14.0, 5.0)
        } else {
            (min_x, max_x, max_y)
        }
    }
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

/// A lone sentry dug in behind a waist-high Bedrock drift, a few metres behind the main works.
///
/// Flat shots and rubble sliding out of a collapsing fort stop at the drift, so the sentry has
/// to be dealt with deliberately (lob over the top, or drop a bomb next to the post). This is
/// what keeps one lucky shot from clearing a whole fort.
fn rear_sentry(
    blocks: &mut Vec<BlockSpec>,
    elves: &mut Vec<ElfSpawn>,
    x: f32,
    name: &'static str,
    archetype: u8,
) {
    blocks.push(block_on(x - 1.25, 0.0, 0.70, 1.45, BlockMaterial::Bedrock));
    elves.push(ElfSpawn {
        x,
        y: 0.0,
        name,
        archetype,
        kind: ElfKind::Scout,
    });
}

/// Fort 1: Gingerbread Gatehouse — Close range (`x = 3.25..11.4`), double arch + lookout belfry,
/// Fruitcake keystone counterweight, rear marshmallow catch-wall, calm air.
fn build_gingerbread_gate() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Brittle front ice picket shielding the courtyard keg
    b.push(block_on(3.50, 0.0, 0.50, 1.35, Ice));

    // Ground story pillars (`y = 0.0..2.20`)
    b.push(block_on(4.90, 0.0, 0.54, 2.20, Gingerbread));
    b.push(block_on(7.70, 0.0, 0.58, 2.20, FruitcakeStone));
    b.push(block_on(10.50, 0.0, 0.54, 2.20, Gingerbread));

    // Explosive Ornament Keg tucked in the left bay
    b.push(block_on(6.30, 0.0, 0.68, 0.78, OrnamentKeg));

    // Non-overlapping horizontal candy lintels (clean 0.08m gap over center stone pier)
    b.push(block_on(6.28, 2.20, 2.76, 0.36, CandyBeam));
    b.push(block_on(9.12, 2.20, 2.76, 0.36, CandyBeam));

    // Second story (`y = 2.56..4.26`)
    b.push(block_on(5.30, 2.56, 0.46, 1.70, Ice));
    b.push(block_on(7.26, 2.56, 0.46, 1.70, Gingerbread));
    b.push(block_on(8.14, 2.56, 0.46, 1.70, Gingerbread));
    b.push(block_on(10.10, 2.56, 0.46, 1.70, Ice));

    // Upper roof beams (`y = 4.26..4.60`)
    b.push(block_on(6.28, 4.26, 2.48, 0.34, CandyBeam));
    b.push(block_on(9.12, 4.26, 2.48, 0.34, Gingerbread));

    // Heavy Fruitcake keystone perched atop the left ice bay
    b.push(block_on(6.28, 4.60, 0.88, 0.66, FruitcakeStone));

    // Story 3 lookout belfry over the right bay (`y = 4.60..6.41`)
    b.push(block_on(8.32, 4.60, 0.42, 1.45, Ice));
    b.push(block_on(9.92, 4.60, 0.42, 1.45, Ice));
    b.push(block_on(9.12, 6.05, 2.14, 0.36, FruitcakeStone));

    // Rear bouncy backstop wall
    b.push(block_on(11.15, 0.0, 0.48, 1.45, Marshmallow));

    let elves = vec![
        ElfSpawn {
            x: 9.12,
            y: 0.0,
            name: "Crumb",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 6.28,
            y: 2.56,
            name: "Tinsel",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.12,
            y: 2.56,
            name: "Sprout",
            archetype: 3,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 9.12,
            y: 4.60,
            name: "Capt. Pip",
            archetype: 2,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    FortBlueprint { blocks: b, elves }
}

/// Fort 2: Frosting Spire — Mid range (`x = 7.36..16.38`), armored stone/marshmallow parapet,
/// towering 4-story spire (`8.27m` tall!) + 2-story rear garrison bunker under a headwind!
fn build_frosting_tower() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Front armored parapet at x = 7.70 (stone plinth + bouncy marshmallow crown)
    b.push(block_on(7.70, 0.0, 0.68, 1.75, FruitcakeStone));
    b.push(block_on(7.70, 1.75, 0.64, 1.05, Marshmallow));

    // Towering 4-story spire centered at x = 11.40
    // Story 1 (`y = 0.0..2.51`): Fruitcake front + brittle ice rear + courtyard keg
    b.push(block_on(9.80, 0.0, 0.54, 2.15, FruitcakeStone));
    b.push(block_on(13.00, 0.0, 0.54, 2.15, Ice));
    b.push(block_on(11.40, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(11.40, 2.15, 3.80, 0.36, CandyBeam));

    // Story 2 (`y = 2.51..4.67`)
    b.push(block_on(10.10, 2.51, 0.50, 1.80, Gingerbread));
    b.push(block_on(12.70, 2.51, 0.50, 1.80, Gingerbread));
    b.push(block_on(11.40, 4.31, 3.20, 0.36, CandyBeam));

    // Story 3 ice gallery crowned with heavy Fruitcake Stone (`y = 4.67..6.58`)
    b.push(block_on(10.35, 4.67, 0.46, 1.55, Ice));
    b.push(block_on(12.45, 4.67, 0.46, 1.55, Ice));
    b.push(block_on(11.40, 6.22, 2.70, 0.36, FruitcakeStone));

    // Story 4 summit belfry (`y = 6.58..8.27`)
    b.push(block_on(10.60, 6.58, 0.42, 1.35, Gingerbread));
    b.push(block_on(12.20, 6.58, 0.42, 1.35, Gingerbread));
    b.push(block_on(11.40, 7.93, 2.16, 0.34, Marshmallow));

    // Rear 2-story garrison bunker (`x = 13.82..16.38`)
    b.push(block_on(14.10, 0.0, 0.48, 1.90, Gingerbread));
    b.push(block_on(16.10, 0.0, 0.48, 1.90, FruitcakeStone));
    b.push(block_on(15.10, 1.90, 2.56, 0.36, CandyBeam));
    b.push(block_on(14.30, 2.26, 0.44, 1.50, Ice));
    b.push(block_on(15.90, 2.26, 0.44, 1.50, Ice));
    b.push(block_on(15.10, 3.76, 2.16, 0.34, Marshmallow));

    let mut elves = vec![
        ElfSpawn {
            x: 11.40,
            y: 2.51,
            name: "Bramble",
            archetype: 3,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 11.40,
            y: 4.67,
            name: "Nutmeg",
            archetype: 4,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 11.40,
            y: 6.58,
            name: "Capt. Jingle",
            archetype: 1,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 15.10,
            y: 0.0,
            name: "Snicker",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 15.10,
            y: 2.26,
            name: "Capt. Holly",
            archetype: 2,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    let rear = b.iter().map(|s| s.x + s.w * 0.5).fold(0.0_f32, f32::max);
    rear_sentry(&mut b, &mut elves, rear + 5.0, "Pip", 1);

    FortBlueprint { blocks: b, elves }
}

/// Fort 3: Marshmallow Bastion — Close-mid range (`x = 4.64..15.78`), tiered bouncy marshmallow
/// curtain walls, brittle ice skylight over an upper keg, and a 2-story rear watchtower!
fn build_marshmallow_bastion() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Tiered bouncy front rampart deflecting flat shots
    b.push(block_on(5.00, 0.0, 0.66, 1.40, FruitcakeStone));
    b.push(block_on(5.00, 1.40, 0.72, 1.75, Marshmallow));
    b.push(block_on(6.25, 0.0, 0.64, 1.85, Marshmallow));

    // Main Bastion ground piers (outer stone, crucial brittle ice center!)
    b.push(block_on(7.70, 0.0, 0.56, 2.15, FruitcakeStone));
    b.push(block_on(10.30, 0.0, 0.50, 2.15, Ice));
    b.push(block_on(12.90, 0.0, 0.56, 2.15, FruitcakeStone));

    // Courtyard keg in left bay
    b.push(block_on(9.00, 0.0, 0.68, 0.78, OrnamentKeg));

    // Non-overlapping candy beams (0.08m gap centered over x = 10.30)
    b.push(block_on(8.94, 2.15, 2.64, 0.36, CandyBeam));
    b.push(block_on(11.66, 2.15, 2.64, 0.36, CandyBeam));

    // Story 2: bouncy marshmallow left wall, twin ice inner struts, gingerbread rear wall
    b.push(block_on(7.90, 2.51, 0.52, 1.75, Marshmallow));
    b.push(block_on(9.88, 2.51, 0.44, 1.75, Ice));
    b.push(block_on(10.72, 2.51, 0.44, 1.75, Ice));
    b.push(block_on(12.70, 2.51, 0.52, 1.75, Gingerbread));

    // Upper keg perched inside the right bay below the ice skylight!
    b.push(block_on(11.70, 2.51, 0.64, 0.74, OrnamentKeg));

    // Upper roofs: bouncy marshmallow on left, shatterable ice skylight on right!
    b.push(block_on(8.89, 4.26, 2.52, 0.36, Marshmallow));
    b.push(block_on(11.71, 4.26, 2.52, 0.36, Ice));

    // Heavy stone ballast perched atop the marshmallow roof
    b.push(block_on(8.89, 4.62, 0.96, 0.72, FruitcakeStone));

    // Rear 2-story watchtower (`x = 13.62..15.78`)
    b.push(block_on(13.90, 0.0, 0.48, 2.15, Gingerbread));
    b.push(block_on(15.50, 0.0, 0.48, 2.15, FruitcakeStone));
    b.push(block_on(14.70, 2.15, 2.16, 0.36, CandyBeam));
    b.push(block_on(14.05, 2.51, 0.44, 1.50, Ice));
    b.push(block_on(15.35, 2.51, 0.44, 1.50, Gingerbread));
    b.push(block_on(14.70, 4.01, 1.84, 0.34, Marshmallow));

    let mut elves = vec![
        ElfSpawn {
            x: 11.66,
            y: 0.0,
            name: "Mallow",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 8.89,
            y: 2.51,
            name: "Puff",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 11.71,
            y: 4.62,
            name: "Capt. Glaze",
            archetype: 3,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 14.70,
            y: 0.0,
            name: "Smores",
            archetype: 4,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 14.70,
            y: 2.51,
            name: "Capt. Fluff",
            archetype: 1,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    let rear = b.iter().map(|s| s.x + s.w * 0.5).fold(0.0_f32, f32::max);
    // Two kegs throw rubble a long way here: the sentry post sits further back.
    rear_sentry(&mut b, &mut elves, rear + 7.5, "Figgy", 2);

    FortBlueprint { blocks: b, elves }
}

/// Fort 4: Candy Citadel — Long range (`x = 11.37..22.32`), massive 3-wing fortress:
/// 3-story West Stone Bastion + Central Peppermint Archway + 3-story East Keep in a strong headwind!
fn build_candy_citadel() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // West 3-story Stone Bastion (`center x = 12.80`)
    b.push(block_on(11.68, 0.0, 0.56, 2.15, FruitcakeStone));
    b.push(block_on(13.92, 0.0, 0.52, 2.15, Gingerbread));
    b.push(block_on(12.80, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(12.80, 2.15, 2.86, 0.36, CandyBeam));

    b.push(block_on(11.95, 2.51, 0.46, 1.70, Ice));
    b.push(block_on(13.65, 2.51, 0.46, 1.70, Ice));
    b.push(block_on(12.80, 4.21, 2.30, 0.36, FruitcakeStone));

    b.push(block_on(12.10, 4.57, 0.42, 1.40, Gingerbread));
    b.push(block_on(13.50, 4.57, 0.42, 1.40, Gingerbread));
    b.push(block_on(12.80, 5.97, 1.96, 0.34, Marshmallow));

    // Central Peppermint Archway (`center x = 16.40`)
    b.push(block_on(15.30, 0.0, 0.46, 2.15, Ice));
    b.push(block_on(17.50, 0.0, 0.46, 2.15, Ice));
    b.push(block_on(16.40, 2.15, 2.80, 0.36, CandyBeam));

    b.push(block_on(15.45, 2.51, 0.44, 1.60, Gingerbread));
    b.push(block_on(17.35, 2.51, 0.44, 1.60, Gingerbread));
    b.push(block_on(16.40, 4.11, 2.48, 0.36, Marshmallow));
    b.push(block_on(16.40, 4.47, 0.92, 0.72, FruitcakeStone));

    // East 3-Story Citadel Keep (`center x = 20.60`)
    b.push(block_on(19.20, 0.0, 0.54, 2.20, Gingerbread));
    b.push(block_on(22.00, 0.0, 0.56, 2.20, FruitcakeStone));
    b.push(block_on(20.60, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(20.60, 2.20, 3.44, 0.36, CandyBeam));

    b.push(block_on(19.50, 2.56, 0.48, 1.80, Gingerbread));
    b.push(block_on(21.70, 2.56, 0.48, 1.80, FruitcakeStone));
    b.push(block_on(20.60, 4.36, 2.84, 0.36, CandyBeam));

    b.push(block_on(19.75, 4.72, 0.44, 1.50, Ice));
    b.push(block_on(21.45, 4.72, 0.44, 1.50, Ice));
    b.push(block_on(20.60, 6.22, 2.30, 0.36, FruitcakeStone));
    b.push(block_on(20.60, 6.58, 0.80, 0.80, Ice));

    let mut elves = vec![
        ElfSpawn {
            x: 12.80,
            y: 2.51,
            name: "Gingersnap",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 12.80,
            y: 4.57,
            name: "Capt. Frost",
            archetype: 4,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 16.40,
            y: 0.0,
            name: "Fudge",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 16.40,
            y: 2.51,
            name: "Capt. Mistle",
            archetype: 3,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 20.60,
            y: 2.56,
            name: "Crackle",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 20.60,
            y: 4.72,
            name: "Peppermint",
            archetype: 0,
            kind: ElfKind::Scout,
        },
    ];

    let rear = b.iter().map(|s| s.x + s.w * 0.5).fold(0.0_f32, f32::max);
    rear_sentry(&mut b, &mut elves, rear + 5.0, "Tinsel", 3);

    FortBlueprint { blocks: b, elves }
}

/// Fort 5: Glacial Fortress — Far range (`x = 13.96..25.91`), outer breakwater, stacked ice & stone
/// drop-vaults, elevated keg hall, and a 3-story alpine keep in a gusty tailwind!
fn build_glacial_fortress() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Outer Stone & Ice Breakwater (`x = 14.30`)
    b.push(block_on(14.30, 0.0, 0.68, 1.90, FruitcakeStone));
    b.push(block_on(14.30, 1.90, 0.58, 1.25, Ice));
    b.push(block_on(14.30, 3.15, 0.64, 0.80, Marshmallow));

    // West Glacier Vault (`center x = 17.50`)
    b.push(block_on(16.20, 0.0, 0.52, 2.15, Ice));
    b.push(block_on(18.80, 0.0, 0.52, 2.15, Ice));
    b.push(block_on(17.50, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(17.50, 2.15, 3.20, 0.36, CandyBeam));

    b.push(block_on(16.45, 2.51, 0.48, 1.75, Gingerbread));
    b.push(block_on(18.55, 2.51, 0.48, 1.75, Gingerbread));
    b.push(block_on(17.50, 4.26, 2.70, 0.40, FruitcakeStone));

    b.push(block_on(16.65, 4.66, 0.42, 1.45, Ice));
    b.push(block_on(18.35, 4.66, 0.42, 1.45, Ice));
    b.push(block_on(17.50, 6.11, 2.24, 0.36, Ice));

    // Central Frost Hall (`center x = 21.00`)
    b.push(block_on(19.90, 0.0, 0.50, 2.15, FruitcakeStone));
    b.push(block_on(22.10, 0.0, 0.50, 2.15, Gingerbread));
    b.push(block_on(21.00, 2.15, 2.80, 0.36, CandyBeam));

    b.push(block_on(20.10, 2.51, 0.44, 1.65, Ice));
    b.push(block_on(21.90, 2.51, 0.44, 1.65, Ice));
    b.push(block_on(21.00, 2.51, 0.64, 0.74, OrnamentKeg));
    b.push(block_on(21.00, 4.16, 2.36, 0.36, Marshmallow));

    // East Alpine Keep (`center x = 24.40`)
    b.push(block_on(23.20, 0.0, 0.52, 2.20, Gingerbread));
    b.push(block_on(25.60, 0.0, 0.56, 2.20, FruitcakeStone));
    b.push(block_on(24.40, 2.20, 3.02, 0.36, CandyBeam));

    b.push(block_on(23.45, 2.56, 0.48, 1.80, Ice));
    b.push(block_on(25.35, 2.56, 0.48, 1.80, FruitcakeStone));
    b.push(block_on(24.40, 4.36, 2.50, 0.36, CandyBeam));

    b.push(block_on(23.65, 4.72, 0.42, 1.50, Ice));
    b.push(block_on(25.15, 4.72, 0.42, 1.50, Ice));
    b.push(block_on(24.40, 6.22, 2.04, 0.36, FruitcakeStone));

    let mut elves = vec![
        ElfSpawn {
            x: 17.50,
            y: 2.51,
            name: "Icicle",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 17.50,
            y: 4.66,
            name: "Capt. Shiver",
            archetype: 3,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 21.00,
            y: 0.0,
            name: "Flurry",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 21.00,
            y: 4.52,
            name: "Sleet",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 24.40,
            y: 0.0,
            name: "Brrrt",
            archetype: 4,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 24.40,
            y: 2.56,
            name: "Glacier",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 24.40,
            y: 4.72,
            name: "Capt. Blizzard",
            archetype: 1,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    let rear = b.iter().map(|s| s.x + s.w * 0.5).fold(0.0_f32, f32::max);
    rear_sentry(&mut b, &mut elves, rear + 5.0, "Mittens", 4);

    FortBlueprint { blocks: b, elves }
}

/// Fort 6: Krampus Keep — Extreme long range (`x = 16.05..28.76`) grand finale!
/// Outer armored barbican, 3-story central powder magazine with heavy Fruitcake drop-ceiling,
/// colossal 4-story Inner Keep (`8.42m` tall!), 8 elves (3 Armored Captains), alpine headwind!
fn build_krampus_keep() -> FortBlueprint {
    use BlockMaterial::*;
    let mut b = Vec::new();

    // Outer Armored Barbican (`center x = 17.30`)
    b.push(block_on(16.35, 0.0, 0.60, 2.20, FruitcakeStone));
    b.push(block_on(18.25, 0.0, 0.48, 2.20, Ice));
    b.push(block_on(17.30, 2.20, 2.56, 0.36, CandyBeam));
    b.push(block_on(16.55, 2.56, 0.48, 1.50, Marshmallow));
    b.push(block_on(18.05, 2.56, 0.46, 1.50, Gingerbread));
    b.push(block_on(17.30, 4.06, 2.06, 0.36, Marshmallow));

    // Central Double-Decker Magazine (`center x = 21.10`)
    b.push(block_on(19.75, 0.0, 0.48, 2.05, Ice));
    b.push(block_on(22.45, 0.0, 0.48, 2.05, Ice));
    b.push(block_on(21.10, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(21.10, 2.05, 3.28, 0.36, CandyBeam));

    b.push(block_on(20.00, 2.41, 0.48, 1.75, Gingerbread));
    b.push(block_on(22.20, 2.41, 0.48, 1.75, Gingerbread));
    b.push(block_on(21.10, 4.16, 2.80, 0.40, FruitcakeStone));

    b.push(block_on(20.25, 4.56, 0.42, 1.50, Ice));
    b.push(block_on(21.95, 4.56, 0.42, 1.50, Ice));
    b.push(block_on(21.10, 6.06, 2.26, 0.36, CandyBeam));

    // Colossal 4-Story Inner Keep (`center x = 25.80`)
    b.push(block_on(24.15, 0.0, 0.58, 2.25, FruitcakeStone));
    b.push(block_on(27.45, 0.0, 0.58, 2.25, FruitcakeStone));
    b.push(block_on(25.80, 0.0, 0.68, 0.78, OrnamentKeg));
    b.push(block_on(25.80, 2.25, 3.94, 0.36, CandyBeam));

    b.push(block_on(24.45, 2.61, 0.50, 1.85, Ice));
    b.push(block_on(27.15, 2.61, 0.50, 1.85, Gingerbread));
    b.push(block_on(25.80, 4.46, 3.32, 0.36, CandyBeam));

    b.push(block_on(24.75, 4.82, 0.46, 1.55, Gingerbread));
    b.push(block_on(26.85, 4.82, 0.46, 1.55, Ice));
    b.push(block_on(25.80, 6.37, 2.72, 0.36, FruitcakeStone));

    b.push(block_on(25.00, 6.73, 0.42, 1.35, Ice));
    b.push(block_on(26.60, 6.73, 0.42, 1.35, Ice));
    b.push(block_on(25.80, 8.08, 2.16, 0.34, Marshmallow));

    // Rear Stone Buttress
    b.push(block_on(28.45, 0.0, 0.62, 2.40, FruitcakeStone));

    let mut elves = vec![
        ElfSpawn {
            x: 17.30,
            y: 0.0,
            name: "Cinder",
            archetype: 0,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 17.30,
            y: 2.56,
            name: "Ember",
            archetype: 3,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 21.10,
            y: 2.41,
            name: "Brimstone",
            archetype: 1,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 21.10,
            y: 4.56,
            name: "Capt. Coal",
            archetype: 4,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 25.80,
            y: 2.61,
            name: "Soot",
            archetype: 2,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 25.80,
            y: 4.82,
            name: "Grumble",
            archetype: 3,
            kind: ElfKind::Scout,
        },
        ElfSpawn {
            x: 25.80,
            y: 6.73,
            name: "Capt. Ash",
            archetype: 4,
            kind: ElfKind::ArmoredCaptain,
        },
        ElfSpawn {
            x: 25.80,
            y: 8.42,
            name: "Gen. Kramp",
            archetype: 1,
            kind: ElfKind::ArmoredCaptain,
        },
    ];

    let rear = b.iter().map(|s| s.x + s.w * 0.5).fold(0.0_f32, f32::max);
    rear_sentry(&mut b, &mut elves, rear + 5.0, "Yule", 0);

    FortBlueprint { blocks: b, elves }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fort_table_is_in_campaign_order_and_every_def_is_sane() {
        for (i, def) in FORTS.iter().enumerate() {
            assert_eq!(def.id.index(), i, "FORTS must be ordered by FortId");
            assert_eq!(FortId::from_index(i), Some(def.id));
            assert!(def.wind_min <= def.wind_max);
            assert!(def.preview_fraction > 0.3 && def.preview_fraction <= 1.0);
            assert!(def.par_shots >= 1 && (def.par_shots as u32) <= def.loadout.total());
            assert!(!def.name.is_empty() && !def.intro.is_empty());
            let bp = def.id.blueprint();
            assert!(!bp.blocks.is_empty() && !bp.elves.is_empty());
        }
        assert_eq!(FORTS[0].preview_fraction, 1.0, "fort 1 shows the full arc");
        assert_eq!(FortId::KrampusKeep.next(), None, "no wrap from the last fort to the first");
        assert_eq!(FortId::GingerbreadGate.prev(), None);
        assert_eq!(FortId::from_index(FortId::COUNT), None);
        assert_eq!(FortId::GingerbreadGate.next(), Some(FortId::FrostingTower));
    }
}
