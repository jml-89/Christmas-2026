use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::scene;
use crate::sim::{HeistEvent, HeistSim, Phase, sack_visual_radius};
use crate::world::{
    GIFT_STYLES, GiftKind, SNOW_Y, StarKind, altitude_multiplier, altitude_zone_name,
};

const BEST_KEY: &str = "yeti-heist-sky-best";
const BEST_ALT_KEY: &str = "yeti-heist-sky-best-alt";
/// The yeti is drawn larger than life so it reads crisply against the open alpine sky.
const YETI_SCALE: f32 = 1.5;
/// Press-and-hold longer than this (ms) releases the rope on button-up; shorter taps toggle.
const HOLD_RELEASE_MS: f64 = 200.0;

struct SnowParticle {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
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
}

/// A present tumbling out of the sack when the snowplow hits (purely cosmetic).
struct Debris {
    pos: Vec3,
    vel: Vec3,
    radius: f32,
    style: usize,
    spin: f32,
    ttl: f32,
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
}

const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.84, 0.22],
    [0.20, 0.94, 0.56],
    [0.42, 0.90, 1.0],
    [1.0, 0.98, 0.92],
];
const AURORA_SPARKS: [[f32; 3]; 3] = [
    [0.35, 1.0, 0.82],
    [0.52, 0.86, 1.0],
    [1.0, 0.92, 0.52],
];
const SNOW_PUFF: [[f32; 3]; 2] = [[0.95, 0.98, 1.0], [0.78, 0.88, 1.0]];

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    yeti_mesh: GpuMesh,
    sack_mesh: GpuMesh,
    rope_mesh: GpuMesh,
    star_mesh: GpuMesh,
    boost_star_mesh: GpuMesh,
    reticle_mesh: GpuMesh,
    gift_meshes: Vec<GpuMesh>,
    start_peak_mesh: GpuMesh,
    snow_floor_mesh: GpuMesh,
    snowplow_mesh: GpuMesh,
    snowplow_glow_mesh: GpuMesh,
    headlight_beam_mesh: GpuMesh,
    clouds_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    sky_mesh: GpuMesh,
    mountain_mesh: GpuMesh,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,

    sim: HeistSim,
    best: Option<u32>,
    best_alt: Option<u32>,
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    hook_press_ms: Option<f64>,
    last_time_ms: Option<f64>,
    over_at_ms: f64,
    time: f32,

    cam_x: f32,
    cam_y: f32,
    cam_shake: f32,
    yeti_angle: f32,
    hook_flash: f32,
    cam_zoom: f32,
    fov_kick: f32,
    wobble: f32,
    wobble_v: f32,
    streak_timer: f32,
    plow_spray_timer: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    debris: Vec<Debris>,
    popups: Vec<Popup>,
    fx_rng: Rng,

    last_hud_pins: String,
    last_hud_status: String,
    last_popups_html: String,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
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

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            popups: get_el("hud-bubbles"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(alley_btn) = get_el("btn-alley") {
            let _ = alley_btn.set_attribute("style", "display:none");
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Heist results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;

        let mut gift_meshes = Vec::with_capacity(GIFT_STYLES as usize);
        for style in 0..GIFT_STYLES as usize {
            gift_meshes.push(renderer.upload_mesh(&scene::build_gift(style))?);
        }

        let mut snow_rng = Rng::new(2026_1224);
        let mut snow = Vec::with_capacity(180);
        for _ in 0..180 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-34.0, 34.0),
                    snow_rng.range_f32(1.0, 36.0),
                    snow_rng.range_f32(-10.0, 10.0),
                ),
                fall_speed: snow_rng.range_f32(0.8, 2.0),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let seed = seed_from_clock(&window);
        let sim = HeistSim::new(seed);
        let best = load_u32(&window, BEST_KEY);
        let best_alt = load_u32(&window, BEST_ALT_KEY);

        Ok(Self {
            yeti_mesh: renderer.upload_mesh(&scene::build_yeti())?,
            sack_mesh: renderer.upload_mesh(&scene::build_sack())?,
            rope_mesh: renderer.upload_mesh(&scene::build_rope())?,
            star_mesh: renderer.upload_mesh(&scene::build_star())?,
            boost_star_mesh: renderer.upload_mesh(&scene::build_boost_star())?,
            reticle_mesh: renderer.upload_mesh(&scene::build_reticle())?,
            start_peak_mesh: renderer.upload_mesh(&scene::build_start_peak())?,
            snow_floor_mesh: renderer.upload_mesh(&scene::build_snow_floor())?,
            snowplow_mesh: renderer.upload_mesh(&scene::build_snowplow())?,
            snowplow_glow_mesh: renderer.upload_mesh(&scene::build_snowplow_glow())?,
            headlight_beam_mesh: renderer.upload_mesh(&scene::build_headlight_beam())?,
            clouds_mesh: renderer.upload_mesh(&scene::build_clouds())?,
            aurora_mesh: renderer.upload_mesh(&scene::build_aurora())?,
            sky_mesh: renderer.upload_mesh(&scene::build_sky())?,
            mountain_mesh: renderer.upload_mesh(&scene::build_mountains())?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            gift_meshes,
            cam_x: sim.yeti.pos.x + 8.0,
            cam_y: sim.yeti.pos.y + 4.0,
            sim,
            best,
            best_alt,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            hook_press_ms: None,
            last_time_ms: None,
            over_at_ms: 0.0,
            time: 0.0,
            cam_shake: 0.0,
            yeti_angle: 0.0,
            hook_flash: 0.0,
            cam_zoom: 0.0,
            fov_kick: 0.0,
            wobble: 0.0,
            wobble_v: 0.0,
            streak_timer: 0.0,
            plow_spray_timer: 0.0,
            snow,
            sparks: Vec::with_capacity(260),
            debris: Vec::new(),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_777),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
        })
    }

    fn restart(&mut self) {
        self.sim = HeistSim::new(seed_from_clock(&self.window));
        self.cam_x = self.sim.yeti.pos.x + 8.0;
        self.cam_y = self.sim.yeti.pos.y + 4.0;
        self.cam_shake = 0.0;
        self.yeti_angle = 0.0;
        self.cam_zoom = 0.0;
        self.fov_kick = 0.0;
        self.wobble = 0.0;
        self.wobble_v = 0.0;
        self.hook_press_ms = None;
        self.new_best = false;
        self.sparks.clear();
        self.debris.clear();
        self.popups.clear();
        self.timestep.reset();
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

    fn handle_primary_down(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 55.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();

        match self.sim.phase {
            Phase::Ready | Phase::Playing => {
                if self.sim.rope.is_some() {
                    self.hook_press_ms = None;
                    self.sim.release();
                } else if self.sim.hook() {
                    self.hook_press_ms = Some(now_ms);
                }
            }
            Phase::Stuck => {}
            Phase::Over => {
                if now_ms - self.over_at_ms > 850.0 {
                    self.restart();
                    self.audio.play_meter_lock(0);
                }
            }
        }
    }

    fn handle_primary_up(&mut self, now_ms: f64) {
        if let Some(press_ms) = self.hook_press_ms.take() {
            if now_ms - press_ms >= HOLD_RELEASE_MS
                && self.sim.phase == Phase::Playing
                && self.sim.rope.is_some()
            {
                self.sim.release();
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() {
            return;
        }
        match ev.key().as_str() {
            " " | "Enter" | "ArrowUp" | "ArrowDown" => {
                ev.prevent_default();
                self.handle_primary_down(now_ms);
            }
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn on_key_up(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        match ev.key().as_str() {
            " " | "Enter" | "ArrowUp" | "ArrowDown" => {
                self.handle_primary_up(now_ms);
            }
            _ => {}
        }
    }

    fn spawn_sparks(
        &mut self,
        origin: Vec3,
        count: usize,
        palette: &[[f32; 3]],
        speed: f32,
        up_bias: f32,
        gravity: f32,
    ) {
        for i in 0..count {
            if self.sparks.len() >= 280 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.45, 1.15);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(
                    ang.cos() * spd,
                    ang.sin().abs() * spd + up_bias,
                    self.fx_rng.range_f32(-1.0, 1.0) * spd * 0.5,
                ),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.65, 1.45),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn spawn_debris(&mut self, origin: Vec2, count: usize) {
        let kinds = [GiftKind::Small, GiftKind::Medium, GiftKind::Big];
        for i in 0..count.min(18) {
            if self.debris.len() >= 40 {
                self.debris.remove(0);
            }
            let kind = kinds[i % kinds.len()];
            let vel = Vec3::new(
                self.fx_rng.range_f32(4.0, 18.0),
                self.fx_rng.range_f32(6.0, 14.0),
                self.fx_rng.range_f32(-2.5, 4.0),
            );
            self.debris.push(Debris {
                pos: Vec3::new(origin.x, origin.y + 0.5, 0.2),
                vel,
                radius: kind.radius() * 0.85,
                style: (self.fx_rng.next_u64() % GIFT_STYLES as u64) as usize,
                spin: self.fx_rng.range_f32(-10.0, 10.0),
                ttl: 3.2,
            });
        }
    }

    fn push_popup(&mut self, pos: Vec3, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 8 {
            self.popups.remove(0);
        }
        self.popups.push(Popup {
            pos,
            html,
            class,
            ttl,
            max_ttl: ttl,
        });
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                HeistEvent::Hooked {
                    anchor,
                    kind,
                    stretch,
                } => {
                    self.audio.play_meter_lock(if kind == StarKind::Boost { 2 } else { 1 });
                    if stretch > 1.2 || kind == StarKind::Boost {
                        self.audio
                            .play_bumper_boing((stretch / 6.0).clamp(0.3, 1.0));
                    }
                    self.hook_flash = 1.0;
                    self.wobble_v += 2.6 + stretch * 0.7;
                    let pal: &[[f32; 3]] = if kind == StarKind::Boost {
                        &AURORA_SPARKS
                    } else {
                        &[[1.0, 0.92, 0.50], [1.0, 1.0, 0.92]]
                    };
                    self.spawn_sparks(
                        Vec3::new(anchor.x, anchor.y, 0.0),
                        10 + (stretch * 2.0) as usize,
                        pal,
                        3.4,
                        0.5,
                        4.0,
                    );
                }
                HeistEvent::Released {
                    flow,
                    speed,
                    boosted,
                    vertical,
                } => {
                    self.audio.play_boost_whoosh();
                    if flow > 0 {
                        self.audio.play_ramp_launch();
                        if boosted {
                            self.audio.play_catapult_launch();
                        }
                        self.wobble_v += if boosted { 5.8 } else { 4.2 };
                        self.fov_kick = (self.fov_kick + if boosted { 0.9 } else { 0.6 }).min(1.1);
                        let p = Vec3::new(self.sim.yeti.pos.x, self.sim.yeti.pos.y, 0.0);
                        self.spawn_sparks(
                            p,
                            12 + (flow as usize * 3).min(20),
                            if boosted {
                                &AURORA_SPARKS
                            } else {
                                &[[0.6, 0.95, 1.0], [1.0, 1.0, 1.0], [1.0, 0.9, 0.5]]
                            },
                            5.8,
                            0.7,
                            2.5,
                        );
                        let label = if boosted {
                            format!("Comet Boost ×{flow}!")
                        } else if vertical {
                            format!("Sky Launch ×{flow}!")
                        } else {
                            match flow {
                                1 => "Fling!".to_string(),
                                2 => "Double fling!".to_string(),
                                n => format!("Fling ×{n}!"),
                            }
                        };
                        self.push_popup(
                            p + Vec3::Y * 1.8,
                            format!("{label}<small>{speed:.0} m/s</small>"),
                            if boosted || flow >= 3 {
                                "score-pop tone-big"
                            } else {
                                "score-pop"
                            },
                            0.95,
                        );
                    }
                }
                HeistEvent::RopeSnapped { anchor } => {
                    self.audio.play_wood_thump(0.5);
                    self.spawn_sparks(
                        Vec3::new(anchor.x, anchor.y, 0.0),
                        14,
                        &[[1.0, 0.45, 0.2], [1.0, 0.85, 0.35]],
                        4.2,
                        0.4,
                        6.0,
                    );
                    self.push_popup(
                        Vec3::new(anchor.x, anchor.y + 1.0, 0.0),
                        "Star fizzled!".to_string(),
                        "score-pop tone-miss",
                        1.0,
                    );
                }
                HeistEvent::Whiff => self.audio.play_meter_lock(0),
                HeistEvent::Collected {
                    pos,
                    kind,
                    points,
                    mult,
                    combo,
                    ..
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    self.audio.play_chimney_chime(
                        combo.saturating_sub(1).min(7),
                        kind == GiftKind::Big || mult >= 3,
                    );
                    let count = match kind {
                        GiftKind::Small => 8,
                        GiftKind::Medium => 14,
                        GiftKind::Big => 24,
                    };
                    self.spawn_sparks(p, count, &CONFETTI, 4.5, 2.0, 7.5);
                    let class = if kind == GiftKind::Big || mult >= 4 {
                        "score-pop tone-big"
                    } else {
                        "score-pop"
                    };
                    let detail = if combo >= 4 {
                        format!("<small>×{mult} sky • stream {combo}!</small>")
                    } else if mult >= 2 {
                        format!("<small>×{mult} sky</small>")
                    } else {
                        String::new()
                    };
                    self.push_popup(p + Vec3::Y * 0.7, format!("+{points}{detail}"), class, 0.95);
                }
                HeistEvent::ZoneReached {
                    pos,
                    mult,
                    name,
                    bonus,
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    self.audio.play_fanfare(FanfareKind::Spare);
                    self.spawn_sparks(p, 28, &AURORA_SPARKS, 7.0, 2.5, 2.5);
                    self.fov_kick = 0.8;
                    self.push_popup(
                        p + Vec3::Y * 2.4,
                        format!("{name}! ×{mult}<small>+{bonus} altitude bonus</small>"),
                        "score-pop tone-big",
                        1.6,
                    );
                }
                HeistEvent::StuckInSnow { pos } => {
                    self.hook_press_ms = None;
                    let p = Vec3::new(pos.x, pos.y + 0.3, 0.0);
                    self.audio.play_snow_plop();
                    self.audio.play_wood_thump(0.85);
                    self.audio.play_elf_panic(-0.8);
                    self.spawn_sparks(p, 26, &SNOW_PUFF, 6.0, 3.2, 12.0);
                    self.cam_shake = 0.22;
                    self.push_popup(
                        p + Vec3::Y * 2.1,
                        "Stuck in the snow!<small>Uh oh — incoming plow!</small>".to_string(),
                        "score-pop tone-miss",
                        1.3,
                    );
                }
                HeistEvent::RunOver { pos } => {
                    self.over_at_ms = now_ms;
                    let score = self.sim.score;
                    let alt = self.sim.max_altitude.round() as u32;
                    self.new_best = score > 0 && self.best.map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best = Some(score);
                        save_u32(&self.window, BEST_KEY, score);
                    }
                    if self.best_alt.map(|a| alt > a).unwrap_or(true) {
                        self.best_alt = Some(alt);
                        save_u32(&self.window, BEST_ALT_KEY, alt);
                    }

                    self.audio.play_explosion();
                    self.audio.play_elf_panic(-0.4);
                    self.audio.play_fanfare(if self.new_best {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Gutter
                    });

                    let p = Vec3::new(pos.x, pos.y + 0.5, 0.0);
                    self.spawn_sparks(p, 38, &SNOW_PUFF, 9.0, 5.5, 11.0);
                    self.spawn_sparks(p + Vec3::Y * 0.5, 22, &CONFETTI, 7.5, 5.0, 9.0);
                    self.spawn_debris(pos, (self.sim.gifts_collected as usize).clamp(4, 16));
                    self.cam_shake = 0.34;
                    self.push_popup(
                        p + Vec3::new(3.0, 2.8, 0.0),
                        "PLOWED!<small>Snowplowed!</small>".to_string(),
                        "score-pop tone-miss",
                        1.5,
                    );
                    self.show_results();
                }
            }
        }
    }

    fn show_results(&self) {
        let Some(el) = &self.hud.results else { return };
        let zone = altitude_zone_name(self.sim.max_altitude);
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best sky heist!</div>".to_string()
        } else {
            match self.best {
                Some(b) => format!("<div>Best score: {b} • Best peak: {} m</div>", self.best_alt.unwrap_or(0)),
                None => String::new(),
            }
        };
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div>Stuck in the snow — plowed flat by the North Pole Snowplow!</div>\
             <div class=\"result-score\">Score {} • Peak {:.0} m ({zone})</div>\
             {best_line}\
             <div>Top speed {:.0} m/s • {} presents snatched • {:.0} m soared</div>\
             <div>Best fling streak {}</div></div>",
            self.sim.score,
            self.sim.max_altitude,
            self.sim.top_speed,
            self.sim.gifts_collected,
            self.sim.distance.max(0.0),
            self.sim.best_flow,
        ));
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += raw_dt;

        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));
        self.handle_events(now_ms);

        // Yeti orientation & slapstick poses
        match self.sim.phase {
            Phase::Ready => {
                self.yeti_angle = 0.0;
            }
            Phase::Playing => {
                let target_angle = match self.sim.rope {
                    Some(r) => {
                        let up = r.anchor - self.sim.yeti.pos;
                        up.y.atan2(up.x) - FRAC_PI_2
                    }
                    None => (-self.sim.yeti.vel.x * 0.025).clamp(-0.75, 0.75),
                };
                let k = (1.0 - (-12.0 * raw_dt).exp()).clamp(0.0, 1.0);
                self.yeti_angle += (target_angle - self.yeti_angle) * k;
            }
            Phase::Stuck => {
                // Stuck headfirst in the snowbank: upside down, kicking furiously!
                self.yeti_angle = PI + (self.time * 26.0).sin() * 0.19;
            }
            Phase::Over => {
                if self.sim.yeti.vel.length() > 1.8 {
                    self.yeti_angle += raw_dt * 11.0;
                } else {
                    // Flopped sideways in a snowdrift
                    let k = (1.0 - (-6.0 * raw_dt).exp()).clamp(0.0, 1.0);
                    self.yeti_angle += (FRAC_PI_2 - self.yeti_angle) * k;
                }
            }
        }

        self.hook_flash = (self.hook_flash - raw_dt * 3.0).max(0.0);
        self.fov_kick = (self.fov_kick - raw_dt * 2.2).max(0.0);

        // Squash and stretch spring
        let speed = self.sim.yeti.vel.length();
        let playing = self.sim.phase == Phase::Playing;
        let wobble_target = if playing {
            (self.sim.rope_stretch() * 0.07 + (speed - 10.0).max(0.0) * 0.011).min(0.42)
        } else {
            0.0
        };
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            self.wobble_v += ((wobble_target - self.wobble) * 190.0 - self.wobble_v * 8.0) * h;
            self.wobble = (self.wobble + self.wobble_v * h).clamp(-0.42, 0.58);
            left -= h;
        }

        // High-speed wind & aurora streaks peeling off a ripping yeti!
        self.streak_timer -= raw_dt;
        if playing && speed > 16.0 && self.streak_timer <= 0.0 {
            self.streak_timer = (0.48 / speed).max(0.010);
            let back = -self.sim.yeti.vel / speed;
            let side = Vec2::new(-back.y, back.x) * self.fx_rng.range_f32(-0.85, 0.85);
            let at = self.sim.yeti.pos + back * 0.65 + side;
            let z = self.fx_rng.range_f32(-0.5, 0.5);
            let col = if self.sim.yeti.pos.y >= 65.0 || self.sim.flow >= 3 {
                [0.45, 1.0, 0.86]
            } else {
                [0.76, 0.92, 1.0]
            };
            self.spawn_sparks(Vec3::new(at.x, at.y, z), 1, &[col], 0.9, 0.0, 0.5);
        }

        // Rooster-tail of snow spraying off the oncoming North Pole Snowplow!
        self.plow_spray_timer -= raw_dt;
        if self.sim.plow_active && self.plow_spray_timer <= 0.0 && (self.sim.plow_x - self.cam_x).abs() < 48.0 {
            self.plow_spray_timer = 0.025;
            let spray_z = self.fx_rng.range_f32(-1.2, 1.2);
            self.spawn_sparks(
                Vec3::new(self.sim.plow_x + 2.4, SNOW_Y + 0.5, spray_z),
                2,
                &SNOW_PUFF,
                6.5,
                4.2,
                14.0,
            );
        }

        // Wrap ambient snowflakes around BOTH cam_x and cam_y so every altitude sparkles!
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (self.time * 0.8 + flake.drift_phase).sin() * 0.45 * raw_dt;
            let dy = flake.pos.y - self.cam_y;
            if dy < -20.0 {
                flake.pos.y += 42.0;
            } else if dy > 22.0 {
                flake.pos.y -= 42.0;
            }
            let dx = flake.pos.x - self.cam_x;
            if dx > 34.0 {
                flake.pos.x -= 68.0;
            } else if dx < -34.0 {
                flake.pos.x += 68.0;
            }
        }

        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0 && p.pos.y > -0.3);

        for d in &mut self.debris {
            d.ttl -= raw_dt;
            d.vel.y -= 20.0 * raw_dt;
            d.pos += d.vel * raw_dt;
            if d.pos.y < SNOW_Y + d.radius {
                d.pos.y = SNOW_Y + d.radius;
                d.vel = Vec3::new(d.vel.x * 0.55, -d.vel.y * 0.35, d.vel.z * 0.55);
                d.spin *= 0.6;
            }
        }
        self.debris.retain(|d| d.ttl > 0.0);

        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render(raw_dt);
        self.sync_popups(view_proj);
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let sim = &self.sim;
        let best_str = self
            .best
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let speed = sim.yeti.vel.length();
        let pins_text = format!(
            "Score: {} (Best: {best_str}) • Height: {:.0} m (Peak: {:.0} m) • {:.0} m/s",
            sim.score,
            sim.yeti.pos.y.max(0.0),
            sim.max_altitude,
            speed,
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match sim.phase {
            Phase::Ready => {
                "Hold or Tap (Space / Click) to hook a star — build speed & climb high!".to_string()
            }
            Phase::Playing => {
                let y = sim.yeti.pos.y;
                let mult = altitude_multiplier(y);
                let zone = altitude_zone_name(y);
                let flow = if sim.flow >= 2 {
                    format!(" • Fling ×{}", sim.flow)
                } else {
                    String::new()
                };
                let hint = if sim.rope.is_some() {
                    if sim.rope_snap_warning() > 0.25 {
                        "Star fizzling — release!"
                    } else {
                        "Release on upswing to fling higher!"
                    }
                } else if sim.target_anchor().is_some() {
                    "Tap or hold to hook"
                } else if y < 12.0 && sim.yeti.vel.y < 0.0 {
                    "Watch the snow below!"
                } else {
                    "Soaring…"
                };
                format!(
                    "{zone} ×{mult} • Presents: {}{flow} • {hint}",
                    sim.gifts_collected
                )
            }
            Phase::Stuck => "Faceplant! Here comes the North Pole Snowplow…".to_string(),
            Phase::Over => {
                if now_ms - self.over_at_ms > 850.0 {
                    "Plowed! Tap, Space, or R to launch again!".to_string()
                } else {
                    "PLOWED!".to_string()
                }
            }
        };
        if status_text != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status_text));
            }
            self.last_hud_status = status_text;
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
            let world = p.pos + Vec3::Y * (age * 1.6);
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let margin_x = (vw * 0.25).min(130.0);
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(margin_x, (vw - margin_x).max(margin_x));
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(70.0, (vh - 90.0).max(70.0));
            let opacity = (p.ttl / 0.35).clamp(0.0, 1.0);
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

    fn draw_rope(&self, a: Vec2, b: Vec2, z: f32, thickness: f32, tint: [f32; 3], emissive: f32) {
        let d = b - a;
        let len = d.length();
        if len < 0.01 {
            return;
        }
        let m = Mat4::from_translation(Vec3::new(a.x, a.y, z))
            * Mat4::from_rotation_z(d.y.atan2(d.x))
            * Mat4::from_scale(Vec3::new(len, thickness, thickness));
        self.renderer
            .draw_mesh(&self.rope_mesh, m, tint, 0.1, emissive);
    }

    fn draw_aim_line(&self, a: Vec2, b: Vec2) {
        let d = b - a;
        let len = d.length();
        if len < 0.5 {
            return;
        }
        // Subtle translucent starlight thread so 2D star targeting is crystal-clear.
        let m = Mat4::from_translation(Vec3::new(a.x, a.y, 0.25))
            * Mat4::from_rotation_z(d.y.atan2(d.x))
            * Mat4::from_scale(Vec3::new(len, 0.45, 0.45));
        self.renderer
            .draw_translucent(&self.rope_mesh, m, [0.45, 1.0, 0.80], 0.95, 0.24);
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
        let yeti = self.sim.yeti.pos;
        let sack = self.sim.sack.pos;
        let vel = self.sim.yeti.vel;
        let aspect = (target_w as f32) / (target_h.max(1) as f32);

        // Dynamic 2D momentum camera: widens FOV & gently pulls back at high speed/altitude
        // while staying crisp inside the engine's fog depth curve.
        let slow_k = (1.0 - (-2.6 * raw_dt).exp()).clamp(0.0, 1.0);
        let zoom_target = match self.sim.phase {
            Phase::Playing => (((vel.length() - 9.0) / 24.0)
                + ((yeti.y - 24.0) / 95.0).clamp(0.0, 0.42))
            .clamp(0.0, 1.0),
            Phase::Ready => 0.12,
            Phase::Stuck | Phase::Over => 0.0,
        };
        self.cam_zoom += (zoom_target - self.cam_zoom) * slow_k;

        let portrait_fov = if aspect < 1.0 {
            ((1.0 - aspect) * 14.0).min(10.0)
        } else {
            0.0
        };
        let fov = (52.0 + 13.0 * self.cam_zoom + 5.0 * self.fov_kick + portrait_fov).to_radians();
        let base_dist = if matches!(self.sim.phase, Phase::Stuck | Phase::Over) {
            21.5
        } else {
            24.5 + 6.0 * self.cam_zoom
        };
        let dist = (base_dist * (1.35 / aspect).clamp(1.0, 1.38)).min(34.0);
        let half_w = dist * (fov * 0.5).tan() * aspect;
        let half_h = dist * (fov * 0.5).tan();

        let (desired_x, desired_y) = match self.sim.phase {
            Phase::Ready => (yeti.x + (half_w * 0.34).min(10.0), yeti.y + 4.5),
            Phase::Playing => {
                let lead_x = (vel.x * 0.16).clamp(-2.0, 5.5);
                let lead_y = (vel.y * 0.16).clamp(-4.5, 5.5);
                (
                    yeti.x + (half_w * 0.30).min(8.5) + lead_x,
                    (yeti.y + lead_y).max(9.0),
                )
            }
            Phase::Stuck => {
                // Frame both the upside-down kicking yeti AND the incoming snowplow on the left!
                (yeti.x - 4.5, 6.2)
            }
            Phase::Over => (yeti.x, 6.8),
        };
        let follow_k = (1.0 - (-5.0 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_x += (desired_x - self.cam_x) * follow_k;
        self.cam_y += (desired_y - self.cam_y) * follow_k;

        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        let cam_x = self.cam_x;
        let cam_y = self.cam_y;
        let cam_pos = Vec3::new(cam_x, cam_y + 1.2, dist) + shake;
        let cam_target = Vec3::new(cam_x, cam_y, 0.0) + shake * 0.4;
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.1, 220.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let target = self.sim.target_anchor();

        // Altitude-reactive night sky palette: Valley twilight -> Deep Midnight -> Cosmic Aurora!
        let mid_t = ((cam_y - 14.0) / 36.0).clamp(0.0, 1.0);
        let hi_t = ((cam_y - 50.0) / 48.0).clamp(0.0, 1.0);
        let clear_color = lerp3(
            lerp3([0.045, 0.08, 0.20], [0.02, 0.045, 0.14], mid_t),
            [0.015, 0.055, 0.13],
            hi_t,
        );
        let fog_color = lerp3(
            lerp3([0.07, 0.12, 0.27], [0.035, 0.075, 0.20], mid_t),
            [0.03, 0.11, 0.21],
            hi_t,
        );
        let sky_color = lerp3(
            lerp3([0.42, 0.58, 0.92], [0.34, 0.56, 0.90], mid_t),
            [0.30, 0.78, 0.76],
            hi_t,
        );

        // Dynamic lights: active/target star, oncoming snowplow headlights, yeti rim, aurora glow
        let mut point_pos = [Vec3::new(0.0, -80.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        let active_star = self
            .sim
            .rope
            .map(|r| (r.anchor, r.kind))
            .or(target.map(|a| (a.pos, a.kind)));
        if let Some((l, kind)) = active_star {
            point_pos[0] = Vec3::new(l.x, l.y, 2.0);
            point_col[0] = if kind == StarKind::Boost {
                [0.45, 1.15, 1.05]
            } else {
                [1.15, 0.88, 0.42]
            };
        }
        if self.sim.plow_active {
            point_pos[1] = Vec3::new(self.sim.plow_x + 3.2, SNOW_Y + 1.8, 2.0);
            point_col[1] = [1.4, 1.15, 0.55];
        }
        point_pos[2] = Vec3::new(yeti.x, yeti.y + 0.8, 3.2);
        point_col[2] = [0.42, 0.54, 0.85];
        if hi_t > 0.05 {
            point_pos[3] = Vec3::new(cam_x, cam_y + 12.0, -4.0);
            point_col[3] = [0.18 * hi_t, 0.75 * hi_t, 0.55 * hi_t];
        }

        let env = LightingEnv {
            clear_color,
            fog_color,
            light_dir: Vec3::new(-0.34, 0.80, 0.54).normalize(),
            key_color: [0.88, 0.94, 1.05],
            sky_color,
            ground_color: [0.22, 0.28, 0.46],
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        // 1. Deep sky moon & stars glued to camera
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        self.renderer.draw_mesh(
            &self.sky_mesh,
            Mat4::from_translation(Vec3::new(cam_x, cam_y * 0.92, 0.0)),
            [twinkle, twinkle, twinkle],
            0.0,
            1.0,
        );

        // 2. Distant alpine mountain range & valley floor (visible down low or plummeting)
        if cam_y < 52.0 {
            let parallax = 0.82;
            let base = (cam_x * (1.0 - parallax) / scene::MOUNTAIN_PERIOD).floor();
            for n in -2..=2 {
                let x = cam_x * parallax + (base + n as f32) * scene::MOUNTAIN_PERIOD;
                self.renderer.draw_mesh(
                    &self.mountain_mesh,
                    Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
                    white,
                    0.05,
                    0.04,
                );
            }
            self.renderer.draw_mesh(
                &self.snow_floor_mesh,
                Mat4::from_translation(Vec3::new(cam_x, SNOW_Y, 0.0)),
                white,
                0.22,
                0.06,
            );
        }

        // 3. Starting snowy mountain peak at x = 0
        if (0.0 - cam_x).abs() < half_w + 18.0 && cam_y < 42.0 {
            self.renderer
                .draw_mesh(&self.start_peak_mesh, Mat4::IDENTITY, white, 0.18, 0.04);
        }

        // 4. Drifting low-poly Cloud Deck (y ~ 24..48)
        if cam_y > 8.0 && cam_y < 88.0 {
            let cloud_parallax = 0.62;
            let drift = t * 0.7;
            let base = ((cam_x * (1.0 - cloud_parallax) - drift) / scene::CLOUD_PERIOD).floor();
            for n in -2..=2 {
                let x = cam_x * cloud_parallax + drift + (base + n as f32) * scene::CLOUD_PERIOD;
                self.renderer.draw_mesh(
                    &self.clouds_mesh,
                    Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
                    [0.85, 0.90, 1.0],
                    0.05,
                    0.12,
                );
            }
        }

        // 5. Floating Sky Stars (Normal Golden + Super Comet Boost Stars!)
        let visible = |p: Vec2| {
            (p.x - cam_x).abs() < half_w + 14.0 && (p.y - cam_y).abs() < half_h + 14.0
        };
        let hooked_id = self.sim.rope.map(|r| r.anchor_id);
        let warn = self.sim.rope_snap_warning();
        for a in &self.sim.world.anchors {
            if !visible(a.pos) {
                continue;
            }
            let at = Vec3::new(a.pos.x, a.pos.y, 0.0);
            let is_target = target.map(|x| x.id) == Some(a.id);
            let is_hooked = hooked_id == Some(a.id);
            let is_boost = a.kind == StarKind::Boost;

            let pulse = if is_hooked {
                1.48 + self.hook_flash * 0.6
            } else if is_target {
                1.28 + 0.18 * (t * 9.0).sin()
            } else if is_boost {
                1.12 + 0.12 * (t * 4.5 + a.id as f32).sin()
            } else {
                0.98 + 0.08 * (t * 2.4 + a.id as f32).sin()
            };

            let spin = if is_boost {
                t * 1.1 + a.id as f32
            } else {
                (t * 0.7 + a.id as f32).sin() * 0.28
            };
            let tint = if is_hooked && warn > 0.0 {
                let fl = 0.5 + 0.5 * (t * 24.0).sin();
                lerp3(white, [1.0, 0.32, 0.18], warn * (0.5 + 0.5 * fl))
            } else {
                white
            };
            let m = Mat4::from_translation(at)
                * Mat4::from_rotation_z(spin)
                * Mat4::from_scale(Vec3::splat(pulse));
            let mesh = if is_boost {
                &self.boost_star_mesh
            } else {
                &self.star_mesh
            };
            self.renderer.draw_mesh(mesh, m, tint, 0.25, 0.94);
        }

        // 6. High-Altitude Present Streams (bright, crisp, gently spinning in the dark sky!)
        for g in &self.sim.world.gifts {
            if !visible(g.pos) {
                continue;
            }
            let bob = (t * 2.2 + g.id as f32 * 0.7).sin() * 0.18;
            let at = Vec3::new(g.pos.x, g.pos.y + bob, 0.0);
            let r = g.kind.radius();
            let yaw = t * 1.4 + g.id as f32 * 0.8;
            let tilt = (t * 1.7 + g.id as f32).sin() * 0.22;
            let m = Mat4::from_translation(at)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_rotation_z(tilt)
                * Mat4::from_scale(Vec3::splat(r));
            let mesh = &self.gift_meshes[g.style as usize % self.gift_meshes.len()];
            let glow = if g.kind == GiftKind::Big {
                0.62 + 0.14 * (t * 4.5 + g.id as f32).sin()
            } else {
                0.48 + 0.10 * (t * 3.2 + g.id as f32).sin()
            };
            self.renderer.draw_mesh(mesh, m, white, 0.55, glow);
        }

        // 7. North Pole Snowplow (barrels in along the snowbank when you crash!)
        if self.sim.plow_active && (self.sim.plow_x - cam_x).abs() < half_w + 18.0 {
            let bounce = (t * 28.0).sin().abs() * 0.07;
            let m = Mat4::from_translation(Vec3::new(self.sim.plow_x, SNOW_Y + bounce, 0.0));
            self.renderer
                .draw_mesh(&self.snowplow_mesh, m, white, 0.35, 0.08);
            let flash = 0.85 + 0.35 * (t * 18.0).sin();
            self.renderer.draw_mesh(
                &self.snowplow_glow_mesh,
                m,
                [flash, flash, flash],
                0.0,
                1.0,
            );
        }

        // 8. Ropes, Yeti & Trusty Heist Sack
        let up = Vec2::new(-self.yeti_angle.sin(), self.yeti_angle.cos());
        let tall = 1.0 + self.wobble;
        let wide = 1.0 / tall.max(0.45).sqrt();
        let paw = yeti + up * (0.95 * YETI_SCALE * tall);

        if let Some(r) = self.sim.rope {
            let strain = (self.sim.rope_stretch() / 4.5).clamp(0.0, 1.0);
            let base_tint = if r.kind == StarKind::Boost {
                [0.45, 0.98, 0.92]
            } else {
                [0.98, 0.88 - 0.45 * strain, 0.58 - 0.45 * strain]
            };
            let tint = if warn > 0.0 {
                lerp3(base_tint, [1.0, 0.25, 0.15], warn)
            } else {
                base_tint
            };
            let thick = 1.18 - 0.50 * strain;
            let glow = 0.45 + 0.45 * strain;
            let span = paw.distance(r.anchor);
            let slack = r.len - span;
            if slack > 0.18 {
                let sag = (r.len * r.len - span * span).max(0.0).sqrt() * 0.28;
                let mid = (paw + r.anchor) * 0.5 - Vec2::Y * sag;
                self.draw_rope(paw, mid, 0.36, thick, tint, glow);
                self.draw_rope(mid, r.anchor, 0.36, thick, tint, glow);
            } else {
                self.draw_rope(paw, r.anchor, 0.36, thick, tint, glow);
            }
        }

        // Strap to sack (hide strap once plowed apart)
        if self.sim.phase != Phase::Over {
            let strap_from = yeti - up * 0.1 - Vec2::new(up.y, -up.x) * 0.36;
            self.draw_rope(strap_from, sack, -0.3, 0.75, [0.46, 0.32, 0.17], 0.05);
        }

        let yeti_draw_y = if self.sim.phase == Phase::Stuck {
            // Sunken headfirst waist-deep in the snowbank, big feet sticking straight up!
            SNOW_Y + 0.28
        } else {
            yeti.y
        };
        let yeti_m = Mat4::from_translation(Vec3::new(yeti.x, yeti_draw_y, 0.0))
            * Mat4::from_rotation_z(self.yeti_angle)
            * Mat4::from_scale(Vec3::new(
                YETI_SCALE * wide,
                YETI_SCALE * tall,
                YETI_SCALE * wide,
            ));
        self.renderer
            .draw_mesh(&self.yeti_mesh, yeti_m, white, 0.28, 0.36);

        let to_yeti = yeti - sack;
        let sack_r = sack_visual_radius(self.sim.gifts_collected);
        let sack_m = Mat4::from_translation(Vec3::new(sack.x, sack.y, -0.3))
            * Mat4::from_rotation_z(to_yeti.y.atan2(to_yeti.x) - FRAC_PI_2)
            * Mat4::from_scale(Vec3::new(sack_r, sack_r * 0.94, sack_r));
        self.renderer
            .draw_mesh(&self.sack_mesh, sack_m, white, 0.12, 0.12);

        // 9. Tumbled presents after getting plowed
        for d in &self.debris {
            let fade = (d.ttl / 0.5).clamp(0.0, 1.0);
            let m = Mat4::from_translation(d.pos)
                * Mat4::from_rotation_z(d.spin * (3.2 - d.ttl))
                * Mat4::from_scale(Vec3::splat(d.radius * fade));
            self.renderer
                .draw_mesh(&self.gift_meshes[d.style], m, white, 0.45, 0.35);
        }

        // 10. Sparks, confetti & snow puffs
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(
                glam::EulerRot::YXZ,
                t * 7.0 + p.spin_phase,
                t * 5.0 + p.spin_phase,
                0.0,
            );
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer
                .draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.85);
        }

        // 11. Ambient snow / high-altitude starlight dust
        let flake_col = lerp3([0.96, 0.98, 1.0], [0.68, 1.0, 0.94], hi_t);
        for flake in &self.snow {
            self.renderer.draw_mesh(
                &self.snow_mesh,
                Mat4::from_translation(flake.pos),
                flake_col,
                0.0,
                0.85,
            );
        }

        // 12. Translucents: shimmering Aurora Borealis curtains, snowplow headlight beams & aim line
        if cam_y > 26.0 {
            let aurora_alpha = ((cam_y - 26.0) / 36.0).clamp(0.0, 1.0)
                * (0.20 + 0.06 * (t * 1.4).sin());
            let aurora_parallax = 0.78;
            let wave_y = (t * 0.7).sin() * 2.2;
            let base = (cam_x * (1.0 - aurora_parallax) / scene::AURORA_PERIOD).floor();
            for n in -2..=2 {
                let x = cam_x * aurora_parallax + (base + n as f32) * scene::AURORA_PERIOD;
                self.renderer.draw_translucent(
                    &self.aurora_mesh,
                    Mat4::from_translation(Vec3::new(x, wave_y, 0.0)),
                    white,
                    0.96,
                    aurora_alpha,
                );
            }
        }

        if self.sim.plow_active && (self.sim.plow_x - cam_x).abs() < half_w + 22.0 {
            let m = Mat4::from_translation(Vec3::new(self.sim.plow_x, SNOW_Y, 0.0));
            self.renderer.draw_translucent(
                &self.headlight_beam_mesh,
                m,
                [1.0, 0.96, 0.70],
                0.95,
                0.24,
            );
        }

        // 13. Targeting reticle + subtle sightline on the star a tap/hold will hook
        if let Some(a) = target {
            if matches!(self.sim.phase, Phase::Ready | Phase::Playing) {
                self.draw_aim_line(paw, a.pos);
                let col = if a.kind == StarKind::Boost {
                    [0.45, 1.0, 0.95]
                } else {
                    [0.50, 1.0, 0.72]
                };
                let m = Mat4::from_translation(Vec3::new(a.pos.x, a.pos.y, 0.4))
                    * Mat4::from_rotation_z(t * 2.5)
                    * Mat4::from_scale(Vec3::splat(1.0 + 0.1 * (t * 9.0).sin()));
                self.renderer.draw_overlay(&self.reticle_mesh, m, col, 0.96);
            }
        }

        view_proj
    }
}

fn seed_from_clock(window: &Window) -> u64 {
    let ms = window.performance().map(|p| p.now()).unwrap_or(0.0);
    let wall = js_sys::Date::now();
    ((wall as u64) ^ ((ms * 1000.0) as u64).rotate_left(17)) | 1
}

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

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 0 {
                st.borrow_mut().handle_primary_down(now_ms());
            }
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if ev.button() == 0 {
                st.borrow_mut().handle_primary_up(now_ms());
            }
        });
        window
            .add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerup bind failed: {e:?}"))?;
        window
            .add_event_listener_with_callback("pointercancel", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointercancel bind failed: {e:?}"))?;
        cb.forget();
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

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_up(&ev, now_ms());
        });
        window
            .add_event_listener_with_callback("keyup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keyup bind failed: {e:?}"))?;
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
