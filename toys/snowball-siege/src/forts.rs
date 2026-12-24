//! Fort level data: one [`FortDef`] per fort (name, wind, loadout, par, challenge, preview fraction,
//! intro line and blueprint builder), block materials and blueprints. Pure data, no physics.

use crate::ammo::{AmmoKind, Loadout};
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
    /// True: every shot draws its own wind from the range (announced before the player aims).
    /// False: one wind for the whole attempt, so the last shot's ghost trail stays a valid guide.
    pub wind_per_shot: bool,
    /// Explicit ammunition for the fort.
    pub loadout: Loadout,
    /// Clearing in this many shots or fewer earns the second star.
    pub par_shots: u8,
    /// Optional challenge for the third star.
    pub challenge: Option<Challenge>,
    /// Fraction (0..=1) of the predicted flight shown by the aim preview.
    pub preview_fraction: f32,
    /// Information level of the aim UI's landing marker (see `SiegeSim::predict_landing`):
    /// 0 = the exact predicted first contact; otherwise the marker is snapped to a grid of this
    /// pitch (m) and should be drawn as a tick of this half-width.
    pub landing_spread: f32,
    /// The ammo the fort's gimmick is meant for (`None`: anything works), and whether its tap
    /// ability is part of the trick (the Icicle's dive on the last fort).
    pub gimmick_ammo: Option<AmmoKind>,
    pub gimmick_tap: bool,
    pub blueprint: fn() -> FortBlueprint,
}

