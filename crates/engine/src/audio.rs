use web_sys::{AudioBuffer, AudioContext, BiquadFilterNode, BiquadFilterType, GainNode, OscillatorType};

#[derive(Clone, Copy, Debug)]
pub enum FanfareKind {
    Strike,
    Spare,
    Gutter,
    GameOver,
}

/// Zero-asset procedural Web Audio synthesizer for arcade tones, rolling wood rumble,
/// wooden pin clacks, pitched elf yelps, and holiday fanfares.
pub struct SynthAudio {
    ctx: Option<AudioContext>,
    noise_buf: Option<AudioBuffer>,
    roll_gain: Option<GainNode>,
    roll_filter: Option<BiquadFilterNode>,
    muted: bool,
    last_hit_time: f64,
    last_yelp_time: f64,
}

impl SynthAudio {
    pub fn new() -> Self {
        Self {
            ctx: None,
            noise_buf: None,
            roll_gain: None,
            roll_filter: None,
            muted: false,
            last_hit_time: -1.0,
            last_yelp_time: -1.0,
        }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        if self.muted {
            self.set_roll_rumble(0.0, false);
        }
        self.muted
    }

    /// Lazily create & resume the Web Audio context on first user gesture.
    pub fn unlock(&mut self) {
        if self.ctx.is_none() {
            if let Ok(ctx) = AudioContext::new() {
                self.noise_buf = create_noise_buffer(&ctx);
                if let Some((gain, filter)) = create_roll_loop(&ctx, self.noise_buf.as_ref()) {
                    self.roll_gain = Some(gain);
                    self.roll_filter = Some(filter);
                }
                self.ctx = Some(ctx);
            }
        }
        if let Some(ctx) = &self.ctx {
            let _ = ctx.resume();
        }
    }

    /// Rising crisp arcade click when locking Position (0), Aim (1), Spin (2), and Power/Launch (3).
    pub fn play_meter_lock(&mut self, stage: u8) {
        if self.muted {
            return;
        }
        self.unlock();
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();

        match stage {
            0 => play_tone(ctx, OscillatorType::Triangle, 440.0, 520.0, now, 0.08, 0.14),
            1 => play_tone(ctx, OscillatorType::Triangle, 554.37, 622.0, now, 0.08, 0.15),
            2 => play_tone(ctx, OscillatorType::Triangle, 659.25, 740.0, now, 0.09, 0.16),
            _ => {
                // Launch whoosh + bright confirmation chord
                play_tone(ctx, OscillatorType::Triangle, 523.25, 880.0, now, 0.14, 0.16);
                play_tone(ctx, OscillatorType::Sine, 783.99, 1046.5, now + 0.03, 0.14, 0.12);
            }
        }
    }

