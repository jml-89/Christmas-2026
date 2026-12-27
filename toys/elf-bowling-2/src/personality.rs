use engine::sim::Rng;

use crate::sim::ElfKind;

#[derive(Clone, Copy, Debug)]
pub struct ElfProfile {
    pub name: &'static str,
    pub voice_pitch: f32,
    pub idle_style: u8,
}

pub const ELF_CAST: [ElfProfile; 16] = [
    ElfProfile {
        name: "Tinsel",
        voice_pitch: 0.15,
        idle_style: 0,
    },
    ElfProfile {
        name: "Pip",
        voice_pitch: 0.42,
        idle_style: 1,
    },
    ElfProfile {
        name: "Bramble",
        voice_pitch: -0.25,
        idle_style: 2,
    },
    ElfProfile {
        name: "Jingle",
        voice_pitch: 0.30,
        idle_style: 0,
    },
    ElfProfile {
        name: "Nutmeg",
        voice_pitch: 0.05,
        idle_style: 1,
    },
    ElfProfile {
        name: "Sprout",
        voice_pitch: 0.50,
        idle_style: 2,
    },
    ElfProfile {
        name: "Crumb",
        voice_pitch: -0.30,
        idle_style: 0,
    },
    ElfProfile {
        name: "Twinkle",
        voice_pitch: 0.35,
        idle_style: 1,
    },
    ElfProfile {
        name: "Biscuit",
        voice_pitch: -0.10,
        idle_style: 2,
    },
    ElfProfile {
        name: "Fizz",
        voice_pitch: 0.48,
        idle_style: 0,
    },
    ElfProfile {
        name: "Sparky",
        voice_pitch: 0.28,
        idle_style: 1,
    },
    ElfProfile {
        name: "Clove",
        voice_pitch: -0.18,
        idle_style: 2,
    },
    ElfProfile {
        name: "Mittens",
        voice_pitch: 0.22,
        idle_style: 0,
    },
    ElfProfile {
        name: "Figgy",
        voice_pitch: -0.22,
        idle_style: 1,
    },
    ElfProfile {
        name: "Gingers",
        voice_pitch: 0.36,
        idle_style: 2,
    },
    ElfProfile {
        name: "Kingpin",
        voice_pitch: -0.42,
        idle_style: 0,
    },
];

