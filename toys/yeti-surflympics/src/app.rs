use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::controls::{Bar, Bot, Controller, Scheme};
use crate::scene::{self, Lcg};
use crate::sim::{
    Entry, JumpReport, LANDMARKS, MEDAL_SCORES, Medal, Phase, SurfEvent, SurfSim,
    medal_for,
};

const BEST_KEY: &str = "yeti-surflympics-best";
const SCHEME_KEY: &str = "yeti-surflympics-scheme";
const RUNS_KEY: &str = "yeti-surflympics-heats";
/// Milliseconds after the heat ends before a tap starts the next one.
const RETRY_DELAY_MS: f64 = 1100.0;
/// Rough time the board needs to swing back onto the flight path after a whole flip.
const SETTLE_NEED: f32 = 0.6;

const HUD_HTML: &str = r#"
<div class="surf-row">
  <div class="surf-stat"><small>Score</small><b id="surf-score">0</b></div>
  <div class="surf-stat surf-stat-time"><small>Heat</small><b id="surf-time">2:00</b></div>
  <div id="surf-mult" class="surf-mult">×1</div>
</div>
<div class="surf-track"><i id="surf-alt-fill"></i><span id="surf-alt-label">Cloud deck</span></div>
"#;

const BARS_HTML: &str = r#"
<button id="surf-bar-back" class="surf-bar" type="button"></button>
<button id="surf-bar-front" class="surf-bar" type="button"></button>
"#;

#[derive(Clone, Copy, PartialEq)]
enum Fx {
    Drop,
    Bubble,
}

struct Spark {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    gravity: f32,
    spin_phase: f32,
    kind: Fx,
}

struct Mote {
    pos: Vec3,
    speed: f32,
    phase: f32,
}

struct Ripple {
    pos: Vec2,
    ttl: f32,
    size: f32,
}

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    results: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
    scheme_btn: Option<HtmlElement>,
    score: Option<HtmlElement>,
    time: Option<HtmlElement>,
    mult: Option<HtmlElement>,
    alt_fill: Option<HtmlElement>,
    alt_label: Option<HtmlElement>,
    jump: Option<HtmlElement>,
    bars: Option<HtmlElement>,
    bar: [Option<HtmlElement>; 2],
}