    /// Weighty low maple-wood thump when a lofted bowling ball touches down on the lane.
    pub fn play_wood_thump(&mut self, intensity: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let amp = (0.12 + intensity.clamp(0.0, 1.0) * 0.22).min(0.32);
        play_tone(ctx, OscillatorType::Sine, 118.0, 46.0, now, 0.11, amp);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 260.0, 1.4, now, 0.06, amp * 0.55);
        }
    }

    /// Continuous low-pass filtered wood rumble while the bowling ball rolls down the lane.
    pub fn set_roll_rumble(&mut self, speed_norm: f32, active: bool) {
        let Some(ctx) = &self.ctx else { return };
        let (Some(gain), Some(filter)) = (&self.roll_gain, &self.roll_filter) else {
            return;
        };
        let now = ctx.current_time();
        let target_gain = if active && !self.muted {
            (speed_norm.clamp(0.0, 1.0) * 0.16).max(0.015)
        } else {
            0.0
        };
        let target_freq = 110.0 + speed_norm.clamp(0.0, 1.0) * 190.0;
        let _ = gain.gain().set_target_at_time(target_gain, now, 0.04);
        let _ = filter.frequency().set_target_at_time(target_freq, now, 0.05);
    }

    /// Crisp wooden pin-clack + occasional cartoon elf yelp on heavy impacts.
    pub fn play_pin_hit(&mut self, intensity: f32, pitch_jitter: f32, with_yelp: bool) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if now - self.last_hit_time < 0.028 {
            return;
        }
        self.last_hit_time = now;

        let amp = (0.08 + intensity.clamp(0.0, 1.0) * 0.24).min(0.32);

        // Resonant wooden clack: short bandpass noise burst + woody sine knock
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 1150.0 + pitch_jitter * 380.0, 2.8, now, 0.075, amp);
        }
        play_tone(
            ctx,
            OscillatorType::Triangle,
            240.0 + pitch_jitter * 90.0,
            120.0,
            now,
            0.065,
            amp * 0.75,
        );

        // Cheeky pitched elf yelp ("wheee!" / "eek!") on ball-elf impacts, lightly throttled
        if with_yelp && intensity > 0.24 && (now - self.last_yelp_time) > 0.11 {
            self.last_yelp_time = now;
            let base = 660.0 + pitch_jitter.abs() * 380.0;
            play_tone(ctx, OscillatorType::Sine, base, base * 1.52, now + 0.01, 0.13, 0.11);
            play_tone(
                ctx,
                OscillatorType::Triangle,
                base * 1.52,
                base * 0.90,
                now + 0.13,
                0.11,
                0.08,
            );
        }
    }

    /// Playful high-pitched elf giggle when heckling a gutter ball.
    pub fn play_elf_giggle(&mut self, pitch_offset: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let base = 740.0 + pitch_offset * 180.0;
        for i in 0..3 {
            let t = now + (i as f64) * 0.095;
            let f = base * (1.0 + (i as f32) * 0.11);
            play_tone(ctx, OscillatorType::Triangle, f, f * 1.24, t, 0.075, 0.075);
        }
    }

    /// Brief startled elf squeak as the ball closes in on the rack.
    pub fn play_elf_panic(&mut self, pitch_offset: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if now - self.last_yelp_time < 0.25 {
            return;
        }
        self.last_yelp_time = now;
        let base = 580.0 + pitch_offset * 160.0;
        play_tone(ctx, OscillatorType::Sine, base, base * 1.62, now, 0.11, 0.07);
    }

    /// Bouncy arcade pinball BOING-DING when the bowling ball ricochets off a bumper or gift blocker.
    pub fn play_bumper_boing(&mut self, intensity: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let amp = (0.12 + intensity.clamp(0.0, 1.0) * 0.14).min(0.26);
        play_tone(ctx, OscillatorType::Triangle, 280.0, 620.0, now, 0.13, amp);
        play_tone(ctx, OscillatorType::Sine, 880.0, 1320.0, now + 0.02, 0.14, amp * 0.65);
    }

    /// Crisp upward icy shimmer whoosh when rolling over a turbo boost strip.
    pub fn play_boost_whoosh(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Triangle, 380.0, 1260.0, now, 0.20, 0.15);
        play_tone(ctx, OscillatorType::Sine, 760.0, 1760.0, now + 0.03, 0.18, 0.09);
    }

    /// Playful ascending arcade jump whoosh when the bowling ball launches airborne off a candy ramp!
    pub fn play_ramp_launch(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Sine, 290.0, 1080.0, now, 0.24, 0.17);
        play_tone(ctx, OscillatorType::Triangle, 440.0, 1320.0, now + 0.02, 0.20, 0.11);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 1800.0, 1.8, now, 0.16, 0.07);
        }
    }

    /// Woody elastic TWANG-WHOOSH when firing the Snowball Siege catapult.
    pub fn play_catapult_launch(&mut self) {
        if self.muted {
            return;
        }
        self.unlock();
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Triangle, 145.0, 390.0, now, 0.17, 0.20);
        play_tone(ctx, OscillatorType::Sine, 210.0, 95.0, now + 0.04, 0.14, 0.12);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 920.0, 1.6, now + 0.02, 0.18, 0.11);
        }
    }

    /// Crisp gingerbread cookie crunch or crystalline ice shatter on fort block impacts.
    pub fn play_block_crack(&mut self, intensity: f32, icy: bool) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if now - self.last_hit_time < 0.032 {
            return;
        }
        self.last_hit_time = now;
        let amp = (0.09 + intensity.clamp(0.0, 1.0) * 0.20).min(0.28);
        if icy {
            play_tone(ctx, OscillatorType::Sine, 1520.0, 2240.0, now, 0.09, amp * 0.65);
            play_tone(
                ctx,
                OscillatorType::Triangle,
                1180.0,
                680.0,
                now + 0.02,
                0.10,
                amp * 0.55,
            );
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 3400.0, 3.2, now, 0.11, amp * 0.75);
            }
        } else {
            play_tone(ctx, OscillatorType::Triangle, 195.0, 72.0, now, 0.09, amp * 0.85);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 780.0, 1.9, now, 0.085, amp * 0.85);
            }
        }
    }

    /// Punchy festive KABOOM when an Ornament Bomb or Ornament Keg detonates!
    pub fn play_explosion(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Sine, 140.0, 34.0, now, 0.34, 0.30);
        play_tone(ctx, OscillatorType::Sawtooth, 110.0, 42.0, now, 0.24, 0.14);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 420.0, 0.9, now, 0.32, 0.28);
            play_noise_burst(ctx, buf, 3200.0, 3.5, now + 0.03, 0.22, 0.10);
        }
    }

    /// Festive holiday chimes for Strikes/Spares, goofy sad slide for Gutter Balls.
    /// Slide-whistle "bloop" with a sleigh-bell tick as a gift tumbles out of Santa's sleigh.
    pub fn play_gift_drop(&mut self) {
        if self.muted {
            return;
        }
        self.unlock();
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Sine, 980.0, 430.0, now, 0.20, 0.11);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 6200.0, 6.0, now, 0.07, 0.05);
        }
    }

    /// Chimney delivery chime that climbs a major scale with the combo streak;
    /// `sparkle` adds a shimmering bell tail for clean swishes and trick shots.
    pub fn play_chimney_chime(&mut self, streak: u32, sparkle: bool) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        const SCALE: [f32; 8] = [0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 11.0, 12.0];
        let semis = SCALE[(streak.min(7)) as usize];
        let f = 523.25 * 2.0_f32.powf(semis / 12.0);
        // Hollow flue "foomp" then the bell
        play_tone(ctx, OscillatorType::Sine, 190.0, 80.0, now, 0.12, 0.16);
        play_tone(ctx, OscillatorType::Triangle, f, f, now + 0.05, 0.32, 0.16);
        play_tone(ctx, OscillatorType::Sine, f * 1.5, f * 1.5, now + 0.11, 0.30, 0.10);
        if sparkle {
            play_tone(ctx, OscillatorType::Sine, f * 2.0, f * 2.0, now + 0.17, 0.34, 0.08);
            play_tone(ctx, OscillatorType::Sine, f * 3.0, f * 3.0, now + 0.23, 0.30, 0.05);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 5800.0, 5.0, now + 0.08, 0.24, 0.07);
            }
        }
    }

    /// Soft muffled plop of a gift landing in deep snow.
    pub fn play_snow_plop(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Sine, 170.0, 62.0, now, 0.14, 0.16);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 420.0, 0.9, now, 0.13, 0.12);
        }
    }

    /// Dense granite "clack" of two curling stones (or a stone and a snowman) colliding.
    pub fn play_stone_clack(&mut self, intensity: f32, soft: bool) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if now - self.last_hit_time < 0.03 {
            return;
        }
        self.last_hit_time = now;
        let k = intensity.clamp(0.0, 1.0);
        let amp = 0.08 + k * 0.22;
        if soft {
            play_tone(ctx, OscillatorType::Sine, 210.0, 70.0, now, 0.12, amp);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 520.0, 0.9, now, 0.12, amp * 0.7);
            }
        } else {
            play_tone(ctx, OscillatorType::Triangle, 880.0 + k * 240.0, 420.0, now, 0.07, amp);
            play_tone(ctx, OscillatorType::Sine, 196.0, 110.0, now, 0.10, amp * 0.8);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 2600.0, 2.2, now, 0.045, amp * 0.6);
            }
        }
    }

    /// One brisk broom stroke; `stroke` alternates the pitch for a back-and-forth scrub.
    pub fn play_sweep_scrub(&mut self, stroke: u32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let Some(buf) = &self.noise_buf else { return };
        let now = ctx.current_time();
        let freq = if stroke % 2 == 0 { 3400.0 } else { 2500.0 };
        play_noise_burst(ctx, buf, freq, 1.6, now, 0.09, 0.09);
    }

    /// Nasal two-note penguin honk; `pitch_offset` is in semitones.
    pub fn play_penguin_squawk(&mut self, pitch_offset: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if now - self.last_yelp_time < 0.12 {
            return;
        }
        self.last_yelp_time = now;
        let f = 430.0 * 2.0_f32.powf(pitch_offset / 12.0);
        play_tone(ctx, OscillatorType::Sawtooth, f, f * 1.5, now, 0.09, 0.06);
        play_tone(ctx, OscillatorType::Square, f * 1.45, f * 0.9, now + 0.09, 0.14, 0.045);
    }

    /// Distinct festive two-note turn handoff chime for hot-seat multiplayer (Red vs Blue),
    /// with an extra bright bell sparkle when it's the final Hammer stone of an end.
    pub fn play_turn_handoff(&mut self, is_blue: bool, is_hammer: bool) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let (f0, f1) = if is_blue {
            (587.33_f32, 880.0_f32) // Cool D5 -> A5
        } else {
            (523.25_f32, 783.99_f32) // Warm C5 -> G5
        };
        play_tone(ctx, OscillatorType::Triangle, f0, f0, now, 0.16, 0.12);
        play_tone(ctx, OscillatorType::Triangle, f1, f1, now + 0.075, 0.24, 0.14);
        play_tone(ctx, OscillatorType::Sine, f1 * 2.0, f1 * 2.0, now + 0.075, 0.20, 0.05);
        if is_hammer {
            let f2 = f1 * 1.5;
            play_tone(ctx, OscillatorType::Sine, f2, f2, now + 0.16, 0.30, 0.10);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 5600.0, 5.2, now + 0.14, 0.18, 0.06);
            }
        }
    }

    /// Crisp metallic hook unlatch + light rope zip when releasing cargo from the candy-cane crane.
    pub fn play_crane_release(&mut self) {
        if self.muted {
            return;
        }
        self.unlock();
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        play_tone(ctx, OscillatorType::Triangle, 760.0, 420.0, now, 0.09, 0.11);
        play_tone(ctx, OscillatorType::Sine, 1240.0, 920.0, now, 0.05, 0.07);
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 3200.0, 3.0, now + 0.01, 0.08, 0.05);
        }
    }

    /// Satisfying cargo thud scaled by mass (`heavy` fruitcakes thump deep; `bouncy` snowmen boing),
    /// plus a climbing festive glockenspiel chime on Dead Center drops and Clutch Saves.
    pub fn play_stack_land(&mut self, mass_norm: f32, perfect: bool, clutch: bool, bouncy: bool, streak: u32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let m = mass_norm.clamp(0.0, 1.0);
        let base_freq = 165.0 - m * 88.0;
        let amp = 0.14 + m * 0.16;

        // Weighty landing thump
        play_tone(
            ctx,
            OscillatorType::Sine,
            base_freq,
            38.0,
            now,
            0.15 + m as f64 * 0.08,
            amp,
        );
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 420.0 - m * 180.0, 1.3, now, 0.09, amp * 0.55);
        }
        if bouncy {
            play_tone(ctx, OscillatorType::Triangle, 230.0, 460.0, now + 0.02, 0.14, 0.11);
        }

        // Climbing holiday chime on Dead Center or Clutch Save
        if perfect || clutch {
            const SCALE: [f32; 8] = [0.0, 2.0, 4.0, 7.0, 9.0, 12.0, 14.0, 16.0];
            let idx = (streak.saturating_sub(1).min(7)) as usize;
            let f = 587.33 * 2.0_f32.powf(SCALE[idx] / 12.0);
            play_tone(ctx, OscillatorType::Triangle, f, f, now + 0.03, 0.28, 0.14);
            play_tone(ctx, OscillatorType::Sine, f * 1.5, f * 1.5, now + 0.08, 0.26, 0.09);
            if clutch {
                play_tone(ctx, OscillatorType::Sine, f * 2.0, f * 2.0, now + 0.13, 0.32, 0.10);
            }
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 5900.0, 5.2, now + 0.04, 0.18, 0.06);
            }
        }
    }

    /// Subtle wooden sleigh creak when the stack leans dangerously close to tipping.
    pub fn play_creak_warning(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if now - self.last_yelp_time < 0.65 {
            return;
        }
        self.last_yelp_time = now;
        play_tone(ctx, OscillatorType::Sawtooth, 145.0, 182.0, now, 0.16, 0.045);
        play_tone(ctx, OscillatorType::Triangle, 290.0, 210.0, now + 0.06, 0.14, 0.04);
    }

    /// Swirling Arctic wind gust whoosh.
    pub fn play_wind_gust(&mut self, strength: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let Some(buf) = &self.noise_buf else { return };
        let now = ctx.current_time();
        let s = strength.clamp(0.2, 1.0);
        play_noise_burst(ctx, buf, 780.0 + s * 620.0, 1.8, now, 0.45, 0.05 + s * 0.06);
        play_tone(
            ctx,
            OscillatorType::Sine,
            280.0 + s * 140.0,
            420.0 + s * 160.0,
            now,
            0.40,
            0.03 * s,
        );
    }

    /// Dramatic slow-motion timber crash + sleigh-bell tumble when the overloaded stack collapses!
    pub fn play_avalanche(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        // Low dramatic drop + timber groan
        play_tone(ctx, OscillatorType::Sine, 150.0, 34.0, now, 0.55, 0.28);
        play_tone(ctx, OscillatorType::Sawtooth, 118.0, 48.0, now + 0.04, 0.42, 0.10);
        // Cascading wooden box clatters + jingle scatter
        for i in 0..4 {
            let t = now + 0.08 + (i as f64) * 0.14;
            let f = 260.0 - (i as f32) * 32.0;
            play_tone(ctx, OscillatorType::Triangle, f, f * 0.55, t, 0.13, 0.13);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 900.0 + (i as f32) * 520.0, 2.2, t, 0.14, 0.10);
            }
        }
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 5400.0, 4.5, now + 0.05, 0.38, 0.09);
        }
    }

    /// Felt-boot tiptoe on carpet; a scurrying step lands harder (Not a Creature Was Stirring).
    pub fn play_tiptoe(&mut self, scurry: bool, alt: bool) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let base = if alt { 168.0 } else { 150.0 };
        let amp = if scurry { 0.085 } else { 0.045 };
        play_tone(ctx, OscillatorType::Sine, base, base * 0.6, now, 0.06, amp);
        if scurry {
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 420.0, 1.2, now, 0.05, 0.04);
            }
        }
    }

    /// A sharp little held breath as Santa freezes mid-step.
    pub fn play_breath_hold(&mut self) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(ctx, buf, 1500.0, 1.6, now, 0.07, 0.05);
        }
        play_tone(ctx, OscillatorType::Sine, 330.0, 392.0, now, 0.05, 0.05);
    }

    /// Sleigh bells on the sack shaking after a hard stop: louder = more bells, longer shimmer.
    pub fn play_bell_jingle(&mut self, loudness: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        let loud = loudness.clamp(0.0, 1.0);
        let shakes = 2 + (loud * 4.0) as usize;
        for i in 0..shakes {
            let t = now + (i as f64) * 0.055;
            let freq = [2637.0_f32, 3136.0, 2349.0, 3520.0, 2794.0, 3322.0][i % 6];
            let amp = (0.05 + 0.07 * loud) * (1.0 - i as f32 / (shakes as f32 + 2.0));
            play_tone(ctx, OscillatorType::Triangle, freq, freq * 0.985, t, 0.12, amp);
            if let Some(buf) = &self.noise_buf {
                play_noise_burst(ctx, buf, 6800.0, 6.0, t, 0.07, amp * 0.7);
            }
        }
    }

    /// A sleepy creature stirring: 0 = dog's low "mrrf?", 1 = cat's rising "prrp?".
    pub fn play_creature_stir(&mut self, creature: u8) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        match creature {
            0 => {
                play_tone(ctx, OscillatorType::Triangle, 196.0, 262.0, now, 0.16, 0.10);
                play_tone(ctx, OscillatorType::Sine, 98.0, 131.0, now, 0.16, 0.08);
            }
            _ => {
                play_tone(ctx, OscillatorType::Sine, 620.0, 980.0, now, 0.12, 0.08);
                play_tone(ctx, OscillatorType::Triangle, 1240.0, 1860.0, now + 0.01, 0.10, 0.03);
            }
        }
    }

    /// Caught! 0 = two barks, 1 = an outraged yowl, 2 = a delighted gasp from the landing.
    pub fn play_creature_alarm(&mut self, creature: u8) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();
        match creature {
            0 => {
                for i in 0..2 {
                    let t = now + (i as f64) * 0.19;
                    play_tone(ctx, OscillatorType::Sawtooth, 330.0, 150.0, t, 0.13, 0.13);
                    play_tone(ctx, OscillatorType::Square, 165.0, 82.0, t, 0.12, 0.06);
                    if let Some(buf) = &self.noise_buf {
                        play_noise_burst(ctx, buf, 700.0, 1.0, t, 0.09, 0.12);
                    }
                }
            }
            1 => {
                play_tone(ctx, OscillatorType::Sawtooth, 560.0, 1180.0, now, 0.16, 0.07);
                play_tone(ctx, OscillatorType::Sawtooth, 1180.0, 520.0, now + 0.15, 0.34, 0.08);
                if let Some(buf) = &self.noise_buf {
                    play_noise_burst(ctx, buf, 4200.0, 2.0, now + 0.1, 0.3, 0.05);
                }
            }
            _ => {
                play_tone(ctx, OscillatorType::Triangle, 523.25, 1046.5, now, 0.2, 0.12);
                play_tone(ctx, OscillatorType::Triangle, 783.99, 1318.5, now + 0.22, 0.26, 0.12);
                play_tone(ctx, OscillatorType::Sine, 1568.0, 2093.0, now + 0.24, 0.2, 0.05);
            }
        }
    }

    /// Generic building block for toy-specific sound effects: one enveloped tone sliding from
    /// `start_freq` to `end_freq`, starting `delay` seconds from now.
    /// `wave`: 0 sine, 1 triangle, 2 sawtooth, 3 square.
    pub fn play_note(&mut self, wave: u8, start_freq: f32, end_freq: f32, delay: f64, duration: f64, gain: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let osc = match wave {
            0 => OscillatorType::Sine,
            1 => OscillatorType::Triangle,
            2 => OscillatorType::Sawtooth,
            _ => OscillatorType::Square,
        };
        play_tone(
            ctx,
            osc,
            start_freq,
            end_freq,
            ctx.current_time() + delay.max(0.0),
            duration,
            gain,
        );
    }

    /// Generic building block: one band-passed noise burst, starting `delay` seconds from now.
    pub fn play_noise(&mut self, center_freq: f32, q: f32, delay: f64, duration: f64, gain: f32) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        if let Some(buf) = &self.noise_buf {
            play_noise_burst(
                ctx,
                buf,
                center_freq,
                q,
                ctx.current_time() + delay.max(0.0),
                duration,
                gain,
            );
        }
    }

    pub fn play_fanfare(&mut self, kind: FanfareKind) {
        if self.muted {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        let now = ctx.current_time();

        match kind {
            FanfareKind::Strike => {
                // Sparkling sleigh-bell major9 fanfare
                let notes = [523.25_f32, 659.25, 783.99, 1046.5, 1174.66, 1318.5];
                for (i, &freq) in notes.iter().enumerate() {
                    let t = now + (i as f64) * 0.065;
                    play_tone(ctx, OscillatorType::Triangle, freq, freq, t, 0.28, 0.15);
                    play_tone(ctx, OscillatorType::Sine, freq * 2.0, freq * 2.0, t, 0.18, 0.06);
                }
                // High shimmer bell jingle
                if let Some(buf) = &self.noise_buf {
                    play_noise_burst(ctx, buf, 5400.0, 5.0, now + 0.05, 0.22, 0.09);
                }
            }
            FanfareKind::Spare => {
                let notes = [523.25_f32, 659.25, 783.99, 1046.5];
                for (i, &freq) in notes.iter().enumerate() {
                    let t = now + (i as f64) * 0.075;
                    play_tone(ctx, OscillatorType::Triangle, freq, freq, t, 0.22, 0.13);
                }
            }
            FanfareKind::Gutter => {
                // Goofy descending wah-wah
                play_tone(ctx, OscillatorType::Sawtooth, 311.13, 293.66, now, 0.20, 0.075);
                play_tone(ctx, OscillatorType::Sawtooth, 277.18, 220.0, now + 0.21, 0.36, 0.075);
            }
            FanfareKind::GameOver => {
                let notes = [523.25_f32, 659.25, 783.99, 659.25, 1046.5];
                for (i, &freq) in notes.iter().enumerate() {
                    let t = now + (i as f64) * 0.10;
                    play_tone(ctx, OscillatorType::Triangle, freq, freq, t, 0.32, 0.14);
                }
            }
        }
    }
}