/// The single fort table, in campaign order.
pub static FORTS: [FortDef; FortId::COUNT] = [
    FortDef {
        id: FortId::GingerbreadGate,
        name: "Gingerbread Gate",
        subtitle: "Close Range • Powder Kegs Under the Arch • Calm Air",
        intro: "Drag back to aim. Hit a keg: it sets off its neighbour and the gate comes down.",
        wind_min: 0.0,
        wind_max: 0.0,
        wind_per_shot: false,
        loadout: Loadout::new(6, 0, 1, 0),
        par_shots: 3,
        challenge: Some(Challenge::KegChain(2)),
        preview_fraction: 1.0,
        landing_spread: 0.0,
        gimmick_ammo: None,
        gimmick_tap: false,
        blueprint: build_gingerbread_gate,
    },
    FortDef {
        id: FortId::FrostingTower,
        name: "Frosting Spire",
        subtitle: "Mid Range • Ice Balconies & a Toppling Spire • Light Headwind",
        intro: "Tap a Splitter in flight to rake the balconies. Hit the spire high: it falls on the bunker.",
        wind_min: -0.6,
        wind_max: -0.25,
        wind_per_shot: false,
        loadout: Loadout::new(4, 2, 2, 0),
        par_shots: 4,
        challenge: Some(Challenge::MultiKo(2)),
        preview_fraction: 0.85,
        landing_spread: 0.0,
        gimmick_ammo: None,
        gimmick_tap: false,
        blueprint: build_frosting_tower,
    },
    FortDef {
        id: FortId::MarshmallowBastion,
        name: "Marshmallow Bastion",
        subtitle: "Mid Range • Marshmallow-Plugged Cave • Tailwind",
        intro: "Snowballs bounce off marshmallow and rock. An Icicle punches through the plug into the keg behind it.",
        wind_min: 0.3,
        wind_max: 0.7,
        wind_per_shot: false,
        loadout: Loadout::new(4, 0, 1, 3),
        par_shots: 3,
        challenge: Some(Challenge::NoBombs),
        preview_fraction: 0.8,
        landing_spread: 0.0,
        gimmick_ammo: Some(AmmoKind::Icicle),
        gimmick_tap: false,
        blueprint: build_marshmallow_bastion,
    },
    FortDef {
        id: FortId::CandyCitadel,
        name: "Candy Citadel",
        subtitle: "Mid Range • Clifftop Gallows • Headwind",
        intro: "Helmets shrug off one hit. Hit a hanging weight or its ice rope: it drops on the captains.",
        wind_min: -0.9,
        wind_max: -0.4,
        wind_per_shot: true,
        loadout: Loadout::new(3, 2, 1, 0),
        par_shots: 4,
        challenge: Some(Challenge::MultiKo(3)),
        preview_fraction: 0.8,
        landing_spread: 0.5,
        gimmick_ammo: None,
        gimmick_tap: false,
        blueprint: build_candy_citadel,
    },
    FortDef {
        id: FortId::GlacialFortress,
        name: "Glacial Fortress",
        subtitle: "Long Range • Keg Slide & Ice Hall • Shifting Tailwind",
        intro: "Smash the big ice chock on the slide: the keg sleds down onto the vault. Shards shred ice.",
        wind_min: 0.45,
        wind_max: 1.1,
        wind_per_shot: true,
        loadout: Loadout::new(3, 3, 0, 2),
        par_shots: 4,
        challenge: Some(Challenge::KegChain(2)),
        preview_fraction: 0.75,
        landing_spread: 0.5,
        gimmick_ammo: None,
        gimmick_tap: false,
        blueprint: build_glacial_fortress,
    },
    FortDef {
        id: FortId::KrampusKeep,
        name: "Krampus Keep",
        subtitle: "Long Range • Clifftop Keep & Stone Bunker • Alpine Gale",
        intro: "The General's stone bunker soaks up bombs. Tap an Icicle above it: it dives straight down through the lid.",
        wind_min: -1.2,
        wind_max: -0.5,
        wind_per_shot: true,
        loadout: Loadout::new(3, 2, 1, 3),
        par_shots: 5,
        challenge: Some(Challenge::ShotsAtMost(4)),
        preview_fraction: 0.75,
        landing_spread: 0.5,
        gimmick_ammo: Some(AmmoKind::Icicle),
        gimmick_tap: true,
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
                base_hp: 22.0,
                blast_dmg_mult: 2.10,
                impact_dmg_mult: 2.60,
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

/// How a block is attached to the world when the fort loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mount {
    /// An ordinary free rigid body.
    #[default]
    Free,
    /// Frozen in place (ice ramps, chocks, ropes tied to terrain): it never moves, but unless it
    /// is Bedrock it can still be damaged and destroyed.
    Fixed,
    /// Frozen in place for as long as the block at this index of [`FortBlueprint::blocks`] is
    /// alive and has not been dislodged; then it drops as an ordinary rigid body.
    HungFrom(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct BlockSpec {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub material: BlockMaterial,
    /// Rotation in radians (counter-clockwise); 0 for ordinary upright masonry.
    pub angle: f32,
    pub mount: Mount,
    /// Multiplier on the material's hit points (thick glacier ice for slides and the like).
    pub hp_scale: f32,
    /// Part of the fort's signature trick (see `SiegeSim::gimmick_targets`): the thing the
    /// briefing tells the player to hit, which the UI may highlight.
    pub gimmick: bool,
}

impl BlockSpec {
    pub const fn new(x: f32, y: f32, w: f32, h: f32, material: BlockMaterial) -> Self {
        Self {
            x,
            y,
            w,
            h,
            material,
            angle: 0.0,
            mount: Mount::Free,
            hp_scale: 1.0,
            gimmick: false,
        }
    }

    pub const fn fixed(mut self) -> Self {
        self.mount = Mount::Fixed;
        self
    }

    pub const fn hung_from(mut self, anchor: usize) -> Self {
        self.mount = Mount::HungFrom(anchor);
        self
    }

    /// Mark as (part of) the fort's highlighted gimmick target.
    pub const fn gimmick(mut self) -> Self {
        self.gimmick = true;
        self
    }

    /// Multiply the block's hit points by `hp_scale`.
    pub const fn sturdy(mut self, hp_scale: f32) -> Self {
        self.hp_scale = hp_scale;
        self
    }

    pub const fn tilted(mut self, angle: f32) -> Self {
        self.angle = angle;
        self
    }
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

/// Small helper for laying out a fort: blocks are placed by their bottom edge, and every `put`
/// returns the block's index so ropes and weights can refer to their anchors.
#[derive(Default)]
struct Builder {
    blocks: Vec<BlockSpec>,
    elves: Vec<ElfSpawn>,
}

impl Builder {
    fn push(&mut self, spec: BlockSpec) -> usize {
        self.blocks.push(spec);
        self.blocks.len() - 1
    }

    /// A free block whose bottom sits at `bottom`.
    fn put(&mut self, x: f32, bottom: f32, w: f32, h: f32, m: BlockMaterial) -> usize {
        self.push(BlockSpec::new(x, bottom + h * 0.5, w, h, m))
    }

    /// A block frozen in place until destroyed (balconies, ropes, chocks).
    fn fixed(&mut self, x: f32, bottom: f32, w: f32, h: f32, m: BlockMaterial) -> usize {
        self.push(BlockSpec::new(x, bottom + h * 0.5, w, h, m).fixed())
    }

    /// Static terrain spanning `x0..x1`, `y0..y1`.
    fn rock(&mut self, x0: f32, x1: f32, y0: f32, y1: f32) -> usize {
        self.push(BlockSpec::new(
            0.5 * (x0 + x1),
            0.5 * (y0 + y1),
            x1 - x0,
            y1 - y0,
            BlockMaterial::Bedrock,
        ))
    }

    /// A weight on a rope: an ice rope of `rope_len` tied at `ceiling_y`, and a `w`×`h` block of
    /// `m` hanging from it. Cut the rope and the weight drops.
    /// Returns the weight's index.
    fn hang(
        &mut self,
        x: f32,
        ceiling_y: f32,
        rope_len: f32,
        w: f32,
        h: f32,
        m: BlockMaterial,
    ) -> usize {
        let rope = self.fixed(x, ceiling_y - rope_len, 0.2, rope_len, BlockMaterial::Ice);
        let top = ceiling_y - rope_len;
        self.push(BlockSpec::new(x, top - h * 0.5, w, h, m).hung_from(rope))
    }

    /// A `w`×`h` block resting on the upper face of the tilted slab `ramp`, `along` metres from
    /// the slab's centre (positive = towards its right-hand end).
    fn on_ramp(&mut self, ramp: usize, along: f32, w: f32, h: f32, m: BlockMaterial) -> BlockSpec {
        let r = self.blocks[ramp];
        let (sin, cos) = r.angle.sin_cos();
        let up = 0.5 * (r.h + h) + 0.004;
        BlockSpec::new(
            r.x + cos * along - sin * up,
            r.y + sin * along + cos * up,
            w,
            h,
            m,
        )
        .tilted(r.angle)
    }

    /// Mark block `idx` as part of the fort's highlighted gimmick.
    fn mark(&mut self, idx: usize) {
        self.blocks[idx].gimmick = true;
    }

    fn elf(&mut self, x: f32, feet_y: f32, name: &'static str, archetype: u8, kind: ElfKind) {
        self.elves.push(ElfSpawn {
            x,
            y: feet_y,
            name,
            archetype,
            kind,
        });
    }

    fn scout(&mut self, x: f32, feet_y: f32, name: &'static str, archetype: u8) {
        self.elf(x, feet_y, name, archetype, ElfKind::Scout);
    }

    fn captain(&mut self, x: f32, feet_y: f32, name: &'static str, archetype: u8) {
        self.elf(x, feet_y, name, archetype, ElfKind::ArmoredCaptain);
    }

    fn build(self) -> FortBlueprint {
        FortBlueprint {
            blocks: self.blocks,
            elves: self.elves,
        }
    }
}

/// Fort 1: Gingerbread Gate — the tutorial. Two kegs sit in plain view under the gate arch with
/// a guard between them (hit either keg: both go, the arch and its belfry come down). Behind it
/// an ice hut with a stone cap (crack a wall, the roof drops) and a lookout on a gingerbread
/// stack (knock him off).
fn build_gingerbread_gate() -> FortBlueprint {
    use BlockMaterial::*;
    let mut f = Builder::default();

    // Gate arch over the powder walk.
    f.put(5.2, 0.0, 0.5, 2.2, Gingerbread);
    f.put(8.8, 0.0, 0.5, 2.2, Gingerbread);
    f.put(7.0, 2.2, 4.3, 0.36, CandyBeam);
    let k = f.put(6.2, 0.0, 0.68, 0.78, OrnamentKeg);
    f.mark(k);
    let k = f.put(7.8, 0.0, 0.68, 0.78, OrnamentKeg);
    f.mark(k);
    f.scout(7.0, 0.0, "Crumb", 0);
    // An ice belfry on the lintel.
    f.put(6.25, 2.56, 0.3, 1.1, Ice);
    f.put(7.75, 2.56, 0.3, 1.1, Ice);
    f.put(7.0, 3.66, 2.0, 0.3, CandyBeam);
    f.scout(7.0, 2.56, "Tinsel", 1);

    // Ice hut with a fruitcake cap.
    f.put(11.0, 0.0, 0.4, 1.5, Ice);
    f.put(12.4, 0.0, 0.4, 1.5, Ice);
    f.put(11.7, 1.5, 2.0, 0.28, Ice);
    f.put(11.7, 1.78, 1.1, 0.5, FruitcakeStone);
    f.scout(11.7, 0.0, "Sprout", 3);

    // Lookout stack.
    f.put(16.6, 0.0, 1.1, 1.4, Gingerbread);
    f.put(16.6, 1.4, 1.1, 1.4, Gingerbread);
    f.put(16.25, 2.8, 0.3, 0.7, Ice);
    f.scout(16.8, 2.8, "Pip", 2);

    f.build()
}

/// Fort 2: Frosting Spire — dominoes and the Splitter. Three scouts stand on open ice balconies
/// bolted to a frozen crag (one Splitter fan reaches all three floors); behind it a tall, slender
/// spire with a stone crown and a lookout on top stands next to an ice-roofed bunker with a keg
/// inside: hit the spire high and it topples onto the garrison. The first helmeted captain
/// stands in a rock niche at the foot of the crag (he needs two hits, or a bomb).
fn build_frosting_tower() -> FortBlueprint {
    use BlockMaterial::*;
    let mut f = Builder::default();

    // The crag: a captain in the niche at its foot, a rock ledge above him and an ice balcony
    // above that (with icicles that fall when the balcony breaks).
    f.rock(9.6, 11.0, 0.0, 4.9);
    f.rock(8.0, 9.6, 1.9, 2.3);
    let balcony = f.fixed(8.85, 4.2, 1.5, 0.26, Ice);
    f.push(BlockSpec::new(8.3, 3.94, 0.2, 0.5, Ice).hung_from(balcony));
    f.push(BlockSpec::new(9.35, 3.99, 0.2, 0.4, Ice).hung_from(balcony));
    f.captain(8.9, 0.0, "Capt. Holly", 2);
    f.scout(8.45, 2.3, "Nutmeg", 4);
    f.scout(8.5, 4.46, "Icing", 0);

    // The spire: three slender drums and a crown.
    f.put(13.2, 0.0, 0.8, 2.0, Gingerbread);
    f.put(13.2, 2.0, 0.8, 2.0, Gingerbread);
    let top = f.put(13.2, 4.0, 0.8, 2.0, CandyBeam);
    f.mark(top);
    f.put(13.2, 6.0, 1.2, 0.6, FruitcakeStone);
    f.scout(13.2, 6.6, "Jingle", 1);

    // The bunker it falls on.
    f.put(15.2, 0.0, 0.45, 1.7, Gingerbread);
    f.put(17.6, 0.0, 0.45, 1.7, Gingerbread);
    f.put(16.4, 1.7, 2.9, 0.3, Ice);
    f.put(17.3, 2.0, 0.5, 0.8, Gingerbread);
    f.scout(15.8, 0.0, "Snicker", 0);
    f.put(16.4, 0.0, 0.6, 0.7, OrnamentKeg);
    f.scout(17.0, 0.0, "Bramble", 3);

    f.build()
}

/// Fort 3: Marshmallow Bastion — cover and the Icicle. The garrison sits in a rock cave whose
/// mouth is plugged with marshmallow: snowballs bounce off, lobs hit the rock shelf. An Icicle
/// goes straight through the plug (or a bomb roasts it). A scout holds the shelf behind a stone
/// parapet, and a lookout stands on the cliff top.
fn build_marshmallow_bastion() -> FortBlueprint {
    use BlockMaterial::*;
    let mut f = Builder::default();

    // A low marshmallow bale; a sentry between it and the cave mouth.
    f.put(6.4, 0.0, 0.9, 0.8, Marshmallow);
    f.scout(7.7, 0.0, "Toast", 1);

    // Cliff and overhanging shelf: a cave open to the west.
    f.rock(13.0, 14.4, 0.0, 5.0);
    f.rock(9.0, 13.0, 2.4, 2.95);
    // The marshmallow plug in the cave mouth.
    // (It stands just proud of the shelf, so a lobbed Icicle can come down through its top.)
    let plug = f.put(8.72, 0.0, 0.56, 2.38, Marshmallow);
    f.mark(plug);
    // Right behind the plug: the powder keg, then the garrison.
    f.put(9.38, 0.0, 0.68, 0.78, OrnamentKeg);
    f.scout(10.3, 0.0, "Mallow", 2);
    f.scout(11.0, 0.0, "Puff", 0);
    f.scout(11.7, 0.0, "Fluff", 3);

    // The shelf: stone parapet, a scout, and a marshmallow pad on the cliff face behind him.
    f.put(9.4, 2.95, 0.6, 1.1, FruitcakeStone);
    f.scout(10.6, 2.95, "Glaze", 3);
    f.fixed(12.75, 2.95, 0.5, 2.05, Marshmallow);

    // Cliff-top lookout.
    f.scout(13.7, 5.0, "Smores", 4);

    f.build()
}

/// Fort 4: Candy Citadel — high ground and hanging weights. The citadel stands on a rock plateau
/// (flat shots hit the cliff) under a gallows arm (lobs hit the arm). Two captains, each with an
/// aide, shelter under fruitcake weights on ice ropes: cut a rope and the weight does what
/// snowballs cannot. A lookout stands at the far end of the arm.
fn build_candy_citadel() -> FortBlueprint {
    use BlockMaterial::*;
    let mut f = Builder::default();

    // Picket out in the open in front of the cliff, with an ice windbreak behind him.
    f.scout(7.9, 0.0, "Fudge", 2);
    f.put(8.6, 0.0, 0.45, 1.2, Ice);

    // Plateau, gallows post and arm.
    f.rock(10.0, 18.6, 0.0, 1.6);
    f.rock(17.8, 18.6, 1.6, 8.0);
    f.rock(11.8, 18.6, 8.0, 8.5);

    // A gingerbread parapet on the cliff edge.
    f.put(10.35, 1.6, 0.5, 0.9, Gingerbread);

    // A captain and an aide under each weight, candy-cane posts between them.
    f.put(12.0, 1.6, 0.25, 0.8, CandyBeam);
    let w = f.hang(13.0, 8.0, 2.6, 1.2, 1.2, FruitcakeStone);
    f.mark(w);
    f.scout(12.75, 1.6, "Gingersnap", 0);
    f.captain(13.3, 1.6, "Capt. Frost", 4);
    f.put(14.3, 1.6, 0.25, 0.8, CandyBeam);
    let w = f.hang(15.6, 8.0, 2.6, 1.2, 1.2, FruitcakeStone);
    f.mark(w);
    f.captain(15.35, 1.6, "Capt. Mistle", 3);
    f.scout(15.9, 1.6, "Peppermint", 0);

    // Crow's nest at the far end of the arm.
    f.put(16.9, 8.5, 0.3, 0.6, Ice);
    f.scout(17.7, 8.5, "Crackle", 1);

    f.build()
}

/// Fort 5: Glacial Fortress — ice everywhere. A keg waits near the top of an ice slide that
/// runs down *towards* the catapult, held by a big ice chock on its downhill (near) side: break
/// the chock and the keg sleds down onto the powder vault and sets off the keg inside. The captain
/// shelters under the slide behind the vault, a lookout stands on the launch tower, and behind
/// the tower two scouts sit in a hall whose stone roof rests on ice pillars. Splitter shards are
/// made for this.
fn build_glacial_fortress() -> FortBlueprint {
    use BlockMaterial::*;
    let mut f = Builder::default();

    // Powder yard at the foot of the slide: an ice wall towards the catapult, a taller one that
    // carries the slide's lower end, two scouts and a keg between them.
    f.put(8.6, 0.0, 0.4, 1.6, Ice);
    f.put(11.75, 0.0, 0.4, 2.1, Ice);
    f.put(9.4, 0.0, 0.68, 0.78, OrnamentKeg);
    f.scout(10.1, 0.0, "Brrrt", 4);
    f.scout(10.8, 0.0, "Glacier", 2);

    // Launch tower with a lookout; the captain stands under the slide in front of it.
    f.rock(16.3, 17.5, 0.0, 3.95);
    f.scout(17.0, 3.95, "Flurry", 0);
    f.captain(13.9, 0.0, "Capt. Blizzard", 1);

    // The slide (lower end on the yard wall, upper end on the tower), its keg, and the chock on
    // the keg's downhill side: frozen to the slide, facing the catapult, taller than the keg.
    let ramp = f.push(
        BlockSpec::new(14.015, 3.214, 5.2, 0.3, Ice)
            .tilted(0.38)
            .fixed()
            .sturdy(12.0),
    );
    // The keg is frozen to the chock: it lets go a moment after the chock is gone.
    let chock = f.on_ramp(ramp, 1.75 - 0.34 - 0.3 - 0.012, 0.6, 1.5, Ice);
    let chock = f.push(chock.hung_from(ramp).gimmick());
    let keg = f.on_ramp(ramp, 1.75, 0.68, 0.78, OrnamentKeg);
    f.push(keg.hung_from(chock));

    // Pillared hall behind the tower: stone roof on ice legs, an ice pinnacle and a lookout on top.
    f.put(19.4, 0.0, 0.36, 2.0, Ice);
    f.put(21.6, 0.0, 0.36, 2.0, Ice);
    f.put(20.5, 2.0, 3.0, 0.45, FruitcakeStone);
    f.put(20.0, 2.45, 0.5, 1.0, Ice);
    f.scout(21.1, 2.45, "Rime", 3);
    f.scout(20.1, 0.0, "Shiver", 2);
    f.scout(20.9, 0.0, "Sleet", 1);

    f.build()
}

/// Fort 6: Krampus Keep — everything at once. A keg picket behind a marshmallow bale, a plateau
/// with a parapet, a keg, a crow's nest and a captain under a hanging weight, and behind it the
/// General in a wide rock-cut bunker under three mortared fruitcake-stone lids that shrug off snowballs
/// and soak up bombs: dive an Icicle through a lid, then finish him through the hole.
fn build_krampus_keep() -> FortBlueprint {
    use BlockMaterial::*;
    let mut f = Builder::default();

    // Outer picket: two scouts and a keg behind a marshmallow bale.
    f.put(7.6, 0.0, 0.9, 1.3, Marshmallow);
    f.scout(8.5, 0.0, "Cinder", 0);
    f.put(9.2, 0.0, 0.68, 0.78, OrnamentKeg);
    f.scout(9.9, 0.0, "Spark", 4);

    // Plateau, gallows post and arm.
    f.rock(10.6, 15.8, 0.0, 1.8);
    f.rock(15.0, 15.8, 1.8, 7.6);
    f.rock(11.6, 15.8, 7.6, 8.1);
    f.put(10.95, 1.8, 0.5, 0.9, Gingerbread);
    f.scout(11.5, 1.8, "Ember", 3);
    f.put(12.1, 1.8, 0.6, 0.7, OrnamentKeg);
    f.hang(13.3, 7.6, 2.2, 1.2, 1.2, FruitcakeStone);
    f.captain(13.3, 1.8, "Capt. Coal", 4);
    f.put(12.0, 8.1, 0.3, 0.6, Ice);
    f.scout(13.4, 8.1, "Soot", 2);

    // The General's bunker: a wide rock-cut vault under three mortared fruitcake-stone lids
    // (wide enough that a dive tapped anywhere above it comes down on a lid).
    f.rock(17.9, 18.5, 0.0, 1.9);
    f.rock(23.3, 23.9, 0.0, 1.9);
    for x in [19.3, 20.9, 22.5] {
        let lid = f.fixed(x, 1.9, 1.6, 0.45, FruitcakeStone);
        f.mark(lid);
    }
    f.scout(19.9, 0.0, "Ash", 3);
    f.captain(21.5, 0.0, "Gen. Kramp", 1);
    // Roof watch.
    f.put(18.2, 1.9, 0.4, 0.6, Ice);
    f.scout(18.9, 2.35, "Grumble", 3);

    f.build()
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
            assert!(def.preview_fraction >= 0.75 && def.preview_fraction <= 1.0);
            assert!(def.par_shots >= 1 && (def.par_shots as u32) <= def.loadout.total());
            assert!(!def.name.is_empty() && !def.intro.is_empty());
            let bp = def.id.blueprint();
            assert!(!bp.blocks.is_empty() && !bp.elves.is_empty());
        }
        assert_eq!(FORTS[0].preview_fraction, 1.0, "fort 1 shows the full arc");
        assert_eq!(
            FortId::KrampusKeep.next(),
            None,
            "no wrap from the last fort to the first"
        );
        assert_eq!(FortId::GingerbreadGate.prev(), None);
        assert_eq!(FortId::from_index(FortId::COUNT), None);
        assert_eq!(FortId::GingerbreadGate.next(), Some(FortId::FrostingTower));
    }
}