pub fn profile_for(elf_id: usize, kind: ElfKind) -> ElfProfile {
    if kind == ElfKind::Colossus {
        return ElfProfile {
            name: "THE COLOSSUS",
            voice_pitch: -0.80,
            idle_style: 0,
        };
    }
    if kind == ElfKind::Kingpin {
        return ElfProfile {
            name: "KINGPIN",
            voice_pitch: -0.45,
            idle_style: 0,
        };
    }
    ELF_CAST[elf_id % (ELF_CAST.len() - 1)]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BubbleTone {
    Quip,
    Panic,
    Hit,
    Taunt,
    Boss,
}

#[derive(Clone, Debug)]
pub struct SpeechBubble {
    pub elf_id: usize,
    pub speaker: &'static str,
    pub text: &'static str,
    pub tone: BubbleTone,
    pub ttl: f32,
}

const REGULAR_QUIPS: &[&str] = &[
    "We unionized since Bowling 1!",
    "Tap mid-roll? Hey, that's cheating!",
    "Bet you a gingerbread you miss!",
    "Our boots are bolted down now!",
    "Hold the line, Workshop Squad!",
    "Santa brought TRICK BALLS?!",
];

const DODGER_QUIPS: &[&str] = &[
    "Can't catch these nimble boots!",
    "Too slow, Santa! Watch me weave!",
    "Try splitting THAT!",
    "Left! Right! Haha, missed me!",
];

const HEAVY_QUIPS: &[&str] = &[
    "Triple-baked fruitcake armor!",
    "Good luck budging THIS baker!",
    "Bring an avalanche—I dare ya!",
    "Built like a brick chimney!",
];

const CRACKER_QUIPS: &[&str] = &[
    "Careful—my backpack's live!",
    "Don't bump me, I'm volatile!",
    "Who packed fireworks in my vest?!",
    "One spark and we ALL fly!",
];

const KINGPIN_QUIPS: &[&str] = &[
    "BOW BEFORE THE KINGPIN!",
    "DOUBLE ARMOR! TRY TO BUDGE ME!",
    "SURVIVE MY SKY GAUNTLET FIRST!",
    "NO BOWLER LEAVES MY CITADEL!",
];

const COLOSSUS_QUIPS: &[&str] = &[
    "I AM THE WHOLE RACK.",
    "FIVE PLATES OF ARMOR. COUNT THEM.",
    "YOUR BALL IS VERY SMALL.",
    "THE UNION SENDS ITS REGARDS.",
];

const PANIC_SHOUTS: &[&str] = &[
    "WHOA—IT CLEARED THE CHASM!!",
    "INCOMING SUPER-BALL!!",
    "SCATTER! SCATTER!!",
    "HOLD THE SEESAW!!",
    "WATCH THE CRACKER ELF!!",
];

const HIT_YELPS: &[&str] = &[
    "WHEEEEE!!",
    "NOT AGAIN!!",
    "MY UNION DUES!!",
    "OOOOF—STRIKE BACK FAILED!",
    "KABOOOOM!!",
];

const KINGPIN_HIT_YELPS: &[&str] = &[
    "MY ROYAL MANTLE!!",
    "MY CROWN!! MY GOLDEN CROWN!!",
    "IMPOSSIBLE!! ROYAL TUMBLE!!",
];

const GUTTER_TAUNTS: &[&str] = &[
    "HAHAHA! FALL OUT!!",
    "WATCH THAT FIRST STEP, SANTA!",
    "Union 1, Santa 0!",
    "Mind the gap, big guy!",
];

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
        let mut rng = Rng::new(seed ^ 0xB7E1_5162_8AED_2A6B);
        for _ in 0..8 {
            let _ = rng.next_u64();
        }
        Self {
            bubbles: Vec::with_capacity(3),
            idle_cooldown: 1.1,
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
        self.idle_cooldown = self.rng.range_f32(1.0, 2.0);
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

    pub fn maybe_idle_quip(&mut self, standing: &[(usize, ElfKind)]) {
        if self.idle_cooldown > 0.0 || standing.is_empty() || !self.bubbles.is_empty() {
            return;
        }
        // Prefer spotlighting Kingpin or special elves first so players immediately notice them!
        let chosen = if let Some(&boss) = standing.iter().find(|(_, k)| k.is_boss()) {
            if self.pick_index(3) != 0 {
                boss
            } else {
                standing[self.pick_index(standing.len())]
            }
        } else {
            standing[self.pick_index(standing.len())]
        };

        let (elf_id, kind) = chosen;
        let (pool, tone) = match kind {
            ElfKind::Kingpin => (KINGPIN_QUIPS, BubbleTone::Boss),
            ElfKind::Colossus => (COLOSSUS_QUIPS, BubbleTone::Boss),
            ElfKind::Dodger => (DODGER_QUIPS, BubbleTone::Quip),
            ElfKind::Heavy => (HEAVY_QUIPS, BubbleTone::Quip),
            ElfKind::Cracker => (CRACKER_QUIPS, BubbleTone::Quip),
            ElfKind::Regular => (REGULAR_QUIPS, BubbleTone::Quip),
        };
        let text = self.pick_non_repeating(pool);
        self.push_bubble(elf_id, kind, text, tone, 2.7);
        self.idle_cooldown = self.rng.range_f32(3.2, 4.8);
    }

    pub fn trigger_panic(&mut self, standing: &[(usize, ElfKind)]) -> Option<(usize, ElfKind)> {
        if self.panic_triggered_this_roll || standing.is_empty() {
            return None;
        }
        self.panic_triggered_this_roll = true;
        let (elf_id, kind) = standing[0];
        let text = self.pick_non_repeating(PANIC_SHOUTS);
        self.bubbles.clear();
        self.push_bubble(elf_id, kind, text, BubbleTone::Panic, 1.35);
        Some((elf_id, kind))
    }

    pub fn trigger_hit_yelp(&mut self, elf_id: usize, kind: ElfKind) {
        if kind.is_boss() {
            let text = self.pick_non_repeating(KINGPIN_HIT_YELPS);
            self.push_bubble(elf_id, kind, text, BubbleTone::Boss, 2.1);
            return;
        }
        if self.hit_bubbles_this_roll >= 2 {
            return;
        }
        self.hit_bubbles_this_roll += 1;
        let text = self.pick_non_repeating(HIT_YELPS);
        self.push_bubble(elf_id, kind, text, BubbleTone::Hit, 1.55);
    }

    pub fn trigger_gutter_taunt(&mut self, standing: &[(usize, ElfKind)]) -> Option<(usize, ElfKind)> {
        if standing.is_empty() {
            return None;
        }
        let (elf_id, kind) = standing[self.pick_index(standing.len())];
        let text = self.pick_non_repeating(GUTTER_TAUNTS);
        self.bubbles.clear();
        self.push_bubble(elf_id, kind, text, BubbleTone::Taunt, 2.5);
        Some((elf_id, kind))
    }

    fn push_bubble(&mut self, elf_id: usize, kind: ElfKind, text: &'static str, tone: BubbleTone, ttl: f32) {
        self.bubbles.retain(|b| b.elf_id != elf_id);
        if self.bubbles.len() >= 2 {
            self.bubbles.remove(0);
        }
        self.bubbles.push(SpeechBubble {
            elf_id,
            speaker: profile_for(elf_id, kind).name,
            text,
            tone,
            ttl,
        });
    }
}