impl Default for SynthAudio {
    fn default() -> Self {
        Self::new()
    }
}

fn play_tone(
    ctx: &AudioContext,
    osc_type: OscillatorType,
    start_freq: f32,
    end_freq: f32,
    start_time: f64,
    duration: f64,
    peak_gain: f32,
) {
    let Ok(osc) = ctx.create_oscillator() else { return };
    let Ok(gain) = ctx.create_gain() else { return };
    osc.set_type(osc_type);
    let _ = osc.frequency().set_value_at_time(start_freq, start_time);
    if (end_freq - start_freq).abs() > 0.1 {
        let _ = osc
            .frequency()
            .exponential_ramp_to_value_at_time(end_freq.max(20.0), start_time + duration);
    }

    let _ = gain.gain().set_value_at_time(0.0001, start_time);
    let _ = gain.gain().linear_ramp_to_value_at_time(peak_gain, start_time + 0.01);
    let _ = gain
        .gain()
        .exponential_ramp_to_value_at_time(0.0001, start_time + duration);

    let _ = osc.connect_with_audio_node(&gain);
    let _ = gain.connect_with_audio_node(&ctx.destination());
    let _ = osc.start_with_when(start_time);
    let _ = osc.stop_with_when(start_time + duration + 0.02);
}

fn play_noise_burst(
    ctx: &AudioContext,
    buf: &AudioBuffer,
    center_freq: f32,
    q: f32,
    start_time: f64,
    duration: f64,
    peak_gain: f32,
) {
    let Ok(src) = ctx.create_buffer_source() else { return };
    let Ok(filter) = ctx.create_biquad_filter() else { return };
    let Ok(gain) = ctx.create_gain() else { return };

    src.set_buffer(Some(buf));
    filter.set_type(BiquadFilterType::Bandpass);
    let _ = filter.frequency().set_value_at_time(center_freq, start_time);
    let _ = filter.q().set_value_at_time(q, start_time);

    let _ = gain.gain().set_value_at_time(peak_gain, start_time);
    let _ = gain
        .gain()
        .exponential_ramp_to_value_at_time(0.0001, start_time + duration);

    let _ = src.connect_with_audio_node(&filter);
    let _ = filter.connect_with_audio_node(&gain);
    let _ = gain.connect_with_audio_node(&ctx.destination());
    let _ = src.start_with_when(start_time);
    #[allow(deprecated)]
    let _ = src.stop_with_when(start_time + duration + 0.02);
}