const DROPLETS: [[f32; 3]; 3] = [[0.92, 0.98, 1.0], [0.60, 0.90, 1.0], [0.40, 0.78, 0.96]];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.84, 0.22],
    [0.20, 0.94, 0.56],
    [0.42, 0.90, 1.0],
    [1.0, 0.98, 0.92],
];
const STREAK_COLORS: [[f32; 3]; 5] = [
    [0.80, 0.92, 1.0],
    [0.50, 0.95, 1.0],
    [0.45, 1.0, 0.70],
    [1.0, 0.86, 0.35],
    [1.0, 0.55, 0.85],
];

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    yeti_mesh: GpuMesh,
    board_mesh: GpuMesh,
    backdrop_mesh: GpuMesh,
    quad_mesh: GpuMesh,
    wave_back_mesh: GpuMesh,
    wave_front_mesh: GpuMesh,
    berg_mesh: GpuMesh,
    floe_mesh: GpuMesh,
    penguin_mesh: GpuMesh,
    cloud_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    stars_mesh: GpuMesh,
    moon_mesh: GpuMesh,
    sleigh_mesh: GpuMesh,
    fish_meshes: [GpuMesh; 3],
    bubble_mesh: GpuMesh,
    spark_mesh: GpuMesh,
    chevron_mesh: GpuMesh,
    ring_mesh: GpuMesh,

    sim: SurfSim,
    ctl: Controller,
    bot: Bot,
    demo: bool,
    best: Option<u32>,
    new_best: bool,
    heats: u32,
    timestep: FixedTimestep,
    last_time_ms: Option<f64>,
    over_at_ms: f64,
    time: f32,

    cam: Vec2,
    cam_half_h: f32,
    cam_shake: f32,
    origin: Vec3,
    roll: f32,
    lean: f32,
    squash: f32,
    squash_v: f32,
    submerge: f32,
    flash: f32,
    cheer: f32,
    judge_timer: f32,
    toast_timer: f32,
    bar_flash: [f32; 2],
    trail_timer: f32,
    sparks: Vec<Spark>,
    motes: Vec<Mote>,
    ripples: Vec<Ripple>,
    popups: Vec<Popup>,
    fx_rng: Rng,

    last_pins: String,
    last_status: String,
    last_popups_html: String,
    last_score: u32,
    last_time: u32,
    last_mult: String,
    last_alt_label: String,
    last_jump: String,
    last_bars: [String; 2],
    last_bar_class: [String; 2],
    last_bars_class: &'static str,
    last_scheme_label: String,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn fmt_n(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn medal_label(m: Medal) -> (&'static str, &'static str) {
    match m {
        Medal::None => ("No medal — yet", "is-none"),
        Medal::Bronze => ("🥉 Bronze", "is-bronze"),
        Medal::Silver => ("🥈 Silver", "is-silver"),
        Medal::Gold => ("🥇 Gold", "is-gold"),
        Medal::Platinum => ("🏆 Platinum", "is-platinum"),
    }
}

fn streak_color(streak: u32) -> [f32; 3] {
    STREAK_COLORS[(streak as usize / 2).min(STREAK_COLORS.len() - 1)]
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window
            .document()
            .ok_or_else(|| "window has no document".to_string())?;
        let get_el = |id: &str| {
            document
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        };

        if let Some(body) = document.body() {
            body.set_class_name("toy-page toy-surf");
            for (id, class, html) in [
                ("surf-hud", "surf-hud", HUD_HTML),
                ("surf-jump", "surf-jump", ""),
                ("surf-bars", "surf-bars", BARS_HTML),
            ] {
                if document.get_element_by_id(id).is_none() {
                    if let Ok(el) = document.create_element("div") {
                        el.set_id(id);
                        el.set_class_name(class);
                        el.set_inner_html(html);
                        let _ = body.append_child(&el);
                    }
                }
            }
        }
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(meter) = get_el("hud-meter") {
            meter.set_hidden(true);
        }

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            popups: get_el("hud-bubbles"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
            scheme_btn: get_el("btn-alley"),
            score: get_el("surf-score"),
            time: get_el("surf-time"),
            mult: get_el("surf-mult"),
            alt_fill: get_el("surf-alt-fill"),
            alt_label: get_el("surf-alt-label"),
            jump: get_el("surf-jump"),
            bars: get_el("surf-bars"),
            bar: [get_el("surf-bar-back"), get_el("surf-bar-front")],
        };
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Heat results");
        }
        if let Some(btn) = &hud.scheme_btn {
            let _ = btn.set_attribute("title", "Switch tap-bar controls (C, or 1-3)");
        }

        let renderer = Renderer::from_canvas(&canvas)?;

        let mut rng = Rng::new(2026_1225);
        let mut motes = Vec::with_capacity(120);
        for _ in 0..120 {
            motes.push(Mote {
                pos: Vec3::new(
                    rng.range_f32(-40.0, 40.0),
                    rng.range_f32(-30.0, 30.0),
                    rng.range_f32(-9.0, 1.5),
                ),
                speed: rng.range_f32(0.5, 1.6),
                phase: rng.range_f32(0.0, TAU),
            });
        }

        let url = document.url().unwrap_or_default();
        let demo = url.contains("?demo") || url.contains("&demo");
        let mut scheme = Scheme::from_index(load_u32(&window, SCHEME_KEY).unwrap_or(0) as usize);
        for s in Scheme::ALL {
            if url.contains(&format!("controls={}", s.index() + 1)) {
                scheme = s;
            }
        }

        let wave_back = scene::build_wave_strip([0.72, 0.90, 0.98], [0.09, 0.44, 0.62], 0.7);
        let wave_front = scene::build_wave_strip([0.96, 0.99, 1.0], [0.16, 0.60, 0.76], 0.42);

        Ok(Self {
            yeti_mesh: renderer.upload_mesh(&scene::build_yeti())?,
            board_mesh: renderer.upload_mesh(&scene::build_board())?,
            backdrop_mesh: renderer.upload_mesh(&scene::build_backdrop())?,
            quad_mesh: renderer.upload_mesh(&scene::build_quad())?,
            wave_back_mesh: renderer.upload_mesh(&wave_back)?,
            wave_front_mesh: renderer.upload_mesh(&wave_front)?,
            berg_mesh: renderer.upload_mesh(&scene::build_icebergs())?,
            floe_mesh: renderer.upload_mesh(&scene::build_floe())?,
            penguin_mesh: renderer.upload_mesh(&scene::build_penguin())?,
            cloud_mesh: renderer.upload_mesh(&scene::build_cloud())?,
            aurora_mesh: renderer.upload_mesh(&scene::build_aurora())?,
            stars_mesh: renderer.upload_mesh(&scene::build_stars())?,
            moon_mesh: renderer.upload_mesh(&scene::build_moon())?,
            sleigh_mesh: renderer.upload_mesh(&scene::build_sleigh())?,
            fish_meshes: [
                renderer.upload_mesh(&scene::build_fish([1.0, 0.62, 0.22]))?,
                renderer.upload_mesh(&scene::build_fish([0.55, 0.85, 1.0]))?,
                renderer.upload_mesh(&scene::build_fish([0.95, 0.40, 0.55]))?,
            ],
            bubble_mesh: renderer.upload_mesh(&scene::build_bubble())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            chevron_mesh: renderer.upload_mesh(&scene::build_chevron())?,
            ring_mesh: renderer.upload_mesh(&scene::build_ring())?,
            best: load_u32(&window, BEST_KEY),
            heats: load_u32(&window, RUNS_KEY).unwrap_or(0),
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            sim: SurfSim::new(),
            ctl: Controller::new(scheme),
            bot: Bot::new(),
            demo,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_time_ms: None,
            over_at_ms: 0.0,
            time: 0.0,
            cam: Vec2::new(2.0, 1.5),
            cam_half_h: 8.5,
            cam_shake: 0.0,
            origin: Vec3::ZERO,
            roll: 0.0,
            lean: 0.0,
            squash: 0.0,
            squash_v: 0.0,
            submerge: 0.0,
            flash: 0.0,
            cheer: 0.0,
            judge_timer: 0.0,
            toast_timer: 0.0,
            bar_flash: [0.0; 2],
            trail_timer: 0.0,
            sparks: Vec::with_capacity(400),
            motes,
            ripples: Vec::new(),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_777),
            last_pins: String::new(),
            last_status: "\u{0}".to_string(),
            last_popups_html: String::new(),
            last_score: u32::MAX,
            last_time: u32::MAX,
            last_mult: String::new(),
            last_alt_label: String::new(),
            last_jump: "\u{0}".to_string(),
            last_bars: [String::new(), String::new()],
            last_bar_class: [String::new(), String::new()],
            last_bars_class: "",
            last_scheme_label: String::new(),
        })
    }

    fn restart(&mut self) {
        self.sim = SurfSim::new();
        self.ctl = Controller::new(self.ctl.scheme);
        self.bot = Bot::new();
        self.new_best = false;
        self.judge_timer = 0.0;
        self.cheer = 0.0;
        self.flash = 0.0;
        self.cam_shake = 0.0;
        self.sparks.clear();
        self.ripples.clear();
        self.popups.clear();
        self.timestep.reset();
        self.audio.set_roll_rumble(0.0, false);
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
        }
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    fn set_scheme(&mut self, scheme: Scheme) {
        self.ctl.set_scheme(scheme, &self.sim);
        save_u32(&self.window, SCHEME_KEY, scheme.index() as u32);
        self.toast_timer = 4.5;
        self.audio.play_meter_lock(scheme.index() as u8);
    }

    fn cycle_scheme(&mut self) {
        self.set_scheme(self.ctl.scheme.next());
    }

    fn tap(&mut self, bar: Bar, now_ms: f64) {
        self.audio.unlock();
        let slot = if self.ctl.scheme.bars() == 1 || bar == Bar::Back { 0 } else { 1 };
        self.bar_flash[slot] = 0.16;
        match self.sim.phase {
            Phase::Ready => self.sim.start(),
            Phase::Done => {
                if now_ms - self.over_at_ms >= RETRY_DELAY_MS {
                    self.restart();
                    self.sim.start();
                }
            }
            Phase::Heat | Phase::Final => {
                self.ctl.tap(bar, &self.sim);
                let pitch = if bar == Bar::Back { 620.0 } else { 520.0 };
                self.audio.play_note(1, pitch, pitch * 1.25, 0.0, 0.05, 0.05);
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        match ev.key().as_str() {
            " " | "Enter" | "ArrowLeft" | "ArrowUp" | "a" | "A" | "w" | "W" => {
                ev.prevent_default();
                self.tap(Bar::Back, now_ms);
            }
            "ArrowRight" | "ArrowDown" | "d" | "D" | "s" | "S" => {
                ev.prevent_default();
                self.tap(Bar::Front, now_ms);
            }
            "1" => self.set_scheme(Scheme::Flick),
            "2" => self.set_scheme(Scheme::Latch),
            "3" => self.set_scheme(Scheme::OneBar),
            "c" | "C" => self.cycle_scheme(),
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_sparks(
        &mut self,
        origin: Vec3,
        count: usize,
        palette: &[[f32; 3]],
        speed: f32,
        bias: Vec3,
        gravity: f32,
        kind: Fx,
    ) {
        for i in 0..count {
            if self.sparks.len() >= 420 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.3, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.45, 1.1);
            let up = if kind == Fx::Drop { ang.sin().abs() } else { ang.sin() };
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(ang.cos() * spd, up * spd, self.fx_rng.range_f32(-1.0, 1.0) * spd * 0.4)
                    + bias,
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.5),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
                kind,
            });
        }
    }

    fn splash_fx(&mut self, pos: Vec2, speed: f32, carry: Vec2) {
        let power = (speed / 30.0).clamp(0.25, 2.2);
        let p3 = Vec3::new(pos.x, 0.1, 0.0);
        self.spawn_sparks(
            p3,
            (10.0 + 22.0 * power) as usize,
            &DROPLETS,
            4.0 + 7.0 * power,
            Vec3::new(carry.x * 0.12, 3.0 + 3.0 * power, 0.0),
            GRAVITY_FX,
            Fx::Drop,
        );
        self.spawn_sparks(
            Vec3::new(pos.x, -0.4, 0.0),
            (6.0 + 10.0 * power) as usize,
            &[[0.85, 0.97, 1.0]],
            2.0 + 3.0 * power,
            Vec3::new(carry.x * 0.2, carry.y.min(0.0) * 0.25, 0.0),
            -3.0,
            Fx::Bubble,
        );
        if self.ripples.len() >= 6 {
            self.ripples.remove(0);
        }
        self.ripples.push(Ripple {
            pos: Vec2::new(pos.x, 0.0),
            ttl: 0.7,
            size: 1.5 + 2.5 * power,
        });
    }

    fn push_popup(&mut self, pos: Vec2, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 8 {
            self.popups.remove(0);
        }
        self.popups.push(Popup {
            pos: Vec3::new(pos.x, pos.y, 0.0),
            html,
            class,
            ttl,
            max_ttl: ttl,
        });
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                SurfEvent::Started => {
                    self.audio.play_boost_whoosh();
                    self.heats += 1;
                    save_u32(&self.window, RUNS_KEY, self.heats);
                    self.push_popup(
                        Vec2::new(0.0, 3.5),
                        "PADDLE OUT!<small>two minutes on the clock</small>".to_string(),
                        "score-pop tone-big",
                        1.6,
                    );
                }
                SurfEvent::Launched { pos, speed } => {
                    self.audio.play_noise(1500.0 + speed * 20.0, 0.8, 0.0, 0.22, 0.10);
                    self.audio.play_note(0, 260.0, 520.0 + speed * 6.0, 0.0, 0.25, 0.05);
                    self.squash_v += 4.0;
                    let carry = self.sim.vel;
                    self.splash_fx(pos, speed, carry);
                }
                SurfEvent::Flip { count } => {
                    let step = count.min(14) as f32;
                    let f = 520.0 * 2.0_f32.powf(step / 12.0);
                    self.audio.play_note(1, f, f * 1.5, 0.0, 0.12, 0.09);
                    self.flash = self.flash.max(0.6);
                    self.squash_v += 2.0;
                    let p = self.sim.pos;
                    let col = streak_color(self.sim.streak + count);
                    self.spawn_sparks(
                        Vec3::new(p.x, p.y, 0.0),
                        8,
                        &[col, [1.0, 1.0, 1.0]],
                        5.0,
                        Vec3::ZERO,
                        2.0,
                        Fx::Drop,
                    );
                    self.push_popup(p + Vec2::Y * 2.0, format!("FLIP ×{count}"), "score-pop", 0.5);
                }
                SurfEvent::Landmark { index } => {
                    let (alt, name, bonus) = LANDMARKS[index];
                    self.audio.play_fanfare(if index + 1 == LANDMARKS.len() {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Spare
                    });
                    self.flash = 1.0;
                    let p = self.sim.pos;
                    self.spawn_sparks(
                        Vec3::new(p.x, p.y, 0.0),
                        30,
                        &CONFETTI,
                        9.0,
                        Vec3::new(self.sim.vel.x * 0.5, self.sim.vel.y * 0.7, 0.0),
                        6.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        p + Vec2::Y * 4.0,
                        format!("{}!<small>{alt:.0} m up • +{}</small>", name.to_uppercase(), fmt_n(bonus)),
                        "score-pop tone-big",
                        2.2,
                    );
                }
                SurfEvent::Splashed(r) => self.on_splash(r),
                SurfEvent::Hop { pos, speed } => {
                    self.audio.play_noise(1200.0, 0.9, 0.0, 0.12, 0.05);
                    let carry = self.sim.vel;
                    self.splash_fx(pos, speed * 0.4, carry);
                }
                SurfEvent::TooDeep => {
                    self.audio.play_note(0, 180.0, 120.0, 0.0, 0.3, 0.08);
                    let p = self.sim.pos;
                    self.push_popup(
                        p + Vec2::Y * 2.5,
                        "TOO DEEP!<small>turning back up</small>".to_string(),
                        "score-pop tone-miss",
                        1.3,
                    );
                }
                SurfEvent::Finished => {
                    self.over_at_ms = now_ms;
                    let score = self.sim.score;
                    self.new_best = score > 0 && self.best.map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best = Some(score);
                        save_u32(&self.window, BEST_KEY, score);
                    }
                    self.audio.set_roll_rumble(0.0, false);
                    self.audio.play_fanfare(match medal_for(score) {
                        Medal::None => FanfareKind::Gutter,
                        Medal::Bronze | Medal::Silver => FanfareKind::GameOver,
                        _ => FanfareKind::Strike,
                    });
                    self.cheer = 3.0;
                    self.judge_timer = 0.0;
                    self.show_results();
                }
            }
        }
    }

    fn on_splash(&mut self, r: JumpReport) {
        let carry = Vec2::from_angle(self.sim.heading) * r.speed_after;
        self.splash_fx(r.pos, (r.speed_after - r.speed_change).max(8.0), carry);
        self.judge_timer = 2.4;
        let stats = format!(
            "{} flip{} • {:.0} m",
            r.flips,
            if r.flips == 1 { "" } else { "s" },
            r.apex
        );
        match r.entry {
            Entry::Clean => {
                self.audio.play_noise(2600.0, 1.2, 0.0, 0.18, 0.10);
                self.audio.play_chimney_chime(r.streak.min(7), r.streak >= 9);
                self.squash_v -= 3.0;
                self.flash = 1.0;
                self.cheer = 1.4;
                let mult = if r.mult > 1.0 { format!(" • ×{:.2}", r.mult) } else { String::new() };
                self.push_popup(
                    r.pos + Vec2::Y * 3.0,
                    format!(
                        "CLEAN! +{}<small>{stats}{mult} • +{:.0} m/s</small>",
                        fmt_n(r.points),
                        r.speed_change
                    ),
                    "score-pop tone-big",
                    1.7,
                );
            }
            Entry::Sloppy => {
                self.audio.play_snow_plop();
                self.audio.play_noise(900.0, 0.7, 0.0, 0.3, 0.12);
                self.cam_shake = self.cam_shake.max(0.12);
                let why = if r.still_spinning { "still spinning" } else { "nose off the line" };
                self.push_popup(
                    r.pos + Vec2::Y * 3.0,
                    format!("SLOPPY +{}<small>{why} • half marks, speed lost</small>", fmt_n(r.points)),
                    "score-pop tone-miss",
                    1.7,
                );
            }
            Entry::Flop => {
                self.audio.play_wood_thump(0.9);
                self.audio.play_noise(500.0, 0.6, 0.0, 0.45, 0.16);
                self.audio.play_elf_panic(-0.6);
                self.cam_shake = 0.35;
                self.squash_v -= 7.0;
                let why = if r.still_spinning {
                    "hit the water mid-flip"
                } else {
                    "landed flat"
                };
                self.push_popup(
                    r.pos + Vec2::Y * 3.2,
                    format!("BELLY FLOP!<small>{why} • no score, streak gone</small>"),
                    "score-pop tone-miss tone-bad",
                    1.9,
                );
            }
        }
    }

    fn show_results(&self) {
        let Some(el) = &self.hud.results else { return };
        let sim = &self.sim;
        let medal = medal_for(sim.score);
        let (label, class) = medal_label(medal);
        let next = MEDAL_SCORES
            .iter()
            .find(|&&s| s > sim.score)
            .map(|&s| {
                let (name, _) = medal_label(medal_for(s));
                format!("<div>{} more for {name}</div>", fmt_n(s - sim.score))
            })
            .unwrap_or_default();
        let best_line = if self.new_best {
            "<div class=\"result-new\">New personal best!</div>".to_string()
        } else {
            match self.best {
                Some(b) => format!("<div>Best: {}</div>", fmt_n(b)),
                None => String::new(),
            }
        };
        let tip = if sim.jumps > 0 && sim.total_flips == 0 {
            "<div class=\"result-tip\">Tip: flips are where the speed comes from. Even one a jump snowballs.</div>"
        } else if sim.flops * 3 > sim.jumps.max(1) {
            "<div class=\"result-tip\">Tip: leave about half a second after your last flip so the nose can swing back down.</div>"
        } else if sim.max_apex < LANDMARKS[0].0 {
            "<div class=\"result-tip\">Tip: dive a little before you carve up — a steeper exit is a higher jump.</div>"
        } else {
            ""
        };
        let landmarks = sim.landmarks.iter().filter(|h| **h).count();
        el.set_inner_html(&format!(
            "<div class=\"result-card surf-result\"><div class=\"surf-medal {class}\">{label}</div>\
             <div class=\"result-score\">{}</div>{best_line}{next}\
             <div>highest {:.0} m • {} flips • {}/{} clean • best streak {}</div>\
             <div>best jump {} • {landmarks}/{} sky landmarks • {} controls</div>\
             {tip}<div class=\"result-again\">Tap to surf again</div></div>",
            fmt_n(sim.score),
            sim.max_apex,
            sim.total_flips,
            sim.clean_entries,
            sim.jumps,
            sim.best_streak,
            fmt_n(sim.best_jump),
            LANDMARKS.len(),
            self.ctl.scheme.name(),
        ));
    }

    /// Will the flips already ordered leave the board time to settle before the water?
    fn landing_outlook(&self) -> (bool, f32) {
        let left = self.sim.time_to_splash();
        let busy = match self.ctl.scheme {
            Scheme::Latch => {
                if self.ctl.latch() != 0 { SETTLE_NEED + 0.15 } else { 0.0 }
            }
            _ => {
                let spin = self.ctl.spin_time_left(&self.sim);
                if spin > 0.01 { spin + SETTLE_NEED } else { 0.0 }
            }
        };
        (busy <= left, left)
    }

    fn coach(&self) -> &'static str {
        let sim = &self.sim;
        if self.demo || !sim.running() || self.heats > 2 || sim.jumps >= 7 {
            return "";
        }
        let deep = -sim.pos.y >= sim.carve_depth(1.2) && sim.heading.sin() < 0.0;
        match (self.ctl.scheme, sim.in_air) {
            (Scheme::Flick, false) if deep && self.ctl.queued_flips(sim) == 0 => {
                if self.ctl.water_target(sim).map(|t| t.sin() < 0.6).unwrap_or(false) {
                    "Tap ⟲ a few times to carve back up"
                } else {
                    ""
                }
            }
            (Scheme::Latch, false) if self.ctl.latch() == 0 && deep => "Tap ⟲ to start turning up",
            (Scheme::Latch, false) if self.ctl.latch() != 0 && sim.heading.sin() > 0.85 => {
                "Tap again to stop turning"
            }
            (Scheme::Latch, true) if self.ctl.latch() == 0 && sim.spin_accum == 0.0 => {
                if sim.time_to_splash() > 1.4 { "Tap to spin — tap again to stop" } else { "" }
            }
            (Scheme::OneBar, _) if sim.jumps < 3 => "Every tap is one more flip",
            (Scheme::Flick, true) if sim.jumps < 4 && sim.spin_accum == 0.0 => {
                if sim.time_to_splash() > 1.2 { "Tap a bar: one tap, one flip" } else { "" }
            }
            _ => "",
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += raw_dt;

        if self.demo {
            match self.sim.phase {
                Phase::Ready => self.sim.start(),
                Phase::Done if now_ms - self.over_at_ms > 4500.0 => {
                    self.restart();
                    self.sim.start();
                }
                _ => {}
            }
        }
        {
            let (sim, ctl, bot, demo) = (&mut self.sim, &mut self.ctl, &mut self.bot, self.demo);
            self.timestep.advance(raw_dt, |dt| {
                if demo {
                    bot.drive(dt, sim, ctl);
                }
                let steer = ctl.steer(sim);
                sim.step(dt, steer);
            });
        }
        self.handle_events(now_ms);

        let sim = &self.sim;
        let running = sim.running();
        let speed = sim.speed();
        let in_air = sim.in_air;
        let pos = sim.pos;
        let heading = sim.heading;

        // Half-twist when the yeti turns to travel the other way, so it never rides upside down.
        let roll_target = if sim.facing() >= 0.0 { 0.0 } else { PI };
        self.roll += (roll_target - self.roll) * (1.0 - (-9.0 * raw_dt).exp());
        let lean_target = if !running {
            0.0
        } else if in_air {
            if sim.spinning { -0.5 } else { 0.1 }
        } else {
            -0.75
        };
        self.lean += (lean_target - self.lean) * (1.0 - (-10.0 * raw_dt).exp());
        let squash_target = if in_air && sim.spinning { -0.22 } else { 0.0 };
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            self.squash_v += ((squash_target - self.squash) * 160.0 - self.squash_v * 11.0) * h;
            self.squash = (self.squash + self.squash_v * h).clamp(-0.4, 0.45);
            left -= h;
        }
        let sub_target = if pos.y < -0.2 && running { 1.0 } else { 0.0 };
        self.submerge += (sub_target - self.submerge) * (1.0 - (-6.0 * raw_dt).exp());

        self.flash = (self.flash - raw_dt * 2.4).max(0.0);
        self.cheer = (self.cheer - raw_dt).max(0.0);
        self.judge_timer = (self.judge_timer - raw_dt).max(0.0);
        self.toast_timer = (self.toast_timer - raw_dt).max(0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);
        for f in &mut self.bar_flash {
            *f = (*f - raw_dt).max(0.0);
        }

        // Bubbles off the tail under water, sparkles in the air once a streak is going.
        self.trail_timer -= raw_dt;
        if running && self.trail_timer <= 0.0 {
            let back = Vec2::from_angle(heading) * -1.4;
            let at = Vec3::new(pos.x + back.x, pos.y + back.y, self.fx_rng.range_f32(-0.3, 0.3));
            if !in_air {
                self.trail_timer = (0.5 / speed.max(4.0)).max(0.012);
                self.spawn_sparks(at, 1, &[[0.85, 0.97, 1.0]], 1.2, Vec3::ZERO, -2.5, Fx::Bubble);
            } else {
                self.trail_timer = 0.03;
                if sim.streak >= 2 || sim.spinning {
                    let col = streak_color(sim.streak);
                    self.spawn_sparks(at, 1, &[col], 0.8, Vec3::ZERO, 1.0, Fx::Drop);
                }
            }
        }
        if running {
            self.audio
                .set_roll_rumble((speed / 90.0).clamp(0.05, 0.8), !in_air);
        }

        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            if p.kind == Fx::Bubble {
                p.vel *= 1.0 - 2.5 * raw_dt;
                if p.pos.y > -0.05 {
                    p.ttl = 0.0;
                }
            }
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0);
        for r in &mut self.ripples {
            r.ttl -= raw_dt;
        }
        self.ripples.retain(|r| r.ttl > 0.0);
        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render(raw_dt);
        self.sync_popups(view_proj);
    }

    fn set_text(el: &Option<HtmlElement>, cache: &mut String, text: String) {
        if *cache != text {
            if let Some(el) = el {
                el.set_inner_html(&text);
            }
            *cache = text;
        }
    }

    fn bar_labels(&self) -> [String; 2] {
        let sim = &self.sim;
        let one = self.ctl.scheme.bars() == 1;
        match sim.phase {
            Phase::Ready => {
                let s = "TAP<small>to paddle out</small>".to_string();
                return [s.clone(), s];
            }
            Phase::Done => {
                let s = "TAP<small>to surf again</small>".to_string();
                return [s.clone(), s];
            }
            _ => {}
        }
        let flip = sim.facing() < 0.0;
        let (up, down) = if flip { ("nose down", "nose up") } else { ("nose up", "nose down") };
        match self.ctl.scheme {
            Scheme::OneBar => {
                let s = if sim.in_air {
                    "TAP<small>+1 flip</small>"
                } else {
                    "TAP<small>+1 flip for the next jump</small>"
                };
                [s.to_string(), s.to_string()]
            }
            Scheme::Flick => {
                if sim.in_air {
                    ["⟲<small>+1 backflip</small>".into(), "⟳<small>+1 frontflip</small>".into()]
                } else {
                    [format!("⟲<small>{up} 45°</small>"), format!("⟳<small>{down} 45°</small>")]
                }
            }
            Scheme::Latch => {
                let latch = self.ctl.latch();
                let stop = "■<small>tap to stop</small>".to_string();
                let (a, b) = if sim.in_air {
                    ("⟲<small>spin back</small>".to_string(), "⟳<small>spin forward</small>".to_string())
                } else {
                    (format!("⟲<small>turn {up}</small>"), format!("⟳<small>turn {down}</small>"))
                };
                let _ = one;
                [if latch > 0 { stop.clone() } else { a }, if latch < 0 { stop } else { b }]
            }
        }
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let sim = &self.sim;
        let scheme = self.ctl.scheme;

        let pins = match self.best {
            Some(b) => format!("Best: {} • {}", fmt_n(b), medal_label(medal_for(b)).0),
            None => "Best: — • two-minute freestyle heat".to_string(),
        };
        Self::set_text(&self.hud.pins, &mut self.last_pins, pins);
        Self::set_text(
            &self.hud.scheme_btn,
            &mut self.last_scheme_label,
            format!("<span class=\"surf-ctl-word\">Controls: </span>{} &#9656;", scheme.name()),
        );

        if sim.score != self.last_score {
            if let Some(el) = &self.hud.score {
                el.set_text_content(Some(&fmt_n(sim.score)));
            }
            self.last_score = sim.score;
        }
        let secs = sim.time_left.ceil() as u32;
        if secs != self.last_time {
            if let Some(el) = &self.hud.time {
                el.set_text_content(Some(&format!("{}:{:02}", secs / 60, secs % 60)));
                el.set_class_name(if secs <= 10 && sim.running() { "is-low" } else { "" });
            }
            self.last_time = secs;
        }
        let mult = sim.streak_mult();
        let tier = (sim.streak / 2).min(4);
        let mult_html = format!("<span class=\"t{tier}\">×{mult:.2}</span>");
        Self::set_text(&self.hud.mult, &mut self.last_mult, mult_html);

        // Altitude track toward the next sky landmark.
        let next = LANDMARKS.iter().enumerate().find(|(i, _)| !sim.landmarks[*i]);
        let alt = sim.pos.y.max(0.0);
        let (pct, label) = match next {
            Some((_, (target, name, _))) => (
                (alt / target).clamp(0.0, 1.0) * 100.0,
                if sim.in_air && alt > 1.0 {
                    format!("{alt:.0} m ▲ {name} at {target:.0} m")
                } else {
                    format!("Next up: {name} at {target:.0} m")
                },
            ),
            None => (
                100.0,
                if sim.in_air { format!("{alt:.0} m ▲ every landmark reached!") } else { "Every landmark reached!".to_string() },
            ),
        };
        if let Some(el) = &self.hud.alt_fill {
            let _ = el.set_attribute("style", &format!("width:{pct:.1}%"));
        }
        Self::set_text(&self.hud.alt_label, &mut self.last_alt_label, label);

        // Jump card: judges after a landing, the flight plan while airborne, coaching otherwise.
        let jump = if self.judge_timer > 0.0 && sim.phase != Phase::Done && !sim.in_air {
            match sim.last_report {
                Some(r) => {
                    let (verdict, class) = match r.entry {
                        Entry::Clean => ("Clean entry", "is-clean"),
                        Entry::Sloppy => ("Sloppy entry", "is-sloppy"),
                        Entry::Flop => ("Belly flop", "is-flop"),
                    };
                    let cards: String = ["Air", "Tricks", "Entry"]
                        .iter()
                        .zip(r.judges)
                        .map(|(name, s)| format!("<span>🐧<b>{s:.1}</b><small>{name}</small></span>"))
                        .collect();
                    format!("<div class=\"surf-judges {class}\">{cards}</div><div class=\"surf-verdict {class}\">{verdict}</div>")
                }
                None => String::new(),
            }
        } else if sim.running() && sim.in_air && sim.air_time + sim.time_to_splash() > 1.0 {
            let (ok, left) = self.landing_outlook();
            let queued = self.ctl.queued_flips(sim);
            let plan = match scheme {
                Scheme::Latch if self.ctl.latch() != 0 => "<i>spinning…</i>".to_string(),
                _ if queued != 0 => format!("<i>+{} to go</i>", queued.abs()),
                _ => String::new(),
            };
            let warn = if ok {
                ""
            } else if scheme == Scheme::Latch {
                "<em>STOP — water's coming!</em>"
            } else {
                "<em>too many — brace!</em>"
            };
            format!(
                "<div class=\"surf-flight {}\"><b>{} flip{}</b>{plan}<span>splash in {:.1}s</span>{warn}</div>",
                if ok { "is-ok" } else { "is-warn" },
                sim.flips(),
                if sim.flips() == 1 { "" } else { "s" },
                (left * 10.0).ceil() / 10.0,
            )
        } else {
            let coach = self.coach();
            let queued = if sim.running() && !sim.in_air { self.ctl.queued_flips(sim) } else { 0 };
            if queued > 0 {
                format!("<div class=\"surf-flight is-ok\"><b>{queued} flip{} banked</b><span>for the next jump</span></div>", if queued == 1 { "" } else { "s" })
            } else if coach.is_empty() {
                String::new()
            } else {
                format!("<div class=\"surf-coach\">{coach}</div>")
            }
        };
        Self::set_text(&self.hud.jump, &mut self.last_jump, jump);

        // The tap bars themselves.
        let bars_class = if scheme.bars() == 1 { "surf-bars is-one" } else { "surf-bars" };
        if bars_class != self.last_bars_class {
            if let Some(el) = &self.hud.bars {
                el.set_class_name(bars_class);
            }
            self.last_bars_class = bars_class;
        }
        let labels = self.bar_labels();
        let latch = self.ctl.latch();
        for (i, label) in labels.into_iter().enumerate() {
            Self::set_text(&self.hud.bar[i], &mut self.last_bars[i], label);
            let latched = (i == 0 && latch > 0) || (i == 1 && latch < 0);
            let class = format!(
                "surf-bar{}{}{}",
                if self.bar_flash[i] > 0.0 { " is-hit" } else { "" },
                if latched { " is-latched" } else { "" },
                if sim.in_air && sim.running() { " is-air" } else { "" },
            );
            if class != self.last_bar_class[i] {
                if let Some(el) = &self.hud.bar[i] {
                    el.set_class_name(&class);
                }
                self.last_bar_class[i] = class;
            }
        }

        let status = if self.toast_timer > 0.0 {
            format!("{} controls: {}", scheme.name(), scheme.blurb())
        } else {
            match sim.phase {
                Phase::Ready => format!("{} controls — {} Tap a bar to start.", scheme.name(), scheme.blurb()),
                Phase::Heat => String::new(),
                Phase::Final => "Time! Land this one — it still counts.".to_string(),
                Phase::Done => {
                    if now_ms - self.over_at_ms > RETRY_DELAY_MS {
                        "Heat over — tap to surf again".to_string()
                    } else {
                        "Heat over!".to_string()
                    }
                }
            }
        };
        if status != self.last_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status));
                el.set_hidden(status.is_empty());
            }
            self.last_status = status;
        }
    }

    fn sync_popups(&mut self, view_proj: Mat4) {
        let Some(layer) = &self.hud.popups else {
            return;
        };
        if self.popups.is_empty() {
            if !self.last_popups_html.is_empty() {
                layer.set_inner_html("");
                self.last_popups_html.clear();
            }
            return;
        }
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let mut html = String::new();
        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = p.pos + Vec3::Y * (age * 1.4) - self.origin;
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let margin_x = if p.html.len() > 40 || vw < 520.0 { (vw * 0.45).min(220.0) } else { (vw * 0.2).min(110.0) };
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(margin_x, (vw - margin_x).max(margin_x));
            let top = (vh * 0.3).clamp(130.0, 170.0);
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(top, (vh - 190.0).max(top));
            let opacity = (p.ttl / 0.3).clamp(0.0, 1.0);
            let pop = 1.0 + 0.45 * (1.0 - (age / 0.16).clamp(0.0, 1.0));
            html.push_str(&format!(
                r#"<div class="{}" style="left:{px:.1}px;top:{py:.1}px;opacity:{opacity:.2};transform:translate(-50%,-100%) scale({pop:.2});">{}</div>"#,
                p.class, p.html
            ));
        }
        if html != self.last_popups_html {
            layer.set_inner_html(&html);
            self.last_popups_html = html;
        }
    }

    fn render(&mut self, raw_dt: f32) -> Mat4 {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }

        let t = self.time;
        let white = [1.0, 1.0, 1.0];
        let phase = self.sim.phase;
        let running = self.sim.running();
        let in_air = self.sim.in_air;
        let speed = self.sim.speed();
        let vel = self.sim.vel;
        let aspect = (target_w as f32) / (target_h.max(1) as f32);

        // Where the yeti is drawn: bobbing on the swell before and after the heat.
        let bob = (t * 1.7).sin() * 0.12;
        let (yeti, heading) = match phase {
            Phase::Ready => (Vec2::new(0.0, 0.12 + bob), (t * 1.3).sin() * 0.06),
            Phase::Done => (
                Vec2::new(self.sim.pos.x, 0.12 + bob),
                (t * 1.3).sin() * 0.06,
            ),
            _ => (self.sim.pos, self.sim.heading),
        };

        // Camera: pulls back with speed, leads the yeti along its path.
        let portrait = (1.0 - aspect).max(0.0);
        let half_target = (8.5 + 0.22 * if running { speed } else { 0.0 }).min(34.0) * (1.0 + 0.5 * portrait);
        self.cam_half_h += (half_target - self.cam_half_h) * (1.0 - (-1.6 * raw_dt).exp());
        let half_h = self.cam_half_h;
        let half_w = half_h * aspect;
        let lead = if running {
            Vec2::new(
                (vel.x * 0.28).clamp(-half_w * 0.45, half_w * 0.45),
                (vel.y * 0.22).clamp(-half_h * 0.4, half_h * 0.4),
            )
        } else {
            Vec2::new(0.0, 1.6)
        };
        // The tap bars cover the bottom of the picture, so the action sits a little high.
        let desired = yeti + lead - Vec2::Y * (half_h * 0.12);
        let k = (1.0 - (-6.0 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam += (desired - self.cam) * k;
        self.cam.x = self.cam.x.clamp(yeti.x - half_w * 0.6, yeti.x + half_w * 0.6);
        self.cam.y = self.cam.y.clamp(yeti.y - half_h * 0.5, yeti.y + half_h * 0.36);
        let (cam_x, cam_y) = (self.cam.x, self.cam.y);

        let fov = 40.0_f32.to_radians();
        let dist = half_h / (fov * 0.5).tan();
        // Everything is drawn relative to a moving origin, well above the shader's
        // ground-contact shading band.
        let origin = Vec3::new(cam_x.round(), cam_y.round() - 300.0, 0.0);
        self.origin = origin;
        let w = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) - origin;

        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            ) * (half_h / 8.5)
        } else {
            Vec3::ZERO
        };
        let cam_pos = w(cam_x, cam_y, dist) + shake;
        let cam_target = w(cam_x, cam_y, 0.0) + shake;
        // The shader fogs by distance from the camera; it is told a near eye point so the
        // play plane stays crisp however far the real camera has pulled back.
        let lit_cam = cam_target + Vec3::Z * 14.0;
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.5, dist + 120.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;
        // How much the far backdrop out-spans the play plane.
        let far = (dist - scene::BACK_Z) / dist;
        let (view_w, view_h) = (half_w * far, half_h * far);

        let sub = self.submerge;
        let streak_col = streak_color(self.sim.streak);
        let mut point_pos = [Vec3::new(0.0, -5000.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = w(yeti.x, yeti.y + 1.0, 3.2);
        point_col[0] = lerp3(
            lerp3([0.50, 0.58, 0.85], [0.25, 0.75, 0.85], sub),
            streak_col,
            0.3 + 0.6 * self.flash,
        );
        let sky_fog = lerp3([0.10, 0.16, 0.36], [0.01, 0.02, 0.07], smoothstep(40.0, 260.0, cam_y));
        let env = LightingEnv {
            clear_color: [0.02, 0.04, 0.12],
            fog_color: lerp3(sky_fog, [0.03, 0.20, 0.38], smoothstep(1.0, -6.0, cam_y)),
            light_dir: Vec3::new(-0.34, 0.80, 0.54).normalize(),
            key_color: lerp3([0.95, 0.97, 1.05], [0.45, 0.85, 0.95], sub),
            sky_color: lerp3([0.45, 0.60, 0.95], [0.20, 0.62, 0.80], sub),
            ground_color: lerp3([0.20, 0.30, 0.50], [0.06, 0.22, 0.42], sub),
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, lit_cam);

        // Painted sea and sky.
        self.renderer.draw_mesh(
            &self.backdrop_mesh,
            Mat4::from_translation(w(cam_x, 0.0, 0.0)),
            white,
            0.0,
            1.0,
        );

        // Stars, brighter the higher the yeti flies.
        if cam_y + view_h > 0.0 {
            let b = 0.5 + 0.5 * smoothstep(15.0, 140.0, cam_y);
            let tw = b * (0.9 + 0.1 * (t * 2.2).sin());
            let par = 0.04;
            let sx = cam_x - (cam_x * par).rem_euclid(scene::STAR_SPAN);
            let sy = cam_y - (cam_y * par).rem_euclid(scene::STAR_SPAN);
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let (x, y) = (sx + dx * scene::STAR_SPAN, sy + dy * scene::STAR_SPAN);
                if (x - cam_x).abs() > view_w + scene::STAR_SPAN * 0.5
                    || (y - cam_y).abs() > view_h + scene::STAR_SPAN * 0.5
                {
                    continue;
                }
                self.renderer.draw_mesh(
                    &self.stars_mesh,
                    Mat4::from_translation(w(x, y, scene::BACK_Z + 0.5)),
                    [tw, tw, tw],
                    0.0,
                    1.0,
                );
            }
        }

        // The Moon and Santa's sleigh mark the upper landmarks.
        let moon_y = LANDMARKS[2].0 + 8.0;
        if (moon_y - cam_y).abs() < view_h + 20.0 {
            let m = Mat4::from_translation(w(cam_x * 0.9 + 14.0, moon_y, -27.0))
                * Mat4::from_rotation_y(0.4)
                * Mat4::from_scale(Vec3::splat(11.0));
            self.renderer.draw_mesh(&self.moon_mesh, m, white, 0.0, 0.85);
        }
        let sleigh_y = LANDMARKS[3].0 + 6.0;
        if (sleigh_y - cam_y).abs() < view_h + 12.0 {
            let sweep = ((t * 0.12).fract() - 0.5) * 2.0 * (view_w + 30.0);
            let m = Mat4::from_translation(w(cam_x + sweep, sleigh_y + (t * 1.1).sin() * 0.8, -7.0))
                * Mat4::from_rotation_z(0.08 + 0.05 * (t * 1.1).cos())
                * Mat4::from_scale(Vec3::splat(1.5));
            self.renderer.draw_mesh(&self.sleigh_mesh, m, white, 0.3, 0.35);
        }

        let sea_visible = cam_y - view_h < 14.0 && cam_y + view_h > -4.0;

        // Icebergs along the horizon.
        if sea_visible {
            let parallax = 0.5;
            let base = (cam_x * (1.0 - parallax) / scene::BERG_PERIOD).floor();
            for n in -1..=1 {
                let x = cam_x * parallax + (base + n as f32) * scene::BERG_PERIOD;
                self.renderer.draw_mesh(
                    &self.berg_mesh,
                    Mat4::from_translation(w(x, 0.0, 0.0)),
                    white,
                    0.2,
                    0.12,
                );
            }
        }

        // Clouds through the first landmark band.
        if cam_y + view_h > 8.0 && cam_y - view_h < 80.0 {
            let period = 44.0;
            let (lo, hi) = (
                ((cam_x - view_w - 10.0) / period).floor() as i32,
                ((cam_x + view_w + 10.0) / period).floor() as i32,
            );
            for tile in lo..=hi {
                let mut rng = Lcg((tile as u32).wrapping_mul(0x9E37_79B9) ^ 0xC10D_0001 | 1);
                rng.next();
                for _ in 0..2 {
                    let x = tile as f32 * period + rng.next() * period + (t * 0.3).sin();
                    let y = 14.0 + rng.next() * 52.0;
                    let z = -6.0 - rng.next() * 13.0;
                    let s = 1.0 + rng.next() * 1.8;
                    if (y - cam_y).abs() > view_h + 8.0 {
                        continue;
                    }
                    let m = Mat4::from_translation(w(x, y, z)) * Mat4::from_scale(Vec3::new(s * 1.3, s * 0.8, s));
                    self.renderer.draw_mesh(&self.cloud_mesh, m, white, 0.0, 0.35);
                }
            }
        }

        // Ice floes with a penguin gallery.
        if sea_visible {
            let period = 36.0;
            let (lo, hi) = (
                ((cam_x - view_w - 6.0) / period).floor() as i32,
                ((cam_x + view_w + 6.0) / period).floor() as i32,
            );
            for tile in lo..=hi {
                let mut rng = Lcg((tile as u32).wrapping_mul(0x85EB_CA6B) ^ 0xF10E_0001 | 1);
                rng.next();
                let x = tile as f32 * period + 6.0 + rng.next() * 22.0;
                let z = -4.6 - rng.next() * 3.5;
                let fy = 0.28 + (t * 1.2 + tile as f32).sin() * 0.1;
                let tilt = (t * 0.9 + tile as f32 * 2.0).sin() * 0.04;
                let floe = Mat4::from_translation(w(x, fy, z)) * Mat4::from_rotation_z(tilt);
                self.renderer.draw_mesh(&self.floe_mesh, floe, white, 0.4, 0.1);
                let crowd = 1 + (rng.next() * 3.0) as usize;
                for k in 0..crowd {
                    let kx = -1.2 + k as f32 * 1.1 + rng.next() * 0.3;
                    let hop = if self.cheer > 0.0 {
                        (t * 12.0 + k as f32 * 1.9 + tile as f32).sin().abs() * 0.7
                    } else {
                        (t * 2.0 + k as f32 * 2.3).sin().max(0.0) * 0.06
                    };
                    let look = ((yeti.x - x) * 0.08).clamp(-0.7, 0.7);
                    let m = floe
                        * Mat4::from_translation(Vec3::new(kx, hop, 0.2 * k as f32))
                        * Mat4::from_rotation_y(look);
                    self.renderer.draw_mesh(&self.penguin_mesh, m, white, 0.2, 0.15);
                }
            }
        }

        // Fish schools under the surface.
        if cam_y - view_h < -1.0 {
            let period = 24.0;
            let (lo, hi) = (
                ((cam_x - half_w - 14.0) / period).floor() as i32,
                ((cam_x + half_w + 14.0) / period).floor() as i32,
            );
            for tile in lo..=hi {
                let mut rng = Lcg((tile as u32).wrapping_mul(0xC2B2_AE35) ^ 0xF15B_0001 | 1);
                rng.next();
                let school_y = -3.0 - rng.next() * rng.next() * 70.0;
                let dir = if rng.next() > 0.5 { 1.0 } else { -1.0 };
                let kind = (rng.next() * 3.0) as usize % 3;
                let z = -3.0 - rng.next() * 5.0;
                if (school_y - cam_y).abs() > half_h * 1.3 + 4.0 {
                    continue;
                }
                for k in 0..5 {
                    let off = rng.next();
                    let fx = tile as f32 * period + ((off + t * 0.05 * dir).rem_euclid(1.0)) * period;
                    let fy = school_y + (rng.next() - 0.5) * 3.0 + (t * 2.0 + k as f32).sin() * 0.15;
                    let m = Mat4::from_translation(w(fx, fy, z - k as f32 * 0.3))
                        * Mat4::from_rotation_y(if dir > 0.0 { 0.0 } else { PI })
                        * Mat4::from_rotation_y((t * 6.0 + k as f32).sin() * 0.25)
                        * Mat4::from_scale(Vec3::splat(0.9));
                    self.renderer.draw_mesh(&self.fish_meshes[kind], m, white, 0.3, 0.45);
                }
            }
        }

        // Swell behind the yeti.
        let wave_tiles = |offset: f32| -> (i32, i32, f32) {
            let lo = ((cam_x - view_w - offset) / scene::WAVE_PERIOD).floor() as i32 - 1;
            let hi = ((cam_x + view_w - offset) / scene::WAVE_PERIOD).floor() as i32 + 1;
            (lo, hi, offset)
        };
        if sea_visible {
            let (lo, hi, off) = wave_tiles((t * 0.9).rem_euclid(scene::WAVE_PERIOD));
            for i in lo..=hi {
                let m = Mat4::from_translation(w(
                    i as f32 * scene::WAVE_PERIOD + off,
                    0.12 + (t * 1.3).sin() * 0.05,
                    -3.0,
                ));
                self.renderer.draw_mesh(&self.wave_back_mesh, m, white, 0.0, 0.8);
            }
        }

        // Carve target under water: where the nose is being asked to point.
        if let Some(target) = self.ctl.water_target(&self.sim) {
            if (crate::sim::wrap_pi(target - heading)).abs() > 0.12 {
                let dir = Vec2::from_angle(target);
                let s = half_h / 8.5;
                let p = yeti + dir * (3.2 * s);
                let m = Mat4::from_translation(w(p.x, p.y, 0.5))
                    * Mat4::from_rotation_z(target)
                    * Mat4::from_scale(Vec3::splat(1.1 * s));
                self.renderer.draw_overlay(&self.chevron_mesh, m, [1.0, 0.9, 0.4], 0.95);
            }
        }

        // The yeti and its board, kept readable as the camera pulls back.
        let grow = (half_h / 8.5).powf(0.62);
        let tall = 1.0 + self.squash;
        let wide = 1.0 / tall.max(0.5).sqrt();
        let board_m = Mat4::from_translation(w(yeti.x, yeti.y, 0.0))
            * Mat4::from_rotation_z(heading)
            * Mat4::from_rotation_x(self.roll)
            * Mat4::from_scale(Vec3::splat(grow));
        self.renderer.draw_mesh(&self.board_mesh, board_m, white, 0.6, 0.3);
        let yeti_m = board_m
            * Mat4::from_rotation_z(self.lean * 0.55)
            * Mat4::from_scale(Vec3::new(wide, tall, wide) * YETI_SCALE);
        let glow = 0.42 + 0.3 * self.flash;
        self.renderer.draw_mesh(
            &self.yeti_mesh,
            yeti_m,
            lerp3(white, streak_col, 0.3 * self.flash),
            0.28,
            glow,
        );

        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            if p.kind == Fx::Bubble {
                let s = p.scale * (0.5 + 0.5 * frac) * grow;
                let m = Mat4::from_translation(p.pos - origin) * Mat4::from_scale(Vec3::splat(s));
                self.renderer.draw_mesh(&self.bubble_mesh, m, p.color, 0.6, 0.7);
            } else {
                let s = p.scale * (0.3 + 0.7 * frac) * grow;
                let rot = Quat::from_euler(
                    glam::EulerRot::YXZ,
                    t * 7.0 + p.spin_phase,
                    t * 5.0 + p.spin_phase,
                    0.0,
                );
                let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos - origin);
                self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.85);
            }
        }

        // Drifting snow above the water, slow motes below it.
        for mote in &mut self.motes {
            let above = mote.pos.y > 0.0;
            mote.pos.y += if above { -mote.speed } else { mote.speed * 0.25 } * raw_dt;
            mote.pos.x += (t * 0.8 + mote.phase).sin() * 0.4 * raw_dt;
            let (span_x, span_y) = (half_w + 6.0, half_h + 6.0);
            if mote.pos.x - cam_x > span_x {
                mote.pos.x -= 2.0 * span_x;
            } else if mote.pos.x - cam_x < -span_x {
                mote.pos.x += 2.0 * span_x;
            }
            if mote.pos.y - cam_y > span_y {
                mote.pos.y -= 2.0 * span_y;
            } else if mote.pos.y - cam_y < -span_y {
                mote.pos.y += 2.0 * span_y;
            }
            if mote.pos.y.abs() < 0.3 || mote.pos.y > 60.0 {
                continue;
            }
            let (tint, s) = if mote.pos.y > 0.0 { ([0.96, 0.98, 1.0], 0.5) } else { ([0.62, 0.95, 1.0], 0.32) };
            let m = Mat4::from_translation(mote.pos - origin) * Mat4::from_scale(Vec3::splat(s * grow));
            self.renderer.draw_mesh(&self.spark_mesh, m, tint, 0.0, 0.8);
        }

        // Swell in front of the yeti.
        if sea_visible {
            let (lo, hi, off) = wave_tiles((-t * 1.6).rem_euclid(scene::WAVE_PERIOD) + 4.0);
            for i in lo..=hi {
                let m = Mat4::from_translation(w(
                    i as f32 * scene::WAVE_PERIOD + off,
                    -0.02 + (t * 1.6 + 1.0).sin() * 0.06,
                    2.4,
                ));
                self.renderer.draw_mesh(&self.wave_front_mesh, m, white, 0.0, 0.9);
            }
        }

        // --- translucent layers ---

        // Northern lights between the clouds and the Moon.
        let aurora_y = LANDMARKS[1].0 - 6.0;
        if cam_y + view_h > aurora_y - 12.0 && cam_y - view_h < aurora_y + 80.0 {
            let parallax = 0.8;
            let base = (cam_x * (1.0 - parallax) / scene::AURORA_PERIOD).floor();
            for n in -1..=1 {
                let x = cam_x * parallax + (base + n as f32) * scene::AURORA_PERIOD;
                self.renderer.draw_translucent(
                    &self.aurora_mesh,
                    Mat4::from_translation(w(x, aurora_y + (t * 0.7).sin() * 1.5, 0.0)),
                    white,
                    0.96,
                    0.12 + 0.03 * (t * 1.4).sin(),
                );
            }
        }

        // Shafts of moonlight slanting down through the first few metres of water.
        if cam_y - half_h < -1.0 && cam_y + half_h > -34.0 {
            let period = 9.0;
            let par = 0.7;
            let base = (cam_x * (1.0 - par) / period).floor();
            let n = (half_w / period).ceil() as i32 + 2;
            for i in -n..=n {
                let k = base + i as f32;
                let x = cam_x * par + k * period + (k * 12.9898).sin() * 3.0;
                let width = 0.8 + ((k * 7.31).sin() * 0.5 + 0.5) * 1.6;
                let m = Mat4::from_translation(w(x, -15.0, -2.0))
                    * Mat4::from_rotation_z(0.22)
                    * Mat4::from_scale(Vec3::new(width, 31.0, 1.0));
                let a = 0.035 + 0.02 * (t * 0.8 + k).sin();
                self.renderer
                    .draw_translucent(&self.quad_mesh, m, [0.55, 0.95, 1.0], 1.0, a);
            }
        }

        // The water itself, in front of everything that is under it.
        if cam_y - half_h < 0.5 {
            let m = Mat4::from_translation(w(cam_x, -400.0, 3.0))
                * Mat4::from_scale(Vec3::new(2.0 * half_w + 60.0, 800.0, 1.0));
            self.renderer
                .draw_translucent(&self.quad_mesh, m, [0.10, 0.46, 0.66], 0.9, 0.26);
        }

        // Ripples where the board has gone through the surface.
        for r in &self.ripples {
            let age = 1.0 - r.ttl / 0.7;
            let s = r.size * (0.4 + 1.6 * age);
            let m = Mat4::from_translation(w(r.pos.x, 0.05, 2.6))
                * Mat4::from_scale(Vec3::new(s, s * 0.22, 1.0));
            self.renderer
                .draw_translucent(&self.ring_mesh, m, [0.95, 1.0, 1.0], 1.0, 0.7 * (1.0 - age));
        }

        // Halo while a flip is being thrown.
        if in_air && running && (self.sim.spinning || self.flash > 0.05) {
            let s = (2.3 + 0.5 * self.flash) * grow;
            let m = Mat4::from_translation(w(yeti.x, yeti.y, 0.3))
                * Mat4::from_rotation_z(heading)
                * Mat4::from_scale(Vec3::splat(s));
            let a = if self.sim.spinning { 0.35 } else { 0.5 * self.flash };
            self.renderer
                .draw_translucent(&self.ring_mesh, m, streak_col, 1.0, a);
        }

        view_proj
    }
}

