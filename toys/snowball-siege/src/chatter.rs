use engine::sim::Rng;

use crate::forts::ElfKind;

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
    pub knocked: bool,
}

pub fn voice_pitch_for(elf_id: usize) -> f32 {
    const PITCHES: [f32; 8] = [0.16, 0.40, -0.22, 0.28, 0.04, 0.48, -0.28, 0.34];
    PITCHES[elf_id % PITCHES.len()]
}

const IDLE_QUIPS: &[&str] = &[
    "Is that a catapult or a giant pretzel?",
    "Bet you a candy cane you come up short!",
    "Gingerbread walls—100% Santa-certified!",
    "Nice aim... for a melted snowman!",
    "Careful—my hat's dry-clean only!",
    "Hope you packed extra snowballs!",
    "My cocoa's getting cold waiting for you!",
    "We built this fort to North Pole code!",
    "Try denting the fruitcake stone! Go ahead!",
    "You call THAT a siege engine?!",
    "I've seen faster lobs from a sleepy reindeer!",
    "Pull it back harder, butterfingers!",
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
    "Don't even think about lobbing one up here!",
    "Last elf standing! Come and get me!",
];

const BOMB_ARMED_QUIPS: &[&str] = &[
    "WAIT—IS THAT AN ORNAMENT BOMB?!",
    "Hey!! No explosives in the cookie zone!",
    "EVERYBODY DUCK, THAT ONE'S SPARKING!",
    "Whoa—easy with the festive ordinance!!",
];

const PANIC_SHOUTS: &[&str] = &[
    "WHOA—INCOMING!!",
    "NOT THE ICING ROOF!!",
    "BRACE THE GINGERBREAD!!",
    "LOOK OUT BELOW!!",
    "WAIT, I JUST MOPPED THIS PARAPET!!",
    "DUCK!! IT'S HEADED RIGHT FOR US!!",
    "EVERY ELF FOR THEMSELVES!!",
];