fn create_noise_buffer(ctx: &AudioContext) -> Option<AudioBuffer> {
    let sample_rate = ctx.sample_rate();
    let len = (sample_rate * 1.2) as u32;
    let buf = ctx.create_buffer(1, len, sample_rate).ok()?;
    let mut data = vec![0.0_f32; len as usize];
    let mut seed: u32 = 0x5EED_CAFE;
    for s in &mut data {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let norm = (seed as f32) / (u32::MAX as f32);
        *s = norm * 2.0 - 1.0;
    }
    let _ = buf.copy_to_channel(&data, 0);
    Some(buf)
}

fn create_roll_loop(ctx: &AudioContext, buf: Option<&AudioBuffer>) -> Option<(GainNode, BiquadFilterNode)> {
    let buf = buf?;
    let src = ctx.create_buffer_source().ok()?;
    let filter = ctx.create_biquad_filter().ok()?;
    let gain = ctx.create_gain().ok()?;

    src.set_buffer(Some(buf));
    src.set_loop(true);

    filter.set_type(BiquadFilterType::Lowpass);
    filter.frequency().set_value(160.0);
    filter.q().set_value(1.2);
    gain.gain().set_value(0.0);

    let _ = src.connect_with_audio_node(&filter);
    let _ = filter.connect_with_audio_node(&gain);
    let _ = gain.connect_with_audio_node(&ctx.destination());
    let _ = src.start();

    Some((gain, filter))
}