const YETI_SCALE: f32 = 1.4;

/// Gravity on spray droplets (a touch heavier than the sim's so splashes read as water).
const GRAVITY_FX: f32 = 16.0;

fn load_u32(window: &Window, key: &str) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(key).ok()??.parse::<u32>().ok()
}

fn save_u32(window: &Window, key: &str, val: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(key, &val.to_string());
    }
}

pub fn run() -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "no global window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "window has no document".to_string())?;
    let canvas = document
        .get_element_by_id("game-canvas")
        .ok_or_else(|| "missing #game-canvas element".to_string())?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| "#game-canvas is not an HTMLCanvasElement".to_string())?;

    let state = Rc::new(RefCell::new(AppState::new(window.clone(), canvas.clone())?));
    let perf = window.performance();
    let now_ms = {
        let perf = perf.clone();
        move || perf.as_ref().map(|p| p.now()).unwrap_or(0.0)
    };

    // Anywhere on the picture works too: left half is the left bar, right half the right.
    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let canvas_ref = canvas.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() != 0 {
                return;
            }
            let w = canvas_ref.client_width().max(1) as f32;
            let bar = if (ev.client_x() as f32) < w * 0.5 { Bar::Back } else { Bar::Front };
            st.borrow_mut().tap(bar, now_ms());
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }

    for (id, bar) in [("surf-bar-back", Bar::Back), ("surf-bar-front", Bar::Front)] {
        if let Some(el) = document.get_element_by_id(id) {
            let st = Rc::clone(&state);
            let now_ms = now_ms.clone();
            let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
                ev.prevent_default();
                ev.stop_propagation();
                st.borrow_mut().tap(bar, now_ms());
            });
            el.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
                .map_err(|e| format!("{id} bind failed: {e:?}"))?;
            cb.forget();
        }
    }

    {
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            ev.prevent_default();
        });
        canvas
            .add_event_listener_with_callback("contextmenu", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("contextmenu bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_down(&ev, now_ms());
        });
        window
            .add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keydown bind failed: {e:?}"))?;
        cb.forget();
    }

    let bind_button = |id: &str, action: fn(&mut AppState)| -> Result<(), String> {
        if let Some(btn) = document.get_element_by_id(id) {
            let st = Rc::clone(&state);
            let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if let Some(el) = &btn_el {
                    let _ = el.blur();
                }
                action(&mut st.borrow_mut());
            });
            btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
                .map_err(|e| format!("{id} bind failed: {e:?}"))?;
            cb.forget();
        }
        Ok(())
    };
    bind_button("btn-reset", AppState::restart)?;
    bind_button("btn-mute", AppState::toggle_mute)?;
    bind_button("btn-alley", AppState::cycle_scheme)?;

    let raf_cell: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let raf_clone = Rc::clone(&raf_cell);
    let win_loop = window.clone();
    let st_loop = Rc::clone(&state);

    *raf_cell.borrow_mut() = Some(Closure::new(move |t_ms: f64| {
        st_loop.borrow_mut().frame(t_ms);
        if let Some(cb) = raf_clone.borrow().as_ref() {
            let _ = win_loop.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));

    if let Some(cb) = raf_cell.borrow().as_ref() {
        window
            .request_animation_frame(cb.as_ref().unchecked_ref())
            .map_err(|e| format!("requestAnimationFrame failed: {e:?}"))?;
    }

    Ok(())
}
