use engine::sim::Rng;

#[derive(Clone, Copy, Debug)]
pub struct ElfProfile {
    pub name: &'static str,
    /// Visual archetype (`0..5`):
    /// 0 = Pine Toymaker, 1 = Santa Helper, 2 = Frosty Baker, 3 = Jingle Jester, 4 = Reindeer Wrangler.
    pub archetype: u8,
    pub voice_pitch: f32,
    pub idle_style: u8,
}

pub const ELF_CAST: [ElfProfile; 10] = [
    ElfProfile {
        name: "Tinsel",
        archetype: 0,
        voice_pitch: 0.15,
        idle_style: 0,
    },
    ElfProfile {
        name: "Pip",
        archetype: 1,
        voice_pitch: 0.42,
        idle_style: 1,
    },
    ElfProfile {
        name: "Bramble",
        archetype: 3,
        voice_pitch: -0.25,
        idle_style: 2,
    },
    ElfProfile {
        name: "Jingle",
        archetype: 2,
        voice_pitch: 0.30,
        idle_style: 0,
    },
    ElfProfile {
        name: "Nutmeg",
        archetype: 4,
        voice_pitch: 0.05,
        idle_style: 1,
    },
    ElfProfile {
        name: "Sprout",
        archetype: 0,
        voice_pitch: 0.50,
        idle_style: 2,
    },
    ElfProfile {
        name: "Crumb",
        archetype: 1,
        voice_pitch: -0.30,
        idle_style: 0,
    },
    ElfProfile {
        name: "Twinkle",
        archetype: 3,
        voice_pitch: 0.35,
        idle_style: 1,
    },
    ElfProfile {
        name: "Biscuit",
        archetype: 2,
        voice_pitch: -0.10,
        idle_style: 2,
    },
    ElfProfile {
        name: "Fizz",
        archetype: 4,
        voice_pitch: 0.48,
        idle_style: 0,
    },
];