const BOMB_PANIC_SHOUTS: &[&str] = &[
    "IT'S GOT A LIT FUSE!! RUN!!",
    "ORNAMENT BOMB!! TAKE COVER!!",
    "NOT THE POWDER KEG!!",
    "WHOA—ABANDON THE BATTLEMENT!!",
];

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
    last_quip_text: Option<&'static str>,
    rng: Rng,
}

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
            last_quip_text: None,
            rng,
        }
    }

    pub fn bubbles(&self) -> &[SpeechBubble] {
        &self.bubbles
    }

    pub fn reset_for_new_shot(&mut self) {
        self.panic_triggered_this_shot = false;
        self.wobble_triggered_this_shot = false;
        self.boing_triggered_this_shot = false;
        self.hit_bubbles_this_shot = 0;
        self.idle_cooldown = self.rng.range_f32(1.1, 2.0);
    }

    pub fn clear(&mut self) {
        self.bubbles.clear();
        self.reset_for_new_shot();
        self.idle_cooldown = 0.8;
    }

    pub fn tick(&mut self, dt: f32) {
        for b in &mut self.bubbles {
            b.ttl -= dt;
        }
        self.bubbles.retain(|b| b.ttl > 0.0);
        self.idle_cooldown = (self.idle_cooldown - dt).max(0.0);
    }

    fn pick_index(&mut self, len: usize) -> usize {
        ((self.rng.next_u64() >> 24) as usize) % len.max(1)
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

        let (pool, tone) = if standing.len() <= 2 {
            (LONE_SURVIVOR_QUIPS, BubbleTone::Quip)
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

        let text = self.pick_non_repeating(pool);
        self.push_bubble(chosen.id, chosen.name, text, tone, 2.8);
        self.idle_cooldown = self.rng.range_f32(3.4, 5.1);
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
        self.bubbles.clear();
        self.push_bubble(chosen.id, chosen.name, text, BubbleTone::Panic, 2.1);
        self.idle_cooldown = 2.6;
        Some(chosen.id)
    }

    /// Trigger a startled panic shout once per shot as the projectile closes in on the fort!
    pub fn trigger_panic(
        &mut self,
        elves: &[ElfChatterInfo],
        is_bomb: bool,
        proj_x: f32,
    ) -> Option<usize> {
        if self.panic_triggered_this_shot {
            return None;
        }
        let chosen = elves
            .iter()
            .copied()
            .filter(|e| !e.knocked)
            .min_by(|a, b| {
                (a.x - proj_x)
                    .abs()
                    .partial_cmp(&(b.x - proj_x).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })?;
        self.panic_triggered_this_shot = true;
        let pool = if is_bomb {
            BOMB_PANIC_SHOUTS
        } else {
            PANIC_SHOUTS
        };
        let text = self.pick_non_repeating(pool);
        self.bubbles.clear();
        self.push_bubble(chosen.id, chosen.name, text, BubbleTone::Panic, 1.45);
        Some(chosen.id)
    }

    /// Brief wobble shout when an elf loses balance on a shaking ledge!
    pub fn trigger_wobble_shout(&mut self, elf_id: usize, name: &'static str) -> bool {
        if self.wobble_triggered_this_shot || self.hit_bubbles_this_shot > 0 {
            return false;
        }
        self.wobble_triggered_this_shot = true;
        let text = self.pick_non_repeating(WOBBLE_SHOUTS);
        self.push_bubble(elf_id, name, text, BubbleTone::Panic, 1.35);
        true
    }

    /// Comical CLANG yelp when an Armored Captain's kettle helmet pops off!
    pub fn trigger_helmet_popped(&mut self, elf_id: usize, name: &'static str) {
        let text = self.pick_non_repeating(HELMET_POP_YELPS);
        self.push_bubble(elf_id, name, text, BubbleTone::Captain, 1.75);
    }

    /// Trigger up to 2 comical flying yelps during a fort collapse!
    pub fn trigger_hit_yelp(&mut self, elf_id: usize, name: &'static str) {
        if self.hit_bubbles_this_shot >= 2 {
            return;
        }
        self.hit_bubbles_this_shot += 1;
        let text = self.pick_non_repeating(HIT_YELPS);
        self.push_bubble(elf_id, name, text, BubbleTone::Hit, 1.85);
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
        self.boing_triggered_this_shot = true;
        let chosen = standing[self.pick_index(standing.len())];
        let text = self.pick_non_repeating(MARSHMALLOW_TAUNTS);
        self.push_bubble(chosen.id, chosen.name, text, BubbleTone::Taunt, 1.8);
        Some(chosen.id)
    }

    /// Cheeky taunt when a shot misses every elf or the player runs out of ammo!
    pub fn trigger_miss_taunt(
        &mut self,
        elves: &[ElfChatterInfo],
        out_of_ammo: bool,
    ) -> Option<usize> {
        let standing: Vec<ElfChatterInfo> = elves.iter().copied().filter(|e| !e.knocked).collect();
        if standing.is_empty() {
            return None;
        }
        let chosen = standing[self.pick_index(standing.len())];
        let pool = if out_of_ammo {
            OUT_OF_AMMO_TAUNTS
        } else {
            MISS_TAUNTS
        };
        let text = self.pick_non_repeating(pool);
        self.bubbles.clear();
        self.push_bubble(chosen.id, chosen.name, text, BubbleTone::Taunt, 2.9);
        self.idle_cooldown = 3.2;
        Some(chosen.id)
    }

    fn push_bubble(
        &mut self,
        elf_id: usize,
        speaker: &'static str,
        text: &'static str,
        tone: BubbleTone,
        ttl: f32,
    ) {
        self.bubbles.retain(|b| b.elf_id != elf_id);
        if self.bubbles.len() >= 2 {
            self.bubbles.remove(0);
        }
        self.bubbles.push(SpeechBubble {
            elf_id,
            speaker,
            text,
            tone,
            ttl,
        });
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
                knocked: false,
            },
            ElfChatterInfo {
                id: 1,
                name: "Capt. Pip",
                kind: ElfKind::ArmoredCaptain,
                helmet_intact: true,
                x: 11.0,
                knocked: false,
            },
        ]
    }

    #[test]
    fn bubbles_respect_cap_and_expire_cleanly() {
        let mut dir = SiegeChatterDirector::new(42);
        dir.trigger_hit_yelp(0, "Crumb");
        dir.trigger_hit_yelp(1, "Tinsel");
        dir.trigger_hit_yelp(2, "Pip"); // capped at 2 per shot
        assert_eq!(dir.bubbles().len(), 2);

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
        assert_eq!(dir.trigger_panic(&elves, true, 10.5), Some(1));
        assert!(BOMB_PANIC_SHOUTS.contains(&dir.bubbles()[0].text));
        assert_eq!(dir.trigger_panic(&elves, true, 8.0), None);
    }
}
