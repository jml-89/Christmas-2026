use engine::sim::Rng;

use crate::ammo::AmmoKind;
use crate::forts::{BlockMaterial, ElfKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BubbleTone {
    Quip,
    Panic,
    Hit,
    Taunt,
    Captain,
}

#[derive(Clone, Debug)]
pub struct SpeechBubble {
    pub elf_id: usize,
    pub speaker: &'static str,
    pub text: &'static str,
    pub tone: BubbleTone,
    pub ttl: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ElfChatterInfo {
    pub id: usize,
    pub name: &'static str,
    pub kind: ElfKind,
    pub helmet_intact: bool,
    pub x: f32,
    /// Height of the elf's boots above the snow (for "up here" lines).
    pub y: f32,
    pub knocked: bool,
}

/// An elf this far off the snow can truthfully say "up here".
pub const ELEVATED_Y: f32 = 1.6;

pub fn voice_pitch_for(elf_id: usize) -> f32 {
    const PITCHES: [f32; 8] = [0.16, 0.40, -0.22, 0.28, 0.04, 0.48, -0.28, 0.34];
    PITCHES[elf_id % PITCHES.len()]
}

const IDLE_QUIPS: &[&str] = &[
    "Is that a catapult or a giant pretzel?",
    "Bet you a candy cane you come up short!",
    "Nice aim... for a melted snowman!",
    "Careful—my hat's dry-clean only!",
    "Hope you packed extra snowballs!",
    "My cocoa's getting cold waiting for you!",
    "We built this fort to North Pole code!",
    "You call THAT a siege engine?!",
    "I've seen faster lobs from a sleepy reindeer!",
    "Pull it back harder, butterfingers!",
];

/// Idle boasts that only make sense when the fort really contains that material.
const GINGERBREAD_QUIPS: &[&str] = &[
    "Gingerbread walls—100% Santa-certified!",
    "Fresh-baked ramparts! Still warm!",
];
const STONE_QUIPS: &[&str] = &[
    "Try denting the fruitcake stone! Go ahead!",
    "Fruitcake stone: nobody's ever finished one!",
];
const ICE_QUIPS: &[&str] = &[
    "Careful, the ice floor's freshly polished!",
    "Solid ice! What could possibly go wrong?",
];
const MARSHMALLOW_QUIPS: &[&str] = &[
    "Marshmallow ramparts! Bounce THAT, snowball!",
    "Squishiest wall in the North Pole, pal!",
];
const KEG_QUIPS: &[&str] = &[
    "Nobody sneeze near the ornament kegs...",
    "Who stacked the kegs next to MY post?!",
];

const CAPTAIN_QUIPS: &[&str] = &[
    "Tin kettle helmet! Try denting THIS!",
    "Hold the battlements, cookie squad!",
    "My helmet laughs at snowballs!",
    "Fortress inspection passed—fire away!",
    "No snowball gets past Captain Brass-Kettle!",
];

const HEADWIND_QUIPS: &[&str] = &[
    "Hahaha! Good luck throwing into THAT gale!",
    "This headwind's doing half our job!",
    "Better crank the power—it's blowing a blizzard!",
    "Your snowballs are gonna boomerang right back!",
];

const TAILWIND_QUIPS: &[&str] = &[
    "Watch that tailwind—you'll overshoot to Siberia!",
    "Easy on the arm, the gale's carrying you!",
    "One breeze too many and you'll hit the North Star!",
];

const FAR_FORT_QUIPS: &[&str] = &[
    "Can you even SEE us from way over there?!",
    "We're practically in another time zone!",
    "Bring binoculars next time, rookie!",
    "You're gonna need a miracle from that range!",
];

const LONE_SURVIVOR_QUIPS: &[&str] = &[
    "Just me left—you'll NEVER hit me!",
    "Still standing, baby! My boots are glued!",
    "Okay, okay, cookie truce?! ...No? Uh-oh!",
    "Last elf standing! Come and get me!",
];

/// Only from a last survivor who really is perched above the snow.
const LONE_ELEVATED_QUIPS: &[&str] = &[
    "Don't even think about lobbing one up here!",
    "Just me up here—and I'm NOT coming down!",
];

const BOMB_ARMED_QUIPS: &[&str] = &[
    "WAIT—IS THAT AN ORNAMENT BOMB?!",
    "Hey!! No explosives in the cookie zone!",
    "EVERYBODY DUCK, THAT ONE'S SPARKING!",
    "Whoa—easy with the festive ordinance!!",
];

const PANIC_SHOUTS: &[&str] = &[
    "WHOA—INCOMING!!",
    "LOOK OUT BELOW!!",
    "WAIT, I JUST MOPPED THIS PARAPET!!",
    "DUCK!! IT'S HEADED RIGHT FOR US!!",
    "EVERY ELF FOR THEMSELVES!!",
];

/// Incoming-shot shouts gated on what the fort is actually built from.
const GINGERBREAD_PANIC_SHOUTS: &[&str] = &["BRACE THE GINGERBREAD!!"];
/// Only when a gingerbread roof really stands over somebody's head.
const ROOF_PANIC_SHOUTS: &[&str] = &["NOT THE ICING ROOF!!"];
const ICE_PANIC_SHOUTS: &[&str] = &["MIND THE ICE!! IT'LL SHATTER!!"];

const BOMB_PANIC_SHOUTS: &[&str] = &[
    "IT'S GOT A LIT FUSE!! RUN!!",
    "ORNAMENT BOMB!! TAKE COVER!!",
    "WHOA—ABANDON THE BATTLEMENT!!",
];

const ICICLE_PANIC_SHOUTS: &[&str] = &["THAT ONE'S POINTY!! SCATTER!!", "ICICLE!! IT GOES RIGHT THROUGH!!"];

const SPLITTER_PANIC_SHOUTS: &[&str] = &["THERE'S THREE OF THEM NOW?!", "IT'S SPLITTING!! EVERYBODY DOWN!!"];

/// Only when a keg has really been primed.
const KEG_PRIMED_SHOUTS: &[&str] = &[
    "NOT THE POWDER KEG!!",
    "THE KEG'S LIT!! RUN!!",
    "WHO STORES FIREWORKS IN A FORT?!",
];

/// Reactions to a block of that material really breaking (at most one per shot).
const ICE_BREAK_SHOUTS: &[&str] = &["THE ICE!! IT JUST SHATTERED!!", "THERE GOES THE ICE WALL!!"];
const STONE_BREAK_SHOUTS: &[&str] = &["THEY CRACKED THE FRUITCAKE?!", "THAT STONE WAS LOAD-BEARING!!"];
const CANDY_BREAK_SHOUTS: &[&str] = &["SNAPPED THE CANDY BEAM!!", "THAT BEAM HELD UP THE ROOF!!"];
const GINGERBREAD_BREAK_SHOUTS: &[&str] = &["MY GINGERBREAD!! CRUMBS EVERYWHERE!!"];

const WOBBLE_SHOUTS: &[&str] = &[
    "WHOA—MY BOOTS!!",
    "WHOA-OA-OA, STEADY!!",
    "THE FLOOR IS MOVING!!",
    "MY BALANCE!! SOMEBODY GRAB ME!!",
];

const HELMET_POP_YELPS: &[&str] = &[
    "CLANG!! MY LUCKY KETTLE HELMET!!",
    "HEY!! I JUST POLISHED THAT HELMET!!",
    "MY EARS ARE RINGING LIKE JINGLE BELLS!!",
];

const HIT_YELPS: &[&str] = &[
    "WHEEEEE—NORTH POLE DOWN!!",
    "MY COOKIES!!",
    "TELL RUDOLPH I TRIED!!",
    "OOOOF—THAT'S GOING ON THE NAUGHTY LIST!!",
    "MY HAT!! CATCH MY HAT!!",
    "TIMBERRRRR!!",
    "I CAN SEE SANTA'S WORKSHOP FROM HERE!!",
    "WHOA—SOFT LANDING, PLEASE!!",
];

const MARSHMALLOW_TAUNTS: &[&str] = &[
    "BOING!! MARSHMALLOW POWER!!",
    "Return to sender, pal!",
    "Bounced right off the fluff wall! Hahaha!",
];

const MISS_TAUNTS: &[&str] = &[
    "HAHAHA! NOT EVEN A SCRATCH!",
    "Did you even aim that thing?!",
    "Nice snowplow, champ!",
    "Still standing! Neener neener!",
    "Santa's gonna hear about THAT miss!",
    "Zero elves! Better luck next shot!",
];

const OUT_OF_AMMO_TAUNTS: &[&str] = &[
    "VICTORY FOR THE COOKIE GARRISON! HAHA!",
    "Out of snowballs! Better luck next Christmas!",
    "The fort holds! Cocoa's on the house!",
];

/// Manages diegetic 3D-projected elf speech bubbles for Snowball Siege.
#[derive(Clone, Debug)]
pub struct SiegeChatterDirector {
    bubbles: Vec<SpeechBubble>,
    idle_cooldown: f32,
    panic_triggered_this_shot: bool,
    wobble_triggered_this_shot: bool,
    boing_triggered_this_shot: bool,
    hit_bubbles_this_shot: u8,
    keg_triggered_this_shot: bool,
    break_triggered_this_shot: bool,
    last_quip_text: Option<&'static str>,
    /// Bitmask of `BlockMaterial::index()` standing in the current fort.
    materials: u32,
    /// A gingerbread roof currently stands over at least one elf.
    has_roof: bool,
    /// True from launch until the shot resolves: lines are voiced but no bubble is shown, so
    /// nothing covers the action.
    action_mode: bool,
    /// Seconds since the last bubble appeared (global rate limit).
    since_last_bubble: f32,
    rng: Rng,
}

/// Minimum gap between two new bubbles.
const MIN_BUBBLE_GAP: f32 = 0.45;
/// ...and while a collapse is in progress.
const MIN_BUBBLE_GAP_ACTION: f32 = 0.9;

impl SiegeChatterDirector {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xA5A5_5A5A_D1B5_4A32);
        for _ in 0..8 {
            let _ = rng.next_u64();
        }
        Self {
            bubbles: Vec::with_capacity(3),
            idle_cooldown: 1.0,
            panic_triggered_this_shot: false,
            wobble_triggered_this_shot: false,
            boing_triggered_this_shot: false,
            hit_bubbles_this_shot: 0,
            keg_triggered_this_shot: false,
            break_triggered_this_shot: false,
            last_quip_text: None,
            materials: 0,
            has_roof: false,
            action_mode: false,
            since_last_bubble: 10.0,
            rng,
        }
    }

    /// Tell the director what the fort is built from so material lines stay truthful.
    pub fn set_fort_materials(&mut self, materials: &[BlockMaterial]) {
        self.materials = materials
            .iter()
            .fold(0, |m, mat| m | (1u32 << (mat.index() as u32).min(31)));
    }

    /// Whether a gingerbread roof stands over an elf right now (gates the "icing roof" line).
    pub fn set_fort_has_roof(&mut self, has_roof: bool) {
        self.has_roof = has_roof;
    }

    /// No idle heckling for at least this long (taunts and reactions still get through).
    pub fn quiet_for(&mut self, seconds: f32) {
        self.idle_cooldown = self.idle_cooldown.max(seconds);
    }

    /// Take every bubble down now (the player started aiming, a card opened, a retry).
    pub fn hush(&mut self) {
        self.bubbles.clear();
    }

    fn has_material(&self, m: BlockMaterial) -> bool {
        self.materials & (1u32 << (m.index() as u32).min(31)) != 0
    }

    /// While a shot is in the air or rubble is settling no bubble is shown at all: they covered
    /// the very thing the player is watching. Reactions are still voiced (the triggers report a
    /// speaker), at the slower action pace.
    pub fn set_action_mode(&mut self, active: bool) {
        self.action_mode = active;
        if active {
            self.bubbles.clear();
        }
    }

    /// Never more than one bubble: two at once covered the fort and each other.
    fn max_bubbles(&self) -> usize {
        1
    }

    pub fn bubbles(&self) -> &[SpeechBubble] {
        &self.bubbles
    }

    pub fn reset_for_new_shot(&mut self) {
        self.panic_triggered_this_shot = false;
        self.wobble_triggered_this_shot = false;
        self.boing_triggered_this_shot = false;
        self.hit_bubbles_this_shot = 0;
        self.keg_triggered_this_shot = false;
        self.break_triggered_this_shot = false;
        self.idle_cooldown = self.rng.range_f32(1.1, 2.0);
    }

    pub fn clear(&mut self) {
        self.bubbles.clear();
        self.reset_for_new_shot();
        self.last_quip_text = None;
        self.idle_cooldown = 2.4;
    }

    pub fn tick(&mut self, dt: f32) {
        for b in &mut self.bubbles {
            b.ttl -= dt;
        }
        self.bubbles.retain(|b| b.ttl > 0.0);
        self.idle_cooldown = (self.idle_cooldown - dt).max(0.0);
        self.since_last_bubble = (self.since_last_bubble + dt).min(60.0);
    }

    fn pick_index(&mut self, len: usize) -> usize {
        ((self.rng.next_u64() >> 24) as usize) % len.max(1)
    }

    /// Pick from the concatenation of several pools without repeating the previous line.
    fn pick_from_pools(&mut self, pools: &[&'static [&'static str]]) -> &'static str {
        let all: Vec<&'static str> = pools.iter().flat_map(|p| p.iter().copied()).collect();
        self.pick_non_repeating(&all)
    }

    fn pick_non_repeating(&mut self, pool: &[&'static str]) -> &'static str {
        let mut idx = self.pick_index(pool.len());
        if pool.len() > 1 && self.last_quip_text == Some(pool[idx]) {
            idx = (idx + 1) % pool.len();
        }
        let chosen = pool[idx];
        self.last_quip_text = Some(chosen);
        chosen
    }

    /// Periodically emit a cheeky situational heckle from a standing elf while aiming.
    pub fn maybe_idle_quip(
        &mut self,
        elves: &[ElfChatterInfo],
        wind_x: f32,
        fort_distance: f32,
        bomb_armed: bool,
    ) -> Option<usize> {
        if self.idle_cooldown > 0.0 || !self.bubbles.is_empty() {
            return None;
        }
        let standing: Vec<ElfChatterInfo> = elves.iter().copied().filter(|e| !e.knocked).collect();
        if standing.is_empty() {
            return None;
        }

        let chosen = standing[self.pick_index(standing.len())];
        let roll = self.rng.range_f32(0.0, 1.0);

        let (pool, tone) = if standing.len() == 1 {
            if chosen.y >= ELEVATED_Y && roll < 0.5 {
                (LONE_ELEVATED_QUIPS, BubbleTone::Quip)
            } else {
                (LONE_SURVIVOR_QUIPS, BubbleTone::Quip)
            }
        } else if bomb_armed && roll < 0.42 {
            (BOMB_ARMED_QUIPS, BubbleTone::Panic)
        } else if chosen.kind == ElfKind::ArmoredCaptain && chosen.helmet_intact && roll < 0.55 {
            (CAPTAIN_QUIPS, BubbleTone::Captain)
        } else if wind_x < -0.55 && roll < 0.34 {
            (HEADWIND_QUIPS, BubbleTone::Quip)
        } else if wind_x > 0.55 && roll < 0.34 {
            (TAILWIND_QUIPS, BubbleTone::Quip)
        } else if fort_distance > 25.0 && roll < 0.32 {
            (FAR_FORT_QUIPS, BubbleTone::Quip)
        } else {
            (IDLE_QUIPS, BubbleTone::Quip)
        };

        let text = if std::ptr::eq(pool, IDLE_QUIPS) {
            // Mix in boasts about what this fort is really made of.
            let mut pools: Vec<&'static [&'static str]> = vec![IDLE_QUIPS];
            for (mat, lines) in [
                (BlockMaterial::Gingerbread, GINGERBREAD_QUIPS),
                (BlockMaterial::FruitcakeStone, STONE_QUIPS),
                (BlockMaterial::Ice, ICE_QUIPS),
                (BlockMaterial::Marshmallow, MARSHMALLOW_QUIPS),
                (BlockMaterial::OrnamentKeg, KEG_QUIPS),
            ] {
                if self.has_material(mat) {
                    pools.push(lines);
                }
            }
            self.pick_from_pools(&pools)
        } else {
            self.pick_non_repeating(pool)
        };
        if !self.push_bubble(chosen.id, chosen.name, text, tone, 2.2) {
            return None;
        }
        self.idle_cooldown = self.rng.range_f32(5.5, 8.5);
        Some(chosen.id)
    }

    /// Immediate nervous shout when the player equips an Ornament Bomb!
    pub fn trigger_bomb_selected(&mut self, elves: &[ElfChatterInfo]) -> Option<usize> {
        let standing: Vec<ElfChatterInfo> = elves.iter().copied().filter(|e| !e.knocked).collect();
        if standing.is_empty() {
            return None;
        }
        let chosen = standing[self.pick_index(standing.len())];
        let text = self.pick_non_repeating(BOMB_ARMED_QUIPS);
        self.force_bubble(chosen.id, chosen.name, text, BubbleTone::Panic, 1.6);
        self.idle_cooldown = 4.0;
        Some(chosen.id)
    }

    /// Trigger a startled panic shout once per shot as the projectile closes in on the fort!
    pub fn trigger_panic(
        &mut self,
        elves: &[ElfChatterInfo],
        ammo: AmmoKind,
        split: bool,
        proj_x: f32,
    ) -> Option<usize> {
        if self.panic_triggered_this_shot {
            return None;
        }
        let chosen = elves.iter().copied().filter(|e| !e.knocked).min_by(|a, b| {
            (a.x - proj_x)
                .abs()
                .partial_cmp(&(b.x - proj_x).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        self.panic_triggered_this_shot = true;
        // The line matches what is really flying at them and what the fort is really made of.
        let mut pools: Vec<&'static [&'static str]> = Vec::with_capacity(4);
        match ammo {
            AmmoKind::OrnamentBomb => pools.push(BOMB_PANIC_SHOUTS),
            AmmoKind::Icicle => pools.push(ICICLE_PANIC_SHOUTS),
            AmmoKind::Splitter if split => pools.push(SPLITTER_PANIC_SHOUTS),
            _ => {
                pools.push(PANIC_SHOUTS);
                if self.has_material(BlockMaterial::Gingerbread) {
                    pools.push(GINGERBREAD_PANIC_SHOUTS);
                    if self.has_roof {
                        pools.push(ROOF_PANIC_SHOUTS);
                    }
                }
                if self.has_material(BlockMaterial::Ice) {
                    pools.push(ICE_PANIC_SHOUTS);
                }
            }
        }
        let text = self.pick_from_pools(&pools);
        self.force_bubble(chosen.id, chosen.name, text, BubbleTone::Panic, 1.45);
        Some(chosen.id)
    }

    /// A keg's fuse was really lit: the nearest standing elf loses it (once per shot).
    pub fn trigger_keg_primed(&mut self, elves: &[ElfChatterInfo], keg_x: f32) -> Option<usize> {
        if self.keg_triggered_this_shot {
            return None;
        }
        let chosen = elves.iter().copied().filter(|e| !e.knocked).min_by(|a, b| {
            (a.x - keg_x)
                .abs()
                .partial_cmp(&(b.x - keg_x).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        self.keg_triggered_this_shot = true;
        let text = self.pick_non_repeating(KEG_PRIMED_SHOUTS);
        self.force_bubble(chosen.id, chosen.name, text, BubbleTone::Panic, 1.3);
        Some(chosen.id)
    }

    /// A block of `material` really broke: one dismayed reaction per shot, from a standing elf.
    pub fn trigger_block_broken(&mut self, elves: &[ElfChatterInfo], material: BlockMaterial) -> Option<usize> {
        if self.break_triggered_this_shot || self.hit_bubbles_this_shot > 0 {
            return None;
        }
        let pool: &'static [&'static str] = match material {
            BlockMaterial::Ice => ICE_BREAK_SHOUTS,
            BlockMaterial::FruitcakeStone => STONE_BREAK_SHOUTS,
            BlockMaterial::CandyBeam => CANDY_BREAK_SHOUTS,
            BlockMaterial::Gingerbread => GINGERBREAD_BREAK_SHOUTS,
            _ => return None,
        };
        let standing: Vec<ElfChatterInfo> = elves.iter().copied().filter(|e| !e.knocked).collect();
        if standing.is_empty() {
            return None;
        }
        let chosen = standing[self.pick_index(standing.len())];
        let text = self.pick_non_repeating(pool);
        if !self.push_bubble(chosen.id, chosen.name, text, BubbleTone::Panic, 1.5) {
            return None;
        }
        self.break_triggered_this_shot = true;
        Some(chosen.id)
    }

    /// Brief wobble shout when an elf loses balance on a shaking ledge!
    pub fn trigger_wobble_shout(&mut self, elf_id: usize, name: &'static str) -> bool {
        if self.wobble_triggered_this_shot || self.hit_bubbles_this_shot > 0 {
            return false;
        }
        let text = self.pick_non_repeating(WOBBLE_SHOUTS);
        if !self.push_bubble(elf_id, name, text, BubbleTone::Panic, 1.35) {
            return false;
        }
        self.wobble_triggered_this_shot = true;
        true
    }

    /// Comical CLANG yelp when an Armored Captain's kettle helmet pops off!
    pub fn trigger_helmet_popped(&mut self, elf_id: usize, name: &'static str) {
        let text = self.pick_non_repeating(HELMET_POP_YELPS);
        self.force_bubble(elf_id, name, text, BubbleTone::Captain, 1.75);
    }

    /// Trigger up to 2 comical flying yelps during a fort collapse!
    pub fn trigger_hit_yelp(&mut self, elf_id: usize, name: &'static str) {
        if self.hit_bubbles_this_shot >= 2 {
            return;
        }
        let text = self.pick_non_repeating(HIT_YELPS);
        // The first KO of a shot always gets its yelp; a second only if there is room to read it.
        if self.hit_bubbles_this_shot == 0 {
            self.force_bubble(elf_id, name, text, BubbleTone::Hit, 1.85);
        } else if !self.push_bubble(elf_id, name, text, BubbleTone::Hit, 1.85) {
            return;
        }
        self.hit_bubbles_this_shot += 1;
    }

    /// Cheeky boast when a snowball bounces right off a Marshmallow cushion!
    pub fn trigger_marshmallow_boing(&mut self, elves: &[ElfChatterInfo]) -> Option<usize> {
        if self.boing_triggered_this_shot {
            return None;
        }
        let standing: Vec<ElfChatterInfo> = elves.iter().copied().filter(|e| !e.knocked).collect();
        if standing.is_empty() {
            return None;
        }
        let chosen = standing[self.pick_index(standing.len())];
        let text = self.pick_non_repeating(MARSHMALLOW_TAUNTS);
        if !self.push_bubble(chosen.id, chosen.name, text, BubbleTone::Taunt, 1.8) {
            return None;
        }
        self.boing_triggered_this_shot = true;
        Some(chosen.id)
    }

    /// Cheeky taunt when a shot misses every elf or the player runs out of ammo!
    pub fn trigger_miss_taunt(&mut self, elves: &[ElfChatterInfo], out_of_ammo: bool) -> Option<usize> {
        let standing: Vec<ElfChatterInfo> = elves.iter().copied().filter(|e| !e.knocked).collect();
        if standing.is_empty() {
            return None;
        }
        let chosen = standing[self.pick_index(standing.len())];
        let pool = if out_of_ammo { OUT_OF_AMMO_TAUNTS } else { MISS_TAUNTS };
        let text = self.pick_non_repeating(pool);
        self.force_bubble(
            chosen.id,
            chosen.name,
            text,
            BubbleTone::Taunt,
            if out_of_ammo { 2.6 } else { 1.9 },
        );
        self.idle_cooldown = 5.0;
        Some(chosen.id)
    }

    /// Replace whatever is on screen with this line (important beats: panic, KO, taunts).
    fn force_bubble(&mut self, elf_id: usize, speaker: &'static str, text: &'static str, tone: BubbleTone, ttl: f32) {
        self.bubbles.clear();
        self.since_last_bubble = 60.0;
        let _ = self.push_bubble(elf_id, speaker, text, tone, ttl);
    }

    /// Add a line if the rate limit allows it. Returns whether it was spoken (in action mode it
    /// is heard but not shown).
    fn push_bubble(
        &mut self,
        elf_id: usize,
        speaker: &'static str,
        text: &'static str,
        tone: BubbleTone,
        ttl: f32,
    ) -> bool {
        let gap = if self.action_mode {
            MIN_BUBBLE_GAP_ACTION
        } else {
            MIN_BUBBLE_GAP
        };
        if self.since_last_bubble < gap {
            return false;
        }
        self.since_last_bubble = 0.0;
        if self.action_mode {
            return true;
        }
        self.bubbles.retain(|b| b.elf_id != elf_id);
        while self.bubbles.len() >= self.max_bubbles() {
            self.bubbles.remove(0);
        }
        self.bubbles.push(SpeechBubble {
            elf_id,
            speaker,
            text,
            tone,
            ttl,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_elves() -> Vec<ElfChatterInfo> {
        vec![
            ElfChatterInfo {
                id: 0,
                name: "Crumb",
                kind: ElfKind::Scout,
                helmet_intact: false,
                x: 8.0,
                y: 0.0,
                knocked: false,
            },
            ElfChatterInfo {
                id: 1,
                name: "Capt. Pip",
                kind: ElfKind::ArmoredCaptain,
                helmet_intact: true,
                x: 11.0,
                y: 0.0,
                knocked: false,
            },
        ]
    }

    #[test]
    fn bubbles_respect_cap_and_expire_cleanly() {
        let mut dir = SiegeChatterDirector::new(42);
        dir.trigger_hit_yelp(0, "Crumb");
        dir.trigger_hit_yelp(1, "Tinsel"); // too soon after the first: rate limited
        assert_eq!(dir.bubbles().len(), 1);
        dir.tick(0.6);
        dir.trigger_hit_yelp(1, "Tinsel");
        dir.tick(0.6);
        dir.trigger_hit_yelp(2, "Pip"); // capped at 2 per shot
        // Never more than one bubble on screen: the newest replaces the previous one.
        assert_eq!(dir.bubbles().len(), 1);
        assert_eq!(dir.bubbles()[0].elf_id, 1);

        dir.tick(2.2);
        assert!(dir.bubbles().is_empty());
    }

    #[test]
    fn lone_survivor_uses_lone_survivor_quips() {
        let mut dir = SiegeChatterDirector::new(7);
        let elves = vec![ElfChatterInfo {
            id: 3,
            name: "Bramble",
            kind: ElfKind::Scout,
            helmet_intact: false,
            x: 10.0,
            y: 0.0,
            knocked: false,
        }];
        dir.tick(2.0);
        let speaker = dir.maybe_idle_quip(&elves, 0.0, 18.0, false);
        assert_eq!(speaker, Some(3));
        assert!(LONE_SURVIVOR_QUIPS.contains(&dir.bubbles()[0].text));
    }

    #[test]
    fn panic_picks_closest_standing_elf_once_per_shot() {
        let mut dir = SiegeChatterDirector::new(99);
        let elves = sample_elves();
        assert_eq!(dir.trigger_panic(&elves, AmmoKind::OrnamentBomb, false, 10.5), Some(1));
        assert!(BOMB_PANIC_SHOUTS.contains(&dir.bubbles()[0].text));
        assert_eq!(dir.trigger_panic(&elves, AmmoKind::OrnamentBomb, false, 8.0), None);
    }

    #[test]
    fn keg_and_material_lines_only_fire_for_real_kegs_and_materials() {
        // A bomb on a fort with no kegs never mentions a powder keg, whatever the seed.
        for seed in 0..200 {
            let mut dir = SiegeChatterDirector::new(seed);
            dir.set_fort_materials(&[BlockMaterial::FruitcakeStone]);
            let elves = sample_elves();
            dir.trigger_panic(&elves, AmmoKind::OrnamentBomb, false, 9.0);
            let text = dir.bubbles()[0].text;
            assert!(!text.contains("KEG"), "seed {seed}: {text}");

            // A plain snowball at a stone fort never mentions gingerbread, icing or ice.
            dir.reset_for_new_shot();
            dir.trigger_panic(&elves, AmmoKind::Snowball, false, 9.0);
            let text = dir.bubbles()[0].text;
            assert!(
                !text.contains("GINGERBREAD") && !text.contains("ICING") && !text.contains("ICE"),
                "seed {seed}: {text}"
            );

            // Idle boasts likewise.
            let mut idle = SiegeChatterDirector::new(seed);
            idle.set_fort_materials(&[BlockMaterial::FruitcakeStone]);
            let crowd: Vec<ElfChatterInfo> = (0..4)
                .map(|i| ElfChatterInfo {
                    id: i,
                    name: "Scout",
                    kind: ElfKind::Scout,
                    helmet_intact: false,
                    x: 8.0 + i as f32,
                    y: 0.0,
                    knocked: false,
                })
                .collect();
            idle.tick(2.0);
            if idle.maybe_idle_quip(&crowd, 0.0, 18.0, false).is_some() {
                let text = idle.bubbles()[0].text;
                assert!(
                    !GINGERBREAD_QUIPS.contains(&text)
                        && !ICE_QUIPS.contains(&text)
                        && !MARSHMALLOW_QUIPS.contains(&text)
                        && !KEG_QUIPS.contains(&text),
                    "seed {seed}: {text}"
                );
            }
        }

        // The keg line belongs to a real KegPrimed event, once per shot.
        let mut dir = SiegeChatterDirector::new(5);
        let elves = sample_elves();
        assert_eq!(dir.trigger_keg_primed(&elves, 10.9), Some(1));
        assert!(KEG_PRIMED_SHOUTS.contains(&dir.bubbles()[0].text));
        assert_eq!(dir.trigger_keg_primed(&elves, 10.9), None);
    }

    #[test]
    fn action_mode_voices_reactions_without_showing_bubbles() {
        let mut dir = SiegeChatterDirector::new(11);
        let elves = sample_elves();
        dir.trigger_hit_yelp(0, "Crumb");
        assert_eq!(dir.bubbles().len(), 1);
        // The shot is away: whatever was up comes down, and nothing new covers the action.
        dir.set_action_mode(true);
        assert!(dir.bubbles().is_empty());
        dir.tick(1.0);
        dir.trigger_hit_yelp(1, "Capt. Pip");
        dir.trigger_helmet_popped(1, "Capt. Pip");
        assert!(dir.bubbles().is_empty());
        // Reactions are still voiced (a speaker is reported), but rate limited.
        dir.reset_for_new_shot();
        dir.tick(1.0);
        assert!(dir.trigger_block_broken(&elves, BlockMaterial::Ice).is_some());
        assert!(dir.bubbles().is_empty());
        dir.reset_for_new_shot();
        dir.tick(0.5);
        assert_eq!(dir.trigger_block_broken(&elves, BlockMaterial::Ice), None);
        assert!(dir.bubbles().is_empty());
        // Once the shot has resolved the survivors may heckle again.
        dir.set_action_mode(false);
        dir.reset_for_new_shot();
        dir.tick(2.0);
        assert!(dir.trigger_block_broken(&elves, BlockMaterial::Ice).is_some());
        assert_eq!(dir.bubbles().len(), 1);
        assert!(ICE_BREAK_SHOUTS.contains(&dir.bubbles()[0].text));
        assert!(dir.trigger_miss_taunt(&elves, false).is_some());
        assert_eq!(dir.bubbles().len(), 1);
        // Materials with no line stay silent.
        dir.reset_for_new_shot();
        dir.tick(2.0);
        assert_eq!(dir.trigger_block_broken(&elves, BlockMaterial::Marshmallow), None);
    }

    fn crowd(n: usize, y: f32) -> Vec<ElfChatterInfo> {
        (0..n)
            .map(|i| ElfChatterInfo {
                id: i,
                name: "Scout",
                kind: ElfKind::Scout,
                helmet_intact: false,
                x: 8.0 + i as f32,
                y,
                knocked: false,
            })
            .collect()
    }

    #[test]
    fn last_elf_lines_need_exactly_one_standing_and_up_here_needs_height() {
        for seed in 0..300 {
            // Two standing: never a "last elf" line.
            let mut dir = SiegeChatterDirector::new(seed);
            dir.tick(3.0);
            if dir.maybe_idle_quip(&crowd(2, 0.0), 0.0, 18.0, false).is_some() {
                let text = dir.bubbles()[0].text;
                assert!(
                    !LONE_SURVIVOR_QUIPS.contains(&text) && !LONE_ELEVATED_QUIPS.contains(&text),
                    "seed {seed}: {text}"
                );
            }
            // One standing on the snow: a lone line, but never "up here".
            let mut dir = SiegeChatterDirector::new(seed);
            dir.tick(3.0);
            let mut two = crowd(2, 0.0);
            two[0].knocked = true;
            assert_eq!(dir.maybe_idle_quip(&two, 0.0, 18.0, false), Some(1));
            let text = dir.bubbles()[0].text;
            assert!(LONE_SURVIVOR_QUIPS.contains(&text), "seed {seed}: {text}");
            assert!(!text.contains("up here"), "seed {seed}: {text}");
        }
        // Perched on a tower the "up here" lines become available.
        let mut seen_up = false;
        for seed in 0..300 {
            let mut dir = SiegeChatterDirector::new(seed);
            dir.tick(3.0);
            dir.maybe_idle_quip(&crowd(1, 4.0), 0.0, 18.0, false);
            seen_up |= dir.bubbles()[0].text.contains("up here");
        }
        assert!(seen_up);
    }

    #[test]
    fn icing_roof_line_needs_a_roof_and_bubbles_are_short_and_single() {
        let mut roof_seen = false;
        for seed in 0..300 {
            let mut dir = SiegeChatterDirector::new(seed);
            dir.set_fort_materials(&[BlockMaterial::Gingerbread]);
            dir.trigger_panic(&sample_elves(), AmmoKind::Snowball, false, 9.0);
            assert!(!dir.bubbles()[0].text.contains("ROOF"), "seed {seed}");
            let mut with = SiegeChatterDirector::new(seed);
            with.set_fort_materials(&[BlockMaterial::Gingerbread]);
            with.set_fort_has_roof(true);
            with.trigger_panic(&sample_elves(), AmmoKind::Snowball, false, 9.0);
            roof_seen |= with.bubbles()[0].text.contains("ROOF");
            // Every kind of line: one bubble at most, gone within 3 s, and hush() clears at once.
            let mut d = SiegeChatterDirector::new(seed);
            d.tick(3.0);
            d.maybe_idle_quip(&crowd(4, 0.0), 0.0, 18.0, false);
            d.trigger_miss_taunt(&crowd(4, 0.0), false);
            assert_eq!(d.bubbles().len(), 1);
            assert!(d.bubbles()[0].ttl <= 2.0);
            d.hush();
            assert!(d.bubbles().is_empty());
        }
        assert!(roof_seen);
    }

    #[test]
    fn clear_leaves_no_bubble_and_a_quiet_spell() {
        let mut dir = SiegeChatterDirector::new(3);
        dir.trigger_miss_taunt(&crowd(3, 0.0), false);
        assert_eq!(dir.bubbles().len(), 1);
        dir.clear();
        assert!(dir.bubbles().is_empty());
        // Nobody pipes up for the first couple of seconds of the retry.
        dir.tick(1.5);
        assert_eq!(dir.maybe_idle_quip(&crowd(3, 0.0), 0.0, 18.0, false), None);
    }
}