pub fn profile_for(elf_id: usize) -> ElfProfile {
    ELF_CAST[elf_id % ELF_CAST.len()]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BubbleTone {
    Quip,
    Panic,
    Hit,
    Taunt,
}

#[derive(Clone, Debug)]
pub struct SpeechBubble {
    pub elf_id: usize,
    pub speaker: &'static str,
    pub text: &'static str,
    pub tone: BubbleTone,
    pub ttl: f32,
}

const IDLE_QUIPS: &[&str] = &[
    "Is that a ball or a fruitcake?",
    "Bet you a candy cane you gutter it!",
    "My boots are glued to the maple!",
    "Left! No, your OTHER left!",
    "Santa's watching that spin meter...",
    "Easy there, Rudolph!",
    "Careful—my hat's dry-clean only!",
    "Nice form... for a snowman!",
    "Ooh, fancy hook—still gonna miss!",
    "Hope you brought spare cookies!",
];

const LONE_SURVIVOR_QUIPS: &[&str] = &[
    "Just me left—come and get me!",
    "You'll never pick up this spare!",
    "Don't even think about it!",
    "Still standing, baby!",
];

const PANIC_SHOUTS: &[&str] = &[
    "WHOA—INCOMING!!",
    "NOT THE HAT!!",
    "EVERY ELF FOR THEMSELVES!",
    "WAIT, I HAVE GIFTS TO WRAP!",
    "STOP THAT THING!!",
];

const HIT_YELPS: &[&str] = &[
    "WHEEEEE!!",
    "MY COOKIES!!",
    "TELL RUDOLPH I TRIED!",
    "OOOOF—NORTH POLE DOWN!",
    "MY HAT!!",
];

const GUTTER_TAUNTS: &[&str] = &[
    "HAHAHA! GUTTER BALL!",
    "Nice snowplow, champ!",
    "Better luck next Christmas!",
    "We're still standing! Neener!",
    "Did you even aim?!",
];

/// Manages diegetic 3D-projected elf speech bubbles with natural pacing and zero clutter.
#[derive(Clone, Debug)]
pub struct ChatterDirector {
    bubbles: Vec<SpeechBubble>,
    idle_cooldown: f32,
    panic_triggered_this_roll: bool,
    hit_bubbles_this_roll: u8,
    last_quip_text: Option<&'static str>,
    rng: Rng,
}

impl ChatterDirector {
    pub fn new(seed: u64) -> Self {
        // Warm up RNG state thoroughly so small seeds produce rich immediate variety
        let mut rng = Rng::new(seed ^ 0xA5A5_5A5A_D1B5_4A32);
        for _ in 0..8 {
            let _ = rng.next_u64();
        }
        Self {
            bubbles: Vec::with_capacity(3),
            idle_cooldown: 1.4,
            panic_triggered_this_roll: false,
            hit_bubbles_this_roll: 0,
            last_quip_text: None,
            rng,
        }
    }

    pub fn bubbles(&self) -> &[SpeechBubble] {
        &self.bubbles
    }

    pub fn reset_for_new_roll(&mut self) {
        self.panic_triggered_this_roll = false;
        self.hit_bubbles_this_roll = 0;
        self.idle_cooldown = self.rng.range_f32(1.2, 2.2);
    }

    pub fn clear(&mut self) {
        self.bubbles.clear();
        self.reset_for_new_roll();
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

    /// Periodically emit a cheeky heckle from a random standing elf while aiming.
    pub fn maybe_idle_quip(&mut self, standing_ids: &[usize]) {
        if self.idle_cooldown > 0.0 || standing_ids.is_empty() || !self.bubbles.is_empty() {
            return;
        }
        let elf_id = standing_ids[self.pick_index(standing_ids.len())];
        let pool = if standing_ids.len() <= 3 {
            LONE_SURVIVOR_QUIPS
        } else {
            IDLE_QUIPS
        };
        let text = self.pick_non_repeating(pool);
        self.push_bubble(elf_id, text, BubbleTone::Quip, 2.7);
        self.idle_cooldown = self.rng.range_f32(3.6, 5.4);
    }

    /// Trigger a startled panic shout once per roll as the ball closes in on the rack.
    pub fn trigger_panic(&mut self, standing_ids: &[usize]) -> Option<usize> {
        if self.panic_triggered_this_roll || standing_ids.is_empty() {
            return None;
        }
        self.panic_triggered_this_roll = true;
        let elf_id = standing_ids[0];
        let text = self.pick_non_repeating(PANIC_SHOUTS);
        self.bubbles.clear();
        self.push_bubble(elf_id, text, BubbleTone::Panic, 1.35);
        Some(elf_id)
    }

    /// Trigger up to 2 comical flying yelps during a pin scatter.
    pub fn trigger_hit_yelp(&mut self, elf_id: usize) {
        if self.hit_bubbles_this_roll >= 2 {
            return;
        }
        self.hit_bubbles_this_roll += 1;
        let text = self.pick_non_repeating(HIT_YELPS);
        self.push_bubble(elf_id, text, BubbleTone::Hit, 1.65);
    }

    /// Trigger a cheeky gutter-ball taunt from a standing elf.
    pub fn trigger_gutter_taunt(&mut self, standing_ids: &[usize]) -> Option<usize> {
        if standing_ids.is_empty() {
            return None;
        }
        let elf_id = standing_ids[self.pick_index(standing_ids.len())];
        let text = self.pick_non_repeating(GUTTER_TAUNTS);
        self.bubbles.clear();
        self.push_bubble(elf_id, text, BubbleTone::Taunt, 2.8);
        Some(elf_id)
    }

    fn push_bubble(&mut self, elf_id: usize, text: &'static str, tone: BubbleTone, ttl: f32) {
        self.bubbles.retain(|b| b.elf_id != elf_id);
        if self.bubbles.len() >= 2 {
            self.bubbles.remove(0);
        }
        self.bubbles.push(SpeechBubble {
            elf_id,
            speaker: profile_for(elf_id).name,
            text,
            tone,
            ttl,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubbles_respect_cap_and_expire_cleanly() {
        let mut dir = ChatterDirector::new(42);
        dir.trigger_hit_yelp(0);
        dir.trigger_hit_yelp(1);
        dir.trigger_hit_yelp(2); // capped at 2 per roll
        assert_eq!(dir.bubbles().len(), 2);

        dir.tick(2.0);
        assert!(dir.bubbles().is_empty());
    }

    #[test]
    fn lone_survivor_uses_spare_taunts() {
        let mut dir = ChatterDirector::new(7);
        dir.tick(3.0);
        dir.maybe_idle_quip(&[9]);
        assert_eq!(dir.bubbles().len(), 1);
        assert_eq!(dir.bubbles()[0].elf_id, 9);
        assert!(LONE_SURVIVOR_QUIPS.contains(&dir.bubbles()[0].text));
    }
}
