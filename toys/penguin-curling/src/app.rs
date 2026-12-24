use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, Event, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::ai::Planner;
use crate::controls::{DeliveryCeremony, MeterStage, ThrowMeter, hack_ready_pose};
use crate::flow::{MatchFlow, Mode};
use crate::scene::{self, team_color, to_world};
use crate::sim::{
    BACK_Y, BodyKind, CurlEvent, CurlingSim, EndResult, HOG_Y, HOUSE_R, ICE_COLS, ICE_ROWS,
    IceSheet, OutReason, Phase, PreviewOutcome, REGULATION_ENDS, SHEET_HALF_W, STONES_PER_TEAM,
    STONE_R, Shot, TEE_Y, Team,
};

const MODE_KEY: &str = "penguin-curling.mode";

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

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

/// A penguin or snowman that has just left play, tumbling off into the snowbank.
struct Ghost {
    kind: BodyKind,
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    spin: f32,
    ttl: f32,
    max_ttl: f32,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    mode_btn: Option<HtmlElement>,
    cam_btn: Option<HtmlElement>,
    curl_pads: Option<HtmlElement>,
    curl_left: Option<HtmlElement>,
    curl_right: Option<HtmlElement>,
    board: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
    reset_btn: Option<HtmlElement>,
    rim: Option<HtmlElement>,
    menu: Option<HtmlElement>,
    handoff: Option<HtmlElement>,
}

struct Meshes {
    ice: GpuMesh,
    markings: GpuMesh,
    surroundings: GpuMesh,
    sky: GpuMesh,
    aurora: GpuMesh,
    sliders: [GpuMesh; 2],
    curlers: [GpuMesh; 2],
    standing: [GpuMesh; 2],
    brooms: [GpuMesh; 2],
    snowman: GpuMesh,
    dash: GpuMesh,
    ring: GpuMesh,
    slick: GpuMesh,
    glow: GpuMesh,
    snow: GpuMesh,
    spark: GpuMesh,
}

const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const ICE_CHIPS: [[f32; 3]; 2] = [[0.95, 0.98, 1.0], [0.70, 0.90, 1.0]];
const TEAM_CSS: [&str; 2] = ["#ff8a92", "#8cc6ff"];

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,
    meshes: Meshes,

    sim: CurlingSim,
    meter: ThrowMeter,
    ceremony: DeliveryCeremony,
    mode: Mode,
    flow: MatchFlow,
    planner: Option<Planner>,
    think_t: f32,
    plan_seed: u64,
    record: [u32; 3],

    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    phase_at_ms: f64,
    clock: f32,

    cam_pos: Vec3,
    cam_target: Vec3,
    cam_shake: f32,
    house_peek_toggle: bool,
    house_peek_hold: bool,
    cheer: [f32; 2],
    sweep_strokes: u32,
    scrub_clock: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    ghosts: Vec<Ghost>,
    fx_rng: Rng,

    last_hud_pins: String,
    last_hud_status: String,
    last_status_class: String,
    last_board_html: String,
    last_board_interactive: bool,
    last_popups_html: String,
    last_aiming_ui: Option<bool>,
    last_cam_btn_state: Option<(bool, bool)>,
    last_curl: f32,
    last_rim_class: String,
    last_menu_html: String,
    last_menu_open: bool,
    last_handoff_html: String,
    last_handoff_open: bool,
    /// Narrow (phone) layout: shorter top-bar labels so nothing is pushed off-screen.
    compact: bool,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn create_overlay_div(
    document: &web_sys::Document,
    id: &str,
    class: &str,
    hidden: bool,
) -> Option<HtmlElement> {
    if let Some(existing) = document
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        return Some(existing);
    }
    let body = document.body()?;
    let el = document.create_element("div").ok()?;
    let _ = el.set_attribute("id", id);
    let _ = el.set_attribute("class", class);
    let html_el = el.dyn_into::<HtmlElement>().ok()?;
    html_el.set_hidden(hidden);
    let _ = body.append_child(&html_el);
    Some(html_el)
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
            body.set_class_name("toy-page toy-curling-hud");
        }
        if let Some(board) = get_el("hud-scoreboard") {
            let _ = board.set_attribute("aria-label", "Curling scoreboard");
        }
        // Penguin Curling uses in-world 3D path & curler body language instead of the floating meter.
        if let Some(meter) = get_el("hud-meter") {
            meter.set_hidden(true);
        }

        // Compact top-bar camera view button (toggles Hack View <-> House View during aiming).
        let mut cam_btn = get_el("btn-cam-view");
        if cam_btn.is_none() {
            if let Some(fs_btn) = get_el("btn-fullscreen") {
                if let Some(parent) = fs_btn.parent_element() {
                    if let Ok(btn) = document.create_element("button") {
                        let _ = btn.set_attribute("id", "btn-cam-view");
                        let _ = btn.set_attribute("class", "pill-btn pill-icon");
                        let _ = btn.set_attribute("type", "button");
                        let _ = btn.set_attribute("aria-label", "Toggle House View");
                        let _ = btn.set_attribute("aria-pressed", "false");
                        let _ = btn.set_attribute(
                            "title",
                            "Peek at House / Back to Hack (V or right-click)",
                        );
                        btn.set_inner_html(
                            "<svg viewBox=\"0 0 20 20\" fill=\"none\" stroke=\"currentColor\" \
                             stroke-width=\"1.9\" stroke-linecap=\"round\" stroke-linejoin=\"round\" \
                             aria-hidden=\"true\">\
                             <path d=\"M2 10s3.2-5 8-5 8 5 8 5-3.2 5-8 5-8-5-8-5Z\"/>\
                             <circle cx=\"10\" cy=\"10\" r=\"2.4\"/></svg>",
                        );
                        if let Ok(html_btn) = btn.dyn_into::<HtmlElement>() {
                            html_btn.set_hidden(true);
                            let _ = parent.insert_before(&html_btn, Some(&fs_btn));
                            cam_btn = Some(html_btn);
                        }
                    }
                }
            }
        }

        // Compact curl direction pills sat cleanly above the slim bottom banner.
        let mut curl_pads = get_el("curl-pads");
        if curl_pads.is_none() {
            if let Some(parent) = get_el("hud-status").and_then(|s| s.parent_element()) {
                if let Ok(row) = document.create_element("div") {
                    let _ = row.set_attribute("id", "curl-pads");
                    let _ = row.set_attribute("class", "curl-pads");
                    let _ = row.set_attribute("role", "group");
                    let _ = row.set_attribute("aria-label", "Curl direction");
                    row.set_inner_html(&format!(
                        "<button id=\"curl-left\" class=\"curl-pad\" type=\"button\" \
                         title=\"Curl left (Left arrow)\">{}<span>CURL LEFT</span></button>\
                         <button id=\"curl-right\" class=\"curl-pad\" type=\"button\" \
                         title=\"Curl right (Right arrow)\"><span>CURL RIGHT</span>{}</button>",
                        curl_icon(true),
                        curl_icon(false),
                    ));
                    let _ = parent.insert_before(&row, parent.first_child().as_ref());
                    curl_pads = row.dyn_into::<HtmlElement>().ok();
                }
            }
        }

        let rim = create_overlay_div(&document, "curling-rim", "curling-rim", false);
        if let Some(el) = &rim {
            let _ = el.set_attribute("aria-hidden", "true");
        }
        let menu = create_overlay_div(&document, "curling-menu", "curling-menu-backdrop", false);
        if let Some(el) = &menu {
            let _ = el.set_attribute("role", "dialog");
            let _ = el.set_attribute("aria-modal", "true");
            let _ = el.set_attribute("aria-label", "Choose Curling Mode");
        }
        let handoff =
            create_overlay_div(&document, "curling-handoff", "curling-handoff-wrap", true);
        if let Some(el) = &handoff {
            let _ = el.set_attribute("role", "dialog");
            let _ = el.set_attribute("aria-label", "Pass the screen");
        }

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            popups: get_el("hud-bubbles"),
            mode_btn: get_el("btn-alley"),
            cam_btn,
            curl_pads,
            curl_left: get_el("curl-left"),
            curl_right: get_el("curl-right"),
            board: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
            reset_btn: get_el("btn-reset"),
            rim,
            menu,
            handoff,
        };

        let renderer = Renderer::from_canvas(&canvas)?;
        let up = |m: engine::mesh::MeshData| renderer.upload_mesh(&m);
        let meshes = Meshes {
            ice: up(scene::build_ice())?,
            markings: up(scene::build_markings())?,
            surroundings: up(scene::build_surroundings())?,
            sky: up(scene::build_sky())?,
            aurora: up(scene::build_aurora_strip())?,
            sliders: [
                up(scene::build_slider(Team::Red))?,
                up(scene::build_slider(Team::Blue))?,
            ],
            curlers: [
                up(scene::build_curler_lunge(Team::Red))?,
                up(scene::build_curler_lunge(Team::Blue))?,
            ],
            standing: [
                up(scene::build_standing_penguin(
                    team_color(Team::Red),
                    Some(Team::Red),
                ))?,
                up(scene::build_standing_penguin(
                    team_color(Team::Blue),
                    Some(Team::Blue),
                ))?,
            ],
            brooms: [
                up(scene::build_broom(Team::Red))?,
                up(scene::build_broom(Team::Blue))?,
            ],
            snowman: up(scene::build_snowman())?,
            dash: up(scene::build_dash())?,
            ring: up(scene::build_target_ring())?,
            slick: up(scene::build_slick_patch())?,
            glow: up(scene::build_house_glow())?,
            snow: up(scene::build_snowflake())?,
            spark: up(scene::build_spark())?,
        };

        let mut snow_rng = Rng::new(2026_1225);
        let mut snow = Vec::with_capacity(150);
        for _ in 0..150 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-9.0, 9.0),
                    snow_rng.range_f32(0.2, 12.0),
                    snow_rng.range_f32(-30.0, 7.0),
                ),
                fall_speed: snow_rng.range_f32(0.5, 1.3),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let mode = window
            .local_storage()
            .ok()
            .flatten()
            .and_then(|s| s.get_item(MODE_KEY).ok().flatten())
            .and_then(|tag| Mode::from_tag(&tag))
            .unwrap_or(Mode::CpuRookie);
        let record = load_record(&window, mode);

        let mut state = Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            meshes,
            sim: CurlingSim::new(),
            meter: ThrowMeter::new(),
            ceremony: DeliveryCeremony::new(),
            mode,
            flow: MatchFlow::new(),
            planner: None,
            think_t: 0.0,
            plan_seed: 0x5EED_2026,
            record,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            phase_at_ms: 0.0,
            clock: 0.0,
            cam_pos: Vec3::new(0.0, 4.8, 6.2),
            cam_target: Vec3::new(0.0, 0.0, -5.6),
            cam_shake: 0.0,
            house_peek_toggle: false,
            house_peek_hold: false,
            cheer: [0.0; 2],
            sweep_strokes: 0,
            scrub_clock: 0.0,
            snow,
            sparks: Vec::with_capacity(220),
            popups: Vec::new(),
            ghosts: Vec::new(),
            fx_rng: Rng::new(2026_778),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_status_class: String::new(),
            last_board_html: String::new(),
            last_board_interactive: false,
            last_popups_html: String::new(),
            last_aiming_ui: None,
            last_cam_btn_state: None,
            last_curl: 0.0,
            last_rim_class: String::new(),
            last_menu_html: String::new(),
            last_menu_open: false,
            last_handoff_html: String::new(),
            last_handoff_open: false,
            compact: false,
        };
        state.sim.drain_events();
        state.sync_mode_button();
        Ok(state)
    }

    fn now_ms(&self) -> f64 {
        self.window
            .performance()
            .map(|p| p.now())
            .unwrap_or(0.0)
    }

    fn is_cpu(&self, team: Team) -> bool {
        self.mode.skill().is_some() && team == Team::Blue
    }

    fn team_label(&self, team: Team) -> &'static str {
        match (self.mode.skill().is_some(), team) {
            (true, Team::Red) => "You",
            (true, Team::Blue) => "CPU",
            (false, t) => t.name(),
        }
    }

    /// Team currently in human control (for 2P hot-seat visual theming).
    fn active_2p_team(&self) -> Option<Team> {
        if !self.mode.is_two_player() || self.flow.menu_open || !self.flow.has_started {
            return None;
        }
        if let Some(card) = &self.flow.handoff {
            return Some(card.team);
        }
        match self.sim.phase {
            Phase::Aiming => Some(self.sim.current),
            Phase::Sliding | Phase::Settling => self
                .sim
                .delivered_body()
                .and_then(|b| b.team())
                .or(Some(self.sim.current)),
            Phase::EndOver | Phase::GameOver => None,
        }
    }

    fn start_new_match(&mut self, mode: Mode) {
        let now_ms = self.now_ms();
        self.audio.unlock();
        self.mode = mode;
        if let Ok(Some(storage)) = self.window.local_storage() {
            let _ = storage.set_item(MODE_KEY, mode.storage_tag());
        }
        self.record = load_record(&self.window, mode);
        let hammer = self.flow.take_starting_hammer(mode);
        self.sim = CurlingSim::new_with_hammer(hammer);
        self.sim.drain_events();
        self.meter.reset();
        self.ceremony.clear();
        self.house_peek_toggle = false;
        self.house_peek_hold = false;
        self.planner = None;
        self.think_t = 0.0;
        self.sparks.clear();
        self.popups.clear();
        self.ghosts.clear();
        self.cheer = [0.0; 2];
        self.timestep.reset();
        self.audio.set_roll_rumble(0.0, false);
        self.last_tap_ms = now_ms;
        self.flow.start_match(mode, &self.sim, now_ms);
        self.sync_mode_button();

        if mode.is_two_player() {
            let starter = self.sim.current;
            self.cheer[starter.index()] = 1.5;
            self.audio.play_turn_handoff(starter == Team::Blue, false);
        } else {
            self.audio.play_meter_lock(0);
        }
    }

    fn new_game(&mut self) {
        self.start_new_match(self.mode);
    }

    fn open_mode_menu(&mut self) {
        self.flow.open_menu();
        self.house_peek_hold = false;
        self.audio.set_roll_rumble(0.0, false);
    }

    fn resume_from_menu(&mut self) {
        if self.flow.resume_match() {
            self.last_tap_ms = self.now_ms();
            self.audio.play_meter_lock(0);
        }
    }

    fn sync_mode_button(&self) {
        if let Some(btn) = &self.hud.reset_btn {
            btn.set_text_content(Some(if self.compact { "New" } else { "New Game" }));
        }
        if let Some(btn) = &self.hud.mode_btn {
            let label = if self.compact {
                self.mode.short_label()
            } else {
                self.mode.label()
            };
            btn.set_text_content(Some(&format!("{label} ▾")));
            let _ = btn.set_attribute("title", "Choose 1-Player or 2-Player Hot-Seat (P)");
            let _ = btn.set_attribute("style", "white-space:nowrap;");
        }
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    fn human_aiming(&self) -> bool {
        self.flow.is_live_play()
            && self.sim.phase == Phase::Aiming
            && !self.is_cpu(self.sim.current)
            && !self.ceremony.is_delivering()
    }

    fn house_peek_active(&self) -> bool {
        self.human_aiming() && (self.house_peek_toggle || self.house_peek_hold)
    }

    fn toggle_camera_view(&mut self) {
        if !self.human_aiming() {
            return;
        }
        self.house_peek_toggle = !self.house_peek_toggle;
        self.audio.play_meter_lock(0);
    }

    fn start_delivery(&mut self, team: Team, shot: Shot, human: bool) {
        self.house_peek_toggle = false;
        self.house_peek_hold = false;
        self.ceremony.start(team, shot);
        if human {
            self.audio.play_meter_lock(2);
        }
    }

    fn flip_curl(&mut self) {
        self.meter.flip_handle();
        self.audio.play_meter_lock(0);
    }

    fn set_curl(&mut self, handle: f32) {
        if self.meter.handle != handle {
            self.flip_curl();
        }
    }

    fn dismiss_handoff(&mut self, now_ms: f64) -> bool {
        let Some(team) = self.flow.try_dismiss_handoff(now_ms) else {
            return false;
        };
        self.last_tap_ms = now_ms;
        self.meter.reset();
        self.house_peek_toggle = false;
        self.house_peek_hold = false;
        self.audio.unlock();
        self.audio.play_meter_lock(1);
        self.audio
            .play_penguin_squawk(if team == Team::Red { 1.5 } else { -2.5 });
        self.cheer[team.index()] = 1.6;
        let col = team_color(team);
        let palette = [col, [1.0, 0.98, 0.92], [1.0, 0.86, 0.36]];
        let burst_pos = to_world(Vec2::new(
            if team == Team::Red { -0.9 } else { 0.9 },
            TEE_Y - 3.6,
        )) + Vec3::Y * 0.45;
        self.spawn_sparks(burst_pos, 18, &palette, 3.2, 2.2, 7.5);
        true
    }

    fn handle_primary_tap(&mut self, now_ms: f64) {
        if self.flow.menu_open {
            return;
        }
        if self.flow.is_handoff_active() {
            self.dismiss_handoff(now_ms);
            return;
        }
        if now_ms - self.last_tap_ms < 35.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();

        match self.sim.phase {
            Phase::Aiming => {
                if !self.human_aiming() {
                    return;
                }
                match self.meter.tap() {
                    None => {
                        self.audio.play_meter_lock(1);
                        let (_, stone_pos, _) =
                            hack_ready_pose(self.meter.aim(), 0.0, self.meter.handle);
                        let col = team_color(self.sim.current);
                        self.spawn_sparks(
                            to_world(stone_pos) + Vec3::Y * 0.16,
                            8,
                            &[col, [1.0, 0.95, 0.72]],
                            1.5,
                            0.9,
                            7.0,
                        );
                    }
                    Some(shot) => {
                        self.start_delivery(self.sim.current, shot, true);
                    }
                }
            }
            Phase::Sliding => {
                let ours = self
                    .sim
                    .sweepable()
                    .and_then(|b| b.team())
                    .is_some_and(|t| !self.is_cpu(t));
                if ours && self.sim.sweep_tap() {
                    self.sweep_strokes += 1;
                    self.audio.play_sweep_scrub(self.sweep_strokes);
                }
            }
            Phase::Settling => {}
            Phase::EndOver => {
                if now_ms - self.phase_at_ms > 900.0 {
                    self.sim.next_end();
                    self.meter.reset();
                    self.ceremony.clear();
                    self.house_peek_toggle = false;
                    self.house_peek_hold = false;
                    self.ghosts.clear();
                    self.handle_events(now_ms);
                    if !self.mode.is_two_player() {
                        self.audio.play_meter_lock(0);
                    }
                }
            }
            Phase::GameOver => {
                if now_ms - self.phase_at_ms > 1400.0 {
                    self.new_game();
                }
            }
        }
    }

    fn handle_overlay_action(&mut self, action: &str) {
        match action {
            "start-rookie" => self.start_new_match(Mode::CpuRookie),
            "start-champion" => self.start_new_match(Mode::CpuChampion),
            "start-2p" => self.start_new_match(Mode::TwoPlayer),
            "resume" => self.resume_from_menu(),
            "rematch" => self.new_game(),
            "open-menu" => self.open_mode_menu(),
            "ready" => {
                let now_ms = self.now_ms();
                self.dismiss_handoff(now_ms);
            }
            _ => {}
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() {
            return;
        }
        if self.flow.menu_open {
            match ev.key().as_str() {
                "1" => self.start_new_match(Mode::CpuRookie),
                "2" => self.start_new_match(Mode::CpuChampion),
                "3" => self.start_new_match(Mode::TwoPlayer),
                "Escape" => self.resume_from_menu(),
                "m" | "M" => self.toggle_mute(),
                _ => {}
            }
            return;
        }
        match ev.key().as_str() {
            " " | "Enter" | "ArrowUp" | "ArrowDown" => {
                ev.prevent_default();
                self.handle_primary_tap(now_ms);
            }
            "c" | "C" => self.flip_curl(),
            "v" | "V" => self.toggle_camera_view(),
            "ArrowLeft" => self.set_curl(-1.0),
            "ArrowRight" => self.set_curl(1.0),
            "p" | "P" | "Escape" => self.open_mode_menu(),
            "r" | "R" => self.new_game(),
            "m" | "M" => self.toggle_mute(),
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
            if self.sparks.len() >= 260 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.45, 1.1);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(
                    ang.cos() * spd,
                    self.fx_rng.range_f32(0.2, 1.0) * spd * 0.6 + up_bias,
                    ang.sin() * spd,
                ),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.4),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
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

    fn update_cpu(&mut self, dt: f32) {
        if !self.flow.is_live_play()
            || self.sim.phase != Phase::Aiming
            || !self.is_cpu(self.sim.current)
            || self.ceremony.is_delivering()
        {
            self.planner = None;
            self.think_t = 0.0;
            return;
        }
        let Some(skill) = self.mode.skill() else {
            return;
        };
        if self.planner.is_none() {
            self.plan_seed = self
                .plan_seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add((self.clock * 1000.0) as u64 | 1);
            self.planner = Some(Planner::new(&self.sim, skill, self.plan_seed));
        }
        self.think_t += dt;
        if let Some(planner) = &mut self.planner {
            if planner.work(3) && self.think_t > 0.85 {
                let shot = planner.decide();
                self.planner = None;
                self.think_t = 0.0;
                self.start_delivery(self.sim.current, shot, false);
            }
        }
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                CurlEvent::Thrown { team, power } => {
                    self.audio.play_boost_whoosh();
                    self.audio.play_penguin_squawk(
                        if team == Team::Red { 0.0 } else { -4.0 } + power * 5.0,
                    );
                    self.sweep_strokes = 0;
                }
                CurlEvent::Collision {
                    pos,
                    intensity,
                    snowman,
                } => {
                    let k = (intensity / 4.5).clamp(0.05, 1.0);
                    self.audio.play_stone_clack(k, snowman);
                    let p = to_world(pos) + Vec3::Y * 0.15;
                    let n = 4 + (k * 14.0) as usize;
                    let palette: &[[f32; 3]] = if snowman {
                        &[[1.0, 1.0, 1.0]]
                    } else {
                        &ICE_CHIPS
                    };
                    self.spawn_sparks(p, n, palette, 1.2 + k * 3.0, 0.6 + k, 8.0);
                    if k > 0.45 {
                        self.cam_shake = (self.cam_shake + 0.05 + k * 0.06).min(0.14);
                        self.audio
                            .play_penguin_squawk(self.fx_rng.range_f32(2.0, 8.0));
                    }
                }
                CurlEvent::Out {
                    kind,
                    pos,
                    vel,
                    angle,
                    reason,
                    ..
                } => {
                    let w = to_world(pos);
                    let (text, class) = match (kind, reason) {
                        (BodyKind::Snowman, _) => ("Snowman evicted!", "score-pop"),
                        (_, OutReason::Hogged) => ("Hogged — too light!", "score-pop tone-miss"),
                        (_, OutReason::SideBoard) => ("Into the boards!", "score-pop tone-miss"),
                        (_, OutReason::BackLine) => ("Through the house!", "score-pop tone-miss"),
                    };
                    self.push_popup(w + Vec3::Y * 0.7, text.to_string(), class, 1.3);
                    self.spawn_sparks(w + Vec3::Y * 0.1, 12, &[[0.95, 0.98, 1.0]], 2.2, 1.2, 7.0);
                    if reason == OutReason::Hogged {
                        self.audio.play_snow_plop();
                    } else {
                        self.audio.play_wood_thump(0.5);
                    }
                    if kind == BodyKind::Snowman {
                        self.audio.play_elf_giggle(-3.0);
                    }
                    let hop = if reason == OutReason::Hogged { 0.0 } else { 2.6 };
                    self.ghosts.push(Ghost {
                        kind,
                        pos: w,
                        vel: Vec3::new(vel.x * 0.55, hop, -vel.y * 0.55),
                        yaw: -angle,
                        spin: if reason == OutReason::Hogged { 0.0 } else { 9.0 },
                        ttl: 0.8,
                        max_ttl: 0.8,
                    });
                }
                CurlEvent::Stopped {
                    team,
                    pos,
                    tee_distance,
                    ..
                } => {
                    if tee_distance <= HOUSE_R + STONE_R {
                        let (text, class) = if tee_distance < 0.3 {
                            ("On the button!", "score-pop tone-big")
                        } else if tee_distance < HOUSE_R * 0.4 {
                            ("Lovely draw!", "score-pop")
                        } else {
                            ("In the house", "score-pop tone-miss")
                        };
                        self.push_popup(
                            to_world(pos) + Vec3::Y * 0.7,
                            text.to_string(),
                            class,
                            1.4,
                        );
                        let streak = (3.0 - tee_distance * 2.0).clamp(0.0, 4.0) as u32;
                        self.audio
                            .play_chimney_chime(streak, tee_distance < 0.3);
                        if tee_distance < 0.3 {
                            self.cheer[team.index()] = 1.6;
                        }
                    }
                }
                CurlEvent::TurnReady { team } => {
                    self.meter.reset();
                    if self.mode.is_two_player() && self.flow.has_started {
                        let is_new_end = self.sim.stones_left == [STONES_PER_TEAM; 2];
                        self.flow.trigger_handoff(&self.sim, is_new_end, now_ms);
                        let is_hammer_final = self.sim.stones_left[0] as u16
                            + self.sim.stones_left[1] as u16
                            == 1
                            && self.sim.hammer == team;
                        self.audio
                            .play_turn_handoff(team == Team::Blue, is_hammer_final);
                        self.cheer[team.index()] = self.cheer[team.index()].max(1.3);
                    }
                }
                CurlEvent::EndScored { end, result } => {
                    self.flow.clear_handoff();
                    self.phase_at_ms = now_ms;
                    self.on_end_scored(end, result);
                }
                CurlEvent::GameOver { winner } => {
                    self.flow.clear_handoff();
                    self.phase_at_ms = now_ms;
                    self.on_game_over(winner);
                }
            }
        }
    }

    fn on_end_scored(&mut self, end: usize, result: EndResult) {
        let tee = to_world(Vec2::new(0.0, TEE_Y));
        match result.winner {
            Some(team) => {
                self.cheer[team.index()] = 3.0;
                let col = team_color(team);
                let palette = [col, [1.0, 0.98, 0.92], [1.0, 0.82, 0.22]];
                self.spawn_sparks(
                    tee + Vec3::Y * 0.4,
                    30 + 14 * result.points as usize,
                    &palette,
                    5.0,
                    3.6,
                    8.0,
                );
                self.audio.play_fanfare(if self.is_cpu(team) {
                    FanfareKind::Gutter
                } else if result.points >= 2 {
                    FanfareKind::Strike
                } else {
                    FanfareKind::Spare
                });
                self.push_popup(
                    tee + Vec3::Y * 1.2,
                    format!(
                        "<span style=\"color:{}\">{} +{}</span><small>End {}</small>",
                        TEAM_CSS[team.index()],
                        team.name(),
                        result.points,
                        end + 1
                    ),
                    "score-pop tone-big",
                    2.4,
                );
            }
            None => {
                self.audio.play_snow_plop();
                self.push_popup(
                    tee + Vec3::Y * 1.2,
                    format!("Blank end<small>End {}</small>", end + 1),
                    "score-pop",
                    2.2,
                );
            }
        }
    }

    fn on_game_over(&mut self, winner: Option<Team>) {
        let slot = match winner {
            Some(Team::Red) => 0,
            Some(Team::Blue) => 1,
            None => 2,
        };
        self.record[slot] += 1;
        save_record(&self.window, self.mode, self.record);

        let human_won = winner.is_some_and(|t| !self.is_cpu(t));
        if human_won {
            let tee = to_world(Vec2::new(0.0, TEE_Y));
            self.spawn_sparks(tee + Vec3::Y * 1.5, 80, &CONFETTI, 7.0, 4.0, 6.0);
            self.cheer = [3.5; 2];
        }
        self.audio.play_fanfare(if human_won || winner.is_none() {
            FanfareKind::GameOver
        } else {
            FanfareKind::Gutter
        });
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.clock += raw_dt;

        if self.human_aiming() {
            self.meter.update(raw_dt);
        }
        if !self.flow.menu_open {
            self.update_cpu(raw_dt);
            let ceremony_step = self.ceremony.update(raw_dt);
            if ceremony_step.push_off {
                self.audio.play_wood_thump(0.32);
                self.spawn_sparks(
                    Vec3::new(0.0, 0.06, 1.15),
                    10,
                    &ICE_CHIPS,
                    1.6,
                    0.75,
                    7.5,
                );
            }
            if let Some(shot) = ceremony_step.release {
                let team = self.sim.current;
                if !self.is_cpu(team) {
                    self.audio.play_meter_lock(3);
                }
                let col = team_color(team);
                self.spawn_sparks(
                    to_world(Vec2::ZERO) + Vec3::Y * 0.14,
                    12,
                    &[ICE_CHIPS[0], ICE_CHIPS[1], col],
                    2.1,
                    0.9,
                    7.5,
                );
                self.sim.throw(shot);
            }
            let sim = &mut self.sim;
            self.timestep.advance(raw_dt, |dt| sim.step(dt));
            self.handle_events(now_ms);

            // Ice hiss follows the delivered stone; CPU sweepers scrub audibly on their own.
            let glide = self.sim.sweepable().map(|b| (b.vel.length(), b.team()));
            match glide {
                Some((speed, team)) => {
                    self.audio
                        .set_roll_rumble((speed / 7.0).clamp(0.0, 1.0), true);
                    let cpu = team.is_some_and(|t| self.is_cpu(t));
                    if cpu && self.sim.sweep_level > 0.6 {
                        self.scrub_clock += raw_dt;
                        if self.scrub_clock > 0.15 {
                            self.scrub_clock = 0.0;
                            self.sweep_strokes += 1;
                            self.audio.play_sweep_scrub(self.sweep_strokes);
                        }
                    }
                }
                None => self.audio.set_roll_rumble(0.0, false),
            }
        } else {
            self.audio.set_roll_rumble(0.0, false);
        }

        self.cam_shake = (self.cam_shake - raw_dt * 0.7).max(0.0);
        for c in &mut self.cheer {
            *c = (*c - raw_dt).max(0.0);
        }
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (self.clock * 0.7 + flake.drift_phase).sin() * 0.3 * raw_dt;
            if flake.pos.y < 0.03 {
                flake.pos.y = 12.0;
            }
        }
        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
            if p.pos.y < 0.03 {
                p.pos.y = 0.03;
                p.vel = Vec3::new(p.vel.x * 0.6, 0.0, p.vel.z * 0.6);
            }
        }
        self.sparks.retain(|p| p.ttl > 0.0);
        for g in &mut self.ghosts {
            g.ttl -= raw_dt;
            g.vel.y -= 9.0 * raw_dt;
            g.pos += g.vel * raw_dt;
            g.pos.y = g.pos.y.max(0.0);
            g.yaw += g.spin * raw_dt;
        }
        self.ghosts.retain(|g| g.ttl > 0.0);
        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render(raw_dt);
        self.sync_popups(view_proj);
    }

    fn menu_html(&self) -> String {
        let rookie_rec = load_record(&self.window, Mode::CpuRookie);
        let champ_rec = load_record(&self.window, Mode::CpuChampion);
        let two_p_rec = load_record(&self.window, Mode::TwoPlayer);

        let cpu_tag = |rec: [u32; 3], fallback: &str| -> String {
            if rec[0] + rec[1] + rec[2] > 0 {
                format!("{}W–{}L", rec[0], rec[1])
            } else {
                fallback.to_string()
            }
        };

        let solo_selected = !self.mode.is_two_player();
        let multi_selected = self.mode.is_two_player();
        let rookie_last = if self.mode == Mode::CpuRookie {
            " is-last"
        } else {
            ""
        };
        let champ_last = if self.mode == Mode::CpuChampion {
            " is-last"
        } else {
            ""
        };

        let series_html = if two_p_rec[0] + two_p_rec[1] + two_p_rec[2] > 0 {
            format!(
                "<span class=\"curling-vs-team\" style=\"color:{}\"><span class=\"curling-dot is-red\"></span>Red {}</span>\
                 <span style=\"color:#89a5c4\">–</span>\
                 <span class=\"curling-vs-team\" style=\"color:{}\">{} Blue<span class=\"curling-dot is-blue\"></span></span>\
                 <span class=\"curling-vs-note\">{} gets Hammer next</span>",
                TEAM_CSS[0],
                two_p_rec[0],
                TEAM_CSS[1],
                two_p_rec[1],
                self.flow.upcoming_2p_hammer().name()
            )
        } else {
            format!(
                "<span class=\"curling-vs-team\" style=\"color:{}\"><span class=\"curling-dot is-red\"></span>Red</span>\
                 <span style=\"color:#89a5c4\">vs</span>\
                 <span class=\"curling-vs-team\" style=\"color:{}\"><span class=\"curling-dot is-blue\"></span>Blue</span>\
                 <span class=\"curling-vs-note\">{} gets Hammer in End 1</span>",
                TEAM_CSS[0],
                TEAM_CSS[1],
                self.flow.upcoming_2p_hammer().name()
            )
        };

        let resume_btn = if self.flow.has_started {
            "<button type=\"button\" class=\"curling-menu-resume\" data-action=\"resume\">Resume Match (Esc)</button>"
        } else {
            ""
        };

        format!(
            "<div class=\"curling-menu\">\
               <div class=\"curling-menu-head\">\
                 <div class=\"curling-menu-eyebrow\">North Pole Bonspiel</div>\
                 <h2 class=\"curling-menu-title\">Penguin Curling</h2>\
                 <p class=\"curling-menu-sub\">Choose Single Player vs CPU or pass-and-play 2-Player Hot-Seat</p>\
               </div>\
               <div class=\"curling-mode-grid\">\
                 <section class=\"curling-mode-card is-solo{}\">\
                   <span class=\"curling-mode-badge\">1 Player • vs CPU</span>\
                   <h3 class=\"curling-mode-name\">Single Player</h3>\
                   <p class=\"curling-mode-desc\">Play 4 ends against the North Pole skip. Aim, set weight, then tap fast to sweep your penguin onto the button.</p>\
                   <div class=\"curling-diff-stack\">\
                     <button type=\"button\" class=\"curling-pick-btn{rookie_last}\" data-action=\"start-rookie\">\
                       <span>Rookie CPU<span class=\"curling-pick-sub\">Friendly draws &amp; forgiving angles</span></span>\
                       <span class=\"curling-pick-tag\">{}</span>\
                     </button>\
                     <button type=\"button\" class=\"curling-pick-btn{champ_last}\" data-action=\"start-champion\">\
                       <span>Champion CPU<span class=\"curling-pick-sub\">Sharp guards, takeouts &amp; sweeping</span></span>\
                       <span class=\"curling-pick-tag\">{}</span>\
                     </button>\
                   </div>\
                 </section>\
                 <section class=\"curling-mode-card is-multi{}\">\
                   <span class=\"curling-mode-badge\">2 Players • Hot-Seat</span>\
                   <h3 class=\"curling-mode-name\">Multiplayer Pass &amp; Play</h3>\
                   <p class=\"curling-mode-desc\">Go head-to-head on one screen with guarded turn handoffs, live tactical prompts, team lighting, and alternating Hammer.</p>\
                   <div class=\"curling-vs-strip\">{series_html}</div>\
                   <button type=\"button\" class=\"curling-pick-btn is-multi-cta\" data-action=\"start-2p\">Play 2-Player Match</button>\
                 </section>\
               </div>\
               <div class=\"curling-menu-footer\">\
                 <span>Shortcuts: 1 Rookie • 2 Champion • 3 2-Player • C flips curl</span>\
                 {resume_btn}\
               </div>\
             </div>",
            if solo_selected { " is-selected" } else { "" },
            cpu_tag(rookie_rec, "Casual"),
            cpu_tag(champ_rec, "Hard"),
            if multi_selected { " is-selected" } else { "" },
        )
    }

    fn handoff_html(&self, now_ms: f64) -> Option<String> {
        let card = self.flow.handoff.as_ref()?;
        let team_cls = if card.team == Team::Red {
            "is-red"
        } else {
            "is-blue"
        };
        let team_col = TEAM_CSS[card.team.index()];
        let thrown_before = card.stone_number.saturating_sub(1) as usize;
        let remaining = (card.total_stones as usize).saturating_sub(thrown_before);
        let pips = format!(
            "<span style=\"color:{team_col}\">{}</span><span style=\"opacity:0.35\">{}</span>",
            "●".repeat(remaining),
            "○".repeat(thrown_before)
        );
        let hammer_pill = if card.has_hammer {
            "<span class=\"curling-hammer-pill\">Hammer</span>"
        } else {
            ""
        };
        let eyebrow_cls = if card.is_final_stone && card.has_hammer {
            "curling-handoff-eyebrow is-hammer"
        } else {
            "curling-handoff-eyebrow"
        };
        let ready = self.flow.can_dismiss_handoff(now_ms);
        let btn_cls = if ready {
            "curling-handoff-btn is-ready"
        } else {
            "curling-handoff-btn is-guarded"
        };
        let btn_label = if card.is_final_stone && card.has_hammer {
            format!("Ready, {} — Throw Hammer!", card.team.name())
        } else {
            format!("Ready, {} — Line Up Stone", card.team.name())
        };
        let curl_hint = if self.meter.handle > 0.0 {
            "Curl right ↷"
        } else {
            "Curl left ↶"
        };
        Some(format!(
            "<div class=\"curling-handoff-card {team_cls}\" data-action=\"ready\">\
               <div class=\"{eyebrow_cls}\">{}</div>\
               <div class=\"curling-handoff-title-row\">\
                 <span class=\"curling-handoff-puck\"></span>\
                 <h2 class=\"curling-handoff-title\">{}</h2>\
                 {hammer_pill}\
               </div>\
               <div class=\"curling-handoff-meta\">\
                 <span>Stone {} of {}</span>\
                 <span class=\"curling-handoff-pips\">{pips}</span>\
               </div>\
               <div class=\"curling-handoff-callout\">{}</div>\
               <button type=\"button\" class=\"{btn_cls}\" data-action=\"ready\">{btn_label}</button>\
               <div class=\"curling-handoff-hint\">Tap anywhere or press Space • {curl_hint} (C)</div>\
             </div>",
            card.eyebrow, card.headline, card.stone_number, card.total_stones, card.callout,
        ))
    }

    fn scoreboard_html(&self) -> String {
        if self.flow.menu_open && !self.flow.has_started {
            return String::new();
        }
        if self.sim.phase == Phase::GameOver {
            return self.result_card_html();
        }
        let sim = &self.sim;
        let active_team = match sim.phase {
            Phase::Aiming | Phase::Sliding | Phase::Settling => Some(sim.current),
            Phase::EndOver | Phase::GameOver => None,
        };
        let mut html = String::new();
        let pips = |team: Team| -> String {
            let left = sim.stones_left[team.index()] as usize;
            let total = STONES_PER_TEAM as usize;
            format!("{}{}", "●".repeat(left), "○".repeat(total - left))
        };
        let team_cell = |team: Team| -> String {
            let hammer = if sim.hammer == team {
                "<sup title=\"Last stone\">H</sup>"
            } else {
                ""
            };
            let is_active = active_team == Some(team);
            let row_cls = if is_active && self.mode.is_two_player() {
                if team == Team::Red {
                    "sb-total sb-team-row is-active-red"
                } else {
                    "sb-total sb-team-row is-active-blue"
                }
            } else {
                "sb-total sb-team-row"
            };
            let arrow = if is_active && self.mode.is_two_player() {
                "▸ "
            } else {
                ""
            };
            format!(
                "<div class=\"{row_cls}\" style=\"color:{};justify-content:flex-start;padding:0 6px;gap:5px;white-space:nowrap;\">\
                 {arrow}{}{hammer} <span style=\"font-size:0.62rem;letter-spacing:1px;\">{}</span></div>",
                TEAM_CSS[team.index()],
                self.team_label(team).to_uppercase(),
                pips(team)
            )
        };
        html.push_str(&format!(
            "<div class=\"sb-frame\"><div class=\"sb-head\">END</div>{}{}</div>",
            team_cell(Team::Red),
            team_cell(Team::Blue)
        ));
        let shown = sim.ends.len().max(REGULATION_ENDS).max(sim.end_index() + 1);
        for i in 0..shown {
            let current = i == sim.end_index() && sim.phase != Phase::EndOver;
            let cell = |team: Team| -> String {
                let text = match sim.ends.get(i) {
                    Some(r) if r.winner == Some(team) => r.points.to_string(),
                    Some(_) => "0".to_string(),
                    None => String::new(),
                };
                format!(
                    "<div class=\"sb-total\" style=\"color:{};\">{text}</div>",
                    TEAM_CSS[team.index()]
                )
            };
            let head = if i >= REGULATION_ENDS {
                "EX".to_string()
            } else {
                (i + 1).to_string()
            };
            html.push_str(&format!(
                "<div class=\"sb-frame{}\" style=\"min-width:30px;\"><div class=\"sb-head\">{head}</div>{}{}</div>",
                if current { " is-current" } else { "" },
                cell(Team::Red),
                cell(Team::Blue)
            ));
        }
        html.push_str(&format!(
            "<div class=\"sb-frame\" style=\"min-width:36px;\"><div class=\"sb-head\">TOT</div>\
             <div class=\"sb-total\" style=\"color:{};font-size:0.95rem;\">{}</div>\
             <div class=\"sb-total\" style=\"color:{};font-size:0.95rem;\">{}</div></div>",
            TEAM_CSS[0], sim.totals[0], TEAM_CSS[1], sim.totals[1]
        ));
        html
    }

    fn result_card_html(&self) -> String {
        let sim = &self.sim;
        let winner = sim.leader();
        let cpu_mode = self.mode.skill().is_some();
        let (stars, headline) = match winner {
            Some(Team::Red) if cpu_mode => ("★★★", "You win the bonspiel!".to_string()),
            Some(Team::Blue) if cpu_mode => ("☆☆☆", "The CPU skips away with it…".to_string()),
            Some(t) => ("★★★", format!("{} wins the bonspiel!", t.name())),
            None => ("★☆★", "A dead heat — honours even!".to_string()),
        };
        let line: Vec<String> = sim
            .ends
            .iter()
            .map(|r| match r.winner {
                Some(Team::Red) => format!("<span style=\"color:{}\">{}</span>", TEAM_CSS[0], r.points),
                Some(Team::Blue) => format!("<span style=\"color:{}\">{}</span>", TEAM_CSS[1], r.points),
                None => "–".to_string(),
            })
            .collect();
        let record_line = if cpu_mode {
            format!(
                "<div>{}: {}W · {}L · {}D</div>",
                self.mode.label(),
                self.record[0],
                self.record[1],
                self.record[2]
            )
        } else {
            format!(
                "<div>Series: <span style=\"color:{}\">Red {}</span> – <span style=\"color:{}\">{} Blue</span>{}</div>",
                TEAM_CSS[0],
                self.record[0],
                TEAM_CSS[1],
                self.record[1],
                if self.record[2] > 0 {
                    format!(" · {}D", self.record[2])
                } else {
                    String::new()
                }
            )
        };
        let rematch_label = if cpu_mode {
            format!(
                "Play Again ({} Hammer)",
                match self.flow.upcoming_1p_hammer() {
                    Team::Red => "you get",
                    Team::Blue => "CPU gets",
                }
            )
        } else {
            format!("Rematch ({} gets Hammer)", self.flow.upcoming_2p_hammer().name())
        };
        format!(
            "<div class=\"result-card\"><div class=\"result-stars\">{stars}</div>\
             <div>{headline}</div>\
             <div class=\"result-score\"><span style=\"color:{}\">{} {}</span> – <span style=\"color:{}\">{} {}</span></div>\
             <div>Ends: {}</div>{record_line}\
             <div class=\"curling-result-actions\">\
               <button type=\"button\" class=\"curling-action-btn is-primary\" data-action=\"rematch\">{rematch_label}</button>\
               <button type=\"button\" class=\"curling-action-btn\" data-action=\"open-menu\">Switch Mode</button>\
             </div></div>",
            TEAM_CSS[0],
            self.team_label(Team::Red),
            sim.totals[0],
            TEAM_CSS[1],
            sim.totals[1],
            self.team_label(Team::Blue),
            line.join(" · "),
        )
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let compact = self.canvas.client_width() < 600;
        if compact != self.compact {
            self.compact = compact;
            self.sync_mode_button();
        }

        // Sync Start / Mode Picker modal.
        let menu_open = self.flow.menu_open;
        if menu_open != self.last_menu_open {
            if let Some(el) = &self.hud.menu {
                el.set_hidden(!menu_open);
            }
            self.last_menu_open = menu_open;
        }
        if menu_open {
            let html = self.menu_html();
            if html != self.last_menu_html {
                if let Some(el) = &self.hud.menu {
                    el.set_inner_html(&html);
                }
                self.last_menu_html = html;
            }
        }

        // Sync 2P Hot-Seat Handoff overlay.
        let handoff_open = !menu_open && self.flow.is_handoff_active();
        if handoff_open != self.last_handoff_open {
            if let Some(el) = &self.hud.handoff {
                el.set_hidden(!handoff_open);
            }
            self.last_handoff_open = handoff_open;
        }
        if handoff_open {
            if let Some(html) = self.handoff_html(now_ms) {
                if html != self.last_handoff_html {
                    if let Some(el) = &self.hud.handoff {
                        el.set_inner_html(&html);
                    }
                    self.last_handoff_html = html;
                }
            }
        } else if !self.last_handoff_html.is_empty() {
            if let Some(el) = &self.hud.handoff {
                el.set_inner_html("");
            }
            self.last_handoff_html.clear();
        }

        // Sync viewport team rim glow (2-player hot-seat).
        let active_2p = self.active_2p_team();
        let sweeping_2p = active_2p.is_some()
            && self.sim.sweepable().is_some()
            && self.sim.sweep_level > 0.15;
        let rim_class = match (active_2p, sweeping_2p) {
            (Some(Team::Red), true) => "curling-rim is-red is-sweeping",
            (Some(Team::Red), false) => "curling-rim is-red",
            (Some(Team::Blue), true) => "curling-rim is-blue is-sweeping",
            (Some(Team::Blue), false) => "curling-rim is-blue",
            (None, _) => "curling-rim",
        };
        if rim_class != self.last_rim_class {
            if let Some(el) = &self.hud.rim {
                el.set_class_name(rim_class);
            }
            self.last_rim_class = rim_class.to_string();
        }

        let sim = &self.sim;
        let end_name = if sim.is_extra_end() {
            "Extra end".to_string()
        } else {
            format!("End {}/{}", sim.end_index() + 1, REGULATION_ENDS)
        };
        let pins_text = if !self.flow.has_started {
            "Choose Single Player or 2-Player".to_string()
        } else {
            format!("{end_name} • Hammer: {}", self.team_label(sim.hammer))
        };
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let board_interactive = !menu_open && self.sim.phase == Phase::GameOver;
        if board_interactive != self.last_board_interactive {
            if let Some(el) = &self.hud.board {
                el.set_class_name(if board_interactive {
                    "scoreboard-wrap is-interactive"
                } else {
                    "scoreboard-wrap"
                });
            }
            self.last_board_interactive = board_interactive;
        }

        let board = self.scoreboard_html();
        if board != self.last_board_html {
            if let Some(el) = &self.hud.board {
                el.set_inner_html(&board);
            }
            self.last_board_html = board;
        }

        if self.meter.handle != self.last_curl {
            let right = self.meter.handle > 0.0;
            for (pad, on) in [(&self.hud.curl_left, !right), (&self.hud.curl_right, right)] {
                if let Some(pad) = pad {
                    pad.set_class_name(if on { "curl-pad is-active" } else { "curl-pad" });
                    let _ = pad.set_attribute("aria-pressed", if on { "true" } else { "false" });
                }
            }
            self.last_curl = self.meter.handle;
        }

        // Compact curl direction pads (only while a human is lining up a throw).
        let aiming_ui = self.human_aiming();
        if self.last_aiming_ui != Some(aiming_ui) {
            if let Some(el) = &self.hud.curl_pads {
                el.set_hidden(!aiming_ui);
            }
            self.last_aiming_ui = Some(aiming_ui);
        }

        // Top-bar House View toggle button (shown while human is aiming).
        let cam_btn_state = (aiming_ui, self.house_peek_active());
        if self.last_cam_btn_state != Some(cam_btn_state) {
            if let Some(btn) = &self.hud.cam_btn {
                btn.set_hidden(!cam_btn_state.0);
                btn.set_class_name(if cam_btn_state.1 {
                    "pill-btn pill-icon is-active"
                } else {
                    "pill-btn pill-icon"
                });
                let _ = btn.set_attribute("aria-pressed", if cam_btn_state.1 { "true" } else { "false" });
                let _ = btn.set_attribute(
                    "aria-label",
                    if cam_btn_state.1 {
                        "Back to Hack View"
                    } else {
                        "Peek at House View"
                    },
                );
            }
            self.last_cam_btn_state = Some(cam_btn_state);
        }

        // Bottom status banner (hidden cleanly while modal overlays are open).
        let hide_status = menu_open || handoff_open;
        if let Some(el) = &self.hud.status {
            el.set_hidden(hide_status);
        }
        let status_class = match active_2p {
            Some(Team::Red) => "hud-banner is-team-red",
            Some(Team::Blue) => "hud-banner is-team-blue",
            None => "hud-banner",
        };
        if status_class != self.last_status_class {
            if let Some(el) = &self.hud.status {
                el.set_class_name(status_class);
            }
            self.last_status_class = status_class.to_string();
        }

        let sim = &self.sim;
        let who = self.team_label(sim.current);
        let status_text = if hide_status {
            String::new()
        } else if self.ceremony.is_delivering() {
            if self.is_cpu(sim.current) {
                "CPU delivering from the hack…".to_string()
            } else {
                "Out of the hack — get ready to sweep!".to_string()
            }
        } else {
            match sim.phase {
                Phase::Aiming if self.is_cpu(sim.current) => {
                    "The CPU skip is reading the ice…".to_string()
                }
                Phase::Aiming => {
                    let stone = STONES_PER_TEAM - sim.stones_left[sim.current.index()] + 1;
                    let hammer_tag = if self.mode.is_two_player() && sim.hammer == sim.current {
                        " ★"
                    } else {
                        ""
                    };
                    let lead = if self.mode.skill().is_some() {
                        format!("Stone {stone}/{STONES_PER_TEAM}")
                    } else {
                        format!("{who}{hammer_tag} • Stone {stone}/{STONES_PER_TEAM}")
                    };
                    match self.meter.stage() {
                        MeterStage::Aim if self.compact => format!("{lead} • Tap to lock AIM"),
                        MeterStage::Aim => format!("{lead} • Tap to lock AIM • V peeks house"),
                        MeterStage::Weight if !self.compact => {
                            format!("{lead} • Tap to release! Pale ring: sweep reach")
                        }
                        MeterStage::Weight => format!("{lead} • Tap to release!"),
                    }
                }
                Phase::Sliding | Phase::Settling => {
                    match sim.sweepable().and_then(|b| b.team()) {
                        Some(t) if self.is_cpu(t) => "CPU stone on its way…".to_string(),
                        Some(t) => {
                            let n = (sim.sweep_level * 5.0).ceil() as usize;
                            let call = if self.compact {
                                "TAP TO SWEEP!"
                            } else {
                                "TAP TO SWEEP — stretch it to the pale ring!"
                            };
                            let prefix = if self.mode.is_two_player() {
                                format!("{} — {call}", t.name().to_uppercase())
                            } else {
                                call.to_string()
                            };
                            format!(
                                "{prefix}  {}{}",
                                "▰".repeat(n.min(5)),
                                "▱".repeat(5 - n.min(5))
                            )
                        }
                        None => "Settling the house…".to_string(),
                    }
                }
                Phase::EndOver => {
                    let scored = match sim.ends.last() {
                        Some(EndResult {
                            winner: Some(t),
                            points,
                        }) => {
                            let label = self.team_label(*t);
                            let verb = if label == "You" { "score" } else { "scores" };
                            format!(
                                "{label} {verb} {points} • {} gets Hammer",
                                self.team_label(sim.hammer)
                            )
                        }
                        _ => format!("Blank end • {} keeps Hammer", self.team_label(sim.hammer)),
                    };
                    if now_ms - self.phase_at_ms > 900.0 {
                        format!("{scored} • Tap or Space for next end")
                    } else {
                        scored
                    }
                }
                Phase::GameOver => {
                    if now_ms - self.phase_at_ms > 1400.0 {
                        "Tap or Space for a rematch • P changes mode".to_string()
                    } else {
                        "Good curling!".to_string()
                    }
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
            let world = p.pos + Vec3::Y * (age * 0.6);
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(70.0, (vw - 70.0).max(70.0));
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(130.0, (vh - 120.0).max(130.0));
            let opacity = (p.ttl / 0.35).clamp(0.0, 1.0);
            let pop = 1.0 + 0.5 * (1.0 - (age / 0.16).clamp(0.0, 1.0));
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

    fn desired_camera(&self, aspect: f32) -> (Vec3, Vec3) {
        let portrait = ((1.25 - aspect) / 0.7).clamp(0.0, 1.0);
        if self.flow.menu_open && !self.flow.has_started {
            let sway = (self.clock * 0.28).sin() * 2.1;
            let pos = Vec3::new(sway, 8.6 + portrait * 4.0, -7.2 + (self.clock * 0.17).cos() * 1.1);
            let tgt = Vec3::new(0.0, 0.2, -19.2);
            return (pos, tgt);
        }
        let side_lean = match self.active_2p_team() {
            Some(Team::Red) if matches!(self.sim.phase, Phase::Aiming) => -0.55,
            Some(Team::Blue) if matches!(self.sim.phase, Phase::Aiming) => 0.55,
            _ => 0.0,
        };
        let house_pos =
            Vec3::new(side_lean, 7.6, -7.6).lerp(Vec3::new(side_lean * 0.65, 14.5, -1.5), portrait);
        let house_tgt = Vec3::new(0.0, 0.0, -18.4).lerp(Vec3::new(0.0, 0.0, -17.2), portrait);
        if self.flow.is_handoff_active() {
            // Frame the house comfortably in the upper half above the handoff card.
            return (
                Vec3::new(side_lean * 1.15, 8.4, -8.4)
                    .lerp(Vec3::new(side_lean * 0.7, 14.2, -2.2), portrait),
                Vec3::new(0.0, -0.35, -18.6).lerp(Vec3::new(0.0, -0.5, -17.5), portrait),
            );
        }

        // Low, over-the-shoulder curling ceremony camera while lunging out of the hack.
        if let Some(pose) = self.ceremony.pose() {
            if pose.pre_release {
                let p = pose.release_progress;
                let side = -pose.shot.handle.signum() * 0.68 * (1.0 - 0.35 * p);
                let land_pos = Vec3::new(side, 2.15 + 0.28 * p, 5.65 - 1.10 * p);
                let land_tgt = Vec3::new(pose.shot.aim * 3.6, 0.22, -2.5 - 2.0 * p);
                let port_pos = Vec3::new(side * 0.55, 3.10 + 0.32 * p, 6.90 - 1.15 * p);
                let port_tgt = Vec3::new(pose.shot.aim * 2.4, 0.22, -2.5 - 2.0 * p);
                return (land_pos.lerp(port_pos, portrait), land_tgt.lerp(port_tgt, portrait));
            }
        }

        match self.sim.phase {
            Phase::Aiming => {
                if self.house_peek_active() {
                    return (house_pos, house_tgt);
                }
                // Behind-the-hack view: frames the entire poised curler, hack & saucer cleanly
                // above the compact bottom controls with the full sheet and house ahead.
                let aim_lean = if self.human_aiming() {
                    self.meter.aim()
                } else {
                    0.0
                };
                let weight_lift = if self.human_aiming() && self.meter.stage() == MeterStage::Weight
                {
                    1.0
                } else {
                    0.0
                };
                let land_pos = Vec3::new(
                    side_lean * 0.45 + aim_lean * 1.4,
                    4.50 + 0.60 * weight_lift,
                    7.65 + 0.25 * weight_lift,
                );
                let land_tgt = Vec3::new(aim_lean * 3.8, 0.04, -3.4 - 0.30 * weight_lift);
                let port_pos = Vec3::new(
                    side_lean * 0.35 + aim_lean * 0.9,
                    5.60 + 0.70 * weight_lift,
                    8.90 + 0.30 * weight_lift,
                );
                let port_tgt = Vec3::new(aim_lean * 2.5, 0.04, -3.6 - 0.40 * weight_lift);
                (land_pos.lerp(port_pos, portrait), land_tgt.lerp(port_tgt, portrait))
            }
            Phase::Sliding => match self.sim.sweepable() {
                Some(b) => {
                    let w = to_world(b.pos);
                    let blend = smoothstep(6.5, 14.0, b.pos.y);
                    let pos = Vec3::new(
                        w.x * 0.5,
                        2.55 + portrait * 1.5,
                        w.z + 4.4 + portrait * 1.9,
                    );
                    let tgt = Vec3::new(w.x * 0.7, 0.12, w.z - 4.4);
                    (pos.lerp(house_pos, blend), tgt.lerp(house_tgt, blend))
                }
                None => (house_pos, house_tgt),
            },
            Phase::EndOver => (
                Vec3::new(0.0, 7.6, -11.6).lerp(Vec3::new(0.0, 11.5, -10.5), portrait),
                Vec3::new(0.0, 0.0, -19.7),
            ),
            // Tilt up a little so the house sits below the result card.
            Phase::GameOver => (
                Vec3::new(0.0, 7.0, -10.6).lerp(Vec3::new(0.0, 11.5, -9.5), portrait),
                Vec3::new(0.0, 0.0, -22.0),
            ),
            _ => (house_pos, house_tgt),
        }
    }

    fn body_model(pos: Vec2, angle: f32) -> Mat4 {
        Mat4::from_translation(to_world(pos)) * Mat4::from_rotation_y(-angle)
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
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let t = self.clock;

        let (want_pos, want_tgt) = self.desired_camera(aspect);
        let cam_rate = if self.ceremony.is_delivering() {
            6.2
        } else if self.sim.phase == Phase::Sliding {
            5.0
        } else {
            4.2
        };
        let k = (1.0 - (-cam_rate * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos += (want_pos - self.cam_pos) * k;
        self.cam_target += (want_tgt - self.cam_target) * k;
        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        let cam_pos = self.cam_pos + shake;
        let cam_target = self.cam_target + shake * 0.4;
        let proj = glam::camera::rh::proj::opengl::perspective(
            50.0_f32.to_radians(),
            aspect,
            0.3,
            190.0,
        );
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let tee = to_world(Vec2::new(0.0, TEE_Y));
        let glow_pulse = 0.5 + 0.5 * (t * 1.6).sin();
        let active_2p = self.active_2p_team();
        let at_hack_view = self.ceremony.is_delivering()
            || (self.sim.phase == Phase::Aiming
                && !self.house_peek_active()
                && !self.flow.is_handoff_active()
                && (!self.flow.menu_open || self.flow.has_started));
        let follow_light = if let Some(b) = self.sim.sweepable() {
            (to_world(b.pos) + Vec3::new(0.0, 1.1, -0.6), [0.55, 0.60, 0.70])
        } else if at_hack_view {
            let tint = match active_2p {
                Some(Team::Red) => [1.0, 0.62, 0.58],
                Some(Team::Blue) => [0.58, 0.82, 1.0],
                None => [0.95, 0.82, 0.62],
            };
            (Vec3::new(0.0, 2.3, 0.9), tint)
        } else {
            match active_2p {
                Some(Team::Red) => (
                    Vec3::new(-1.8, 2.6, -(TEE_Y - 1.5)),
                    [0.95, 0.34, 0.38],
                ),
                Some(Team::Blue) => (
                    Vec3::new(1.8, 2.6, -(TEE_Y - 1.5)),
                    [0.30, 0.62, 1.0],
                ),
                None => (Vec3::new(0.0, 2.4, -(TEE_Y + 3.0)), [0.60, 0.42, 0.24]),
            }
        };
        let lx = SHEET_HALF_W + 0.42;
        let env = LightingEnv {
            clear_color: [0.03, 0.05, 0.13],
            fog_color: [0.07, 0.11, 0.24],
            light_dir: Vec3::new(-0.38, 0.80, 0.46).normalize(),
            key_color: [0.80, 0.88, 1.04],
            sky_color: [0.42, 0.58, 0.92],
            ground_color: [0.22, 0.28, 0.46],
            point_pos: [
                tee + Vec3::Y * 2.4,
                Vec3::new(-lx, 2.5, -(TEE_Y - 3.4)),
                Vec3::new(lx, 2.5, -(TEE_Y - 3.4)),
                follow_light.0,
            ],
            point_col: [
                [
                    0.30 + 0.12 * glow_pulse,
                    0.62 + 0.16 * glow_pulse,
                    0.74 + 0.16 * glow_pulse,
                ],
                [0.95, 0.68, 0.36],
                [0.95, 0.68, 0.36],
                follow_light.1,
            ],
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let white = [1.0, 1.0, 1.0];
        let r = &self.renderer;
        let m = &self.meshes;
        r.draw_mesh(&m.surroundings, Mat4::IDENTITY, white, 0.14, 0.0);
        r.draw_mesh(&m.ice, Mat4::IDENTITY, white, 0.85, 0.06);
        let ring_glow = 0.34 + 0.12 * glow_pulse;
        r.draw_mesh(&m.markings, Mat4::IDENTITY, white, 0.5, ring_glow);
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        r.draw_mesh(&m.sky, Mat4::IDENTITY, [twinkle, twinkle, twinkle], 0.0, 1.0);

        // Aurora curtains rippling behind the pines.
        for i in 0..30 {
            let f = i as f32 / 29.0;
            let wave = (f * 9.0 + t * 0.35).sin();
            let height = 13.0 + 6.0 * (f * 5.0 - t * 0.22).sin() + 3.0 * wave;
            let base = Mat4::from_translation(Vec3::new(
                -52.0 + f * 104.0,
                9.0 + 2.5 * wave,
                -80.0 + 2.0 * wave,
            )) * Mat4::from_scale(Vec3::new(3.7, height, 1.0));
            let tint = [
                0.20 + 0.45 * smoothstep(0.5, 1.0, f),
                0.95 - 0.35 * smoothstep(0.5, 1.0, f),
                0.60 + 0.35 * f,
            ];
            let alpha = 0.16 + 0.22 * (0.5 + 0.5 * (f * 13.0 + t * 0.8).sin());
            r.draw_translucent(&m.aurora, base, tint, 1.0, alpha);
        }

        // Swept ice: glossy polished patches wherever the brooms have been.
        for row in 0..ICE_ROWS {
            for col in 0..ICE_COLS {
                let s = self.sim.ice.cell(col, row);
                if s < 0.06 {
                    continue;
                }
                let c = IceSheet::cell_center(col, row);
                if c.x.abs() > SHEET_HALF_W {
                    continue;
                }
                r.draw_translucent(
                    &m.slick,
                    Mat4::from_translation(to_world(c)),
                    [0.22, 0.56, 1.0],
                    0.85,
                    s * 0.42,
                );
            }
        }
        // Soft halo over the house (subtly tinted toward active team in 2P hot-seat).
        let halo_tint = match active_2p {
            Some(Team::Red) => [1.0, 0.44, 0.50],
            Some(Team::Blue) => [0.38, 0.78, 1.0],
            None => [0.45, 0.92, 1.0],
        };
        let halo_alpha = if active_2p.is_some() {
            0.09 + 0.06 * glow_pulse
        } else {
            0.05 + 0.05 * glow_pulse
        };
        r.draw_translucent(
            &m.glow,
            Mat4::from_translation(tee + Vec3::Y * 0.03)
                * Mat4::from_scale(Vec3::splat(HOUSE_R * 1.22)),
            halo_tint,
            1.0,
            halo_alpha,
        );

        // Fans on the terraces: Red on the left, Blue on the right.
        for (ti, side) in [(0_usize, -1.0_f32), (1, 1.0)] {
            let team = if ti == 0 { Team::Red } else { Team::Blue };
            let turn_hype = if active_2p == Some(team) { 0.11 } else { 0.03 };
            let emissive = if active_2p == Some(team) {
                0.12 + 0.06 * glow_pulse
            } else {
                0.04
            };
            for k in 0..6 {
                let y = TEE_Y - 4.9 + k as f32 * 1.45;
                let phase = t * (7.0 + ti as f32) + k as f32 * 1.9;
                let hop = phase.sin().abs() * (turn_hype + 0.32 * self.cheer[ti].min(1.0));
                let model = Mat4::from_translation(Vec3::new(
                    side * (SHEET_HALF_W + 1.0),
                    0.08 + hop,
                    -y,
                )) * Mat4::from_rotation_y(side * FRAC_PI_2 + 0.25 * (phase * 0.5).sin());
                r.draw_mesh(&m.standing[ti], model, white, 0.25, emissive);
            }
        }

        // Compute the live human preview early so both the skip and the path ribbon can use it.
        let human_preview = if self.human_aiming() {
            Some(self.sim.predict(self.meter.current_shot()))
        } else {
            None
        };

        // Team Skip behind the house calling the line with a broom.
        if !matches!(self.sim.phase, Phase::EndOver | Phase::GameOver)
            && (!self.flow.menu_open || self.flow.has_started)
        {
            let skip_team = self
                .ceremony
                .pose()
                .map(|p| p.team)
                .or_else(|| self.sim.delivered_body().and_then(|b| b.team()))
                .unwrap_or(self.sim.current);
            let skip_x = if let Some(preview) = &human_preview {
                let end = *preview.points.last().unwrap_or(&Vec2::ZERO);
                (end.x * 0.55).clamp(-1.45, 1.45)
            } else {
                (t * 0.9).sin() * 0.25
            };
            let skip_hop = if self.sim.phase == Phase::Sliding {
                (t * 10.0).sin().abs() * 0.10
            } else {
                (t * 3.0).sin().abs() * 0.02
            };
            let skip_base = Mat4::from_translation(
                to_world(Vec2::new(skip_x, BACK_Y + 0.72)) + Vec3::Y * skip_hop,
            ) * Mat4::from_rotation_y(std::f32::consts::PI);
            let skip_mesh = &m.standing[skip_team.index()];
            r.draw_shadow(skip_mesh, skip_base, 0.0);
            r.draw_mesh(skip_mesh, skip_base, white, 0.25, 0.08);
            let tap = if self.sim.phase == Phase::Aiming {
                (t * 5.5).sin().abs() * 0.06
            } else {
                0.0
            };
            let skip_broom = skip_base * Mat4::from_translation(Vec3::new(0.12, tap, 0.0));
            r.draw_mesh(&m.brooms[skip_team.index()], skip_broom, white, 0.2, 0.12);
        }

        // Stones (belly-sliding penguins) and snowmen.
        let shot_team = self.sim.house_count();
        for b in self.sim.bodies.iter().filter(|b| b.in_play) {
            match b.kind {
                BodyKind::Stone(team) => {
                    let speed = b.vel.length();
                    let wobble = Mat4::from_rotation_z(
                        (t * 9.0 + b.id as f32).sin() * 0.05 * speed.min(1.0),
                    );
                    let model = Self::body_model(b.pos, b.angle) * wobble;
                    let mesh = &m.sliders[team.index()];
                    r.draw_shadow(mesh, model, 0.0);
                    // Stones currently counting get a gentle pulse of team glow.
                    let counting = shot_team.winner == Some(team)
                        && b.in_house()
                        && !matches!(self.sim.phase, Phase::Sliding);
                    let emissive = if counting {
                        0.16 + 0.10 * glow_pulse
                    } else {
                        0.05
                    };
                    r.draw_mesh(mesh, model, white, 0.5, emissive);
                }
                BodyKind::Snowman => {
                    let model = Self::body_model(b.pos, b.angle);
                    r.draw_shadow(&m.snowman, model, 0.0);
                    r.draw_mesh(&m.snowman, model, white, 0.2, 0.03);
                }
            }
        }

        // Delivering curler penguin & poised stone at the hack (aiming, backswing, lunge, release & follow-through).
        let mut ready_stone_pos: Option<Vec2> = None;
        if let Some(pose) = self.ceremony.pose() {
            let ti = pose.team.index();
            if pose.lunge >= 0.35 {
                let crouch_y = -0.045 * pose.crouch;
                let lean = (1.0 - pose.lunge) * 0.16 - 0.08 * pose.crouch;
                let model = Mat4::from_translation(to_world(pose.thrower_pos) + Vec3::Y * crouch_y)
                    * Mat4::from_rotation_y(-pose.thrower_yaw)
                    * Mat4::from_rotation_x(lean);
                r.draw_shadow(&m.curlers[ti], model, 0.0);
                r.draw_mesh(&m.curlers[ti], model, white, 0.30, 0.07);
            } else {
                let hop = (t * 11.0).sin().abs() * 0.09 * pose.salute;
                let base = Mat4::from_translation(to_world(pose.thrower_pos) + Vec3::Y * hop)
                    * Mat4::from_rotation_y(-pose.thrower_yaw);
                r.draw_shadow(&m.standing[ti], base, 0.0);
                r.draw_mesh(&m.standing[ti], base, white, 0.25, 0.07);
                let wave = Mat4::from_rotation_x(0.45 * pose.salute + 0.18 * (t * 12.0).sin() * pose.salute);
                r.draw_mesh(&m.brooms[ti], base * wave, white, 0.2, 0.10);
            }
            if let Some((stone_pos, stone_ang)) = pose.held_stone {
                let model = Self::body_model(stone_pos, stone_ang);
                r.draw_shadow(&m.sliders[ti], model, 0.0);
                r.draw_mesh(&m.sliders[ti], model, white, 0.5, 0.08);
            }
        } else if self.sim.phase == Phase::Aiming
            && self.sim.stones_left[self.sim.current.index()] > 0
            && (!self.flow.menu_open || self.flow.has_started)
        {
            let team = self.sim.current;
            let ti = team.index();
            let (aim, backswing, handle) = if self.human_aiming() {
                let bs = if self.meter.stage() == MeterStage::Weight {
                    self.meter.power()
                } else {
                    0.0
                };
                (self.meter.aim(), bs, self.meter.handle)
            } else if self.is_cpu(team) {
                let cpu_aim = (t * 2.2).sin() * 0.05;
                let cpu_bs = smoothstep(0.25, 0.85, self.think_t) * 0.45;
                (cpu_aim, cpu_bs, 1.0)
            } else {
                (0.0, 0.0, self.meter.handle)
            };
            let (thrower_pos, stone_pos, stone_ang) = hack_ready_pose(aim, backswing, handle);
            ready_stone_pos = Some(stone_pos);

            // Curler poised in the hack: gently breathing in Aim, crouching deeper as Weight pulls back.
            let breathe = (t * 3.4).sin() * 0.015 * (1.0 - backswing);
            let pitch = 0.22 * (1.0 - backswing) - 0.08 * backswing;
            let curler_model = Mat4::from_translation(to_world(thrower_pos) + Vec3::Y * breathe)
                * Mat4::from_rotation_y(-aim)
                * Mat4::from_rotation_x(pitch);
            r.draw_shadow(&m.curlers[ti], curler_model, 0.0);
            r.draw_mesh(&m.curlers[ti], curler_model, white, 0.30, 0.07);

            // Penguin-stone waiting in front of the curler, rocking subtly to hint at its curl handle.
            let curl_hint_wiggle = (t * 4.4).sin() * 0.045 * handle.signum();
            let stone_model = Self::body_model(stone_pos, stone_ang + curl_hint_wiggle);
            r.draw_shadow(&m.sliders[ti], stone_model, 0.0);
            r.draw_mesh(&m.sliders[ti], stone_model, white, 0.5, 0.09);
        }

        // Stones and snowmen tumbling out of play.
        for g in &self.ghosts {
            let frac = (g.ttl / g.max_ttl).clamp(0.0, 1.0);
            let model = Mat4::from_translation(g.pos)
                * Mat4::from_rotation_y(g.yaw)
                * Mat4::from_rotation_x((1.0 - frac) * g.spin * 0.35)
                * Mat4::from_scale(Vec3::splat(0.25 + 0.75 * frac));
            let mesh = match g.kind {
                BodyKind::Stone(team) => &m.sliders[team.index()],
                BodyKind::Snowman => &m.snowman,
            };
            r.draw_mesh(mesh, model, white, 0.3, 0.0);
        }

        // Sweepers: wait poised beside the delivery lane during aim/ceremony, then glide in to scrub.
        if let Some(b) = self.sim.sweepable() {
            if let Some(team) = b.team() {
                let dir = b.vel.normalize_or_zero();
                let perp = Vec2::new(dir.y, -dir.x);
                let level = self.sim.sweep_level;
                let join = smoothstep(0.0, 2.6, b.pos.y);
                for (k, side) in [(0, -1.0_f32), (1, 1.0)] {
                    let ahead = 0.86 + k as f32 * 0.3;
                    let ready_p = Vec2::new(side * 1.18, 2.25 + k as f32 * 0.55);
                    let escort_p = b.pos + dir * ahead + perp * (side * 0.44);
                    let p = ready_p.lerp(escort_p, join);
                    let facing = to_world(-perp * side);
                    let escort_yaw = (-facing.x).atan2(-facing.z);
                    let ready_yaw = side * 1.15;
                    let yaw = ready_yaw + (escort_yaw - ready_yaw) * join;
                    let bob = (t * 15.0 + k as f32 * 1.6).sin().abs() * 0.035;
                    let base = Mat4::from_translation(to_world(p) + Vec3::Y * bob)
                        * Mat4::from_rotation_y(yaw);
                    let mesh = &m.standing[team.index()];
                    r.draw_shadow(mesh, base, 0.0);
                    r.draw_mesh(mesh, base, white, 0.25, 0.05);
                    let scrub = (t * 30.0 + k as f32 * 2.1).sin() * 0.11 * level;
                    let broom = base * Mat4::from_translation(Vec3::new(scrub * 0.6, 0.0, scrub));
                    r.draw_mesh(&m.brooms[team.index()], broom, white, 0.2, 0.1);
                }
            }
        } else if (self.sim.phase == Phase::Aiming || self.ceremony.is_delivering())
            && (!self.flow.menu_open || self.flow.has_started)
            && !self.flow.is_handoff_active()
        {
            let team = self
                .ceremony
                .pose()
                .map(|p| p.team)
                .unwrap_or(self.sim.current);
            let ti = team.index();
            let lean_in = if self.ceremony.is_delivering() { 0.14 } else { 0.0 };
            for (k, side) in [(0, -1.0_f32), (1, 1.0)] {
                let p = Vec2::new(side * (1.18 - lean_in), 2.25 + k as f32 * 0.55);
                let bob = (t * 5.0 + k as f32 * 1.8).sin().abs() * 0.02;
                let base = Mat4::from_translation(to_world(p) + Vec3::Y * bob)
                    * Mat4::from_rotation_y(side * 1.15);
                r.draw_shadow(&m.standing[ti], base, 0.0);
                r.draw_mesh(&m.standing[ti], base, white, 0.25, 0.05);
                r.draw_mesh(&m.brooms[ti], base, white, 0.2, 0.09);
            }
        }

        // Sweep read for a human stone on its way: a bright ring where it stops if the brooms
        // lift now, a pale ring where flat-out sweeping would carry it, and the stretch between.
        let forecast = match self.sim.sweepable().and_then(|b| b.team()) {
            Some(team) if !self.is_cpu(team) && self.flow.is_live_play() => {
                self.sim.sweep_forecast().map(|f| (team, f))
            }
            _ => None,
        };
        if let Some((team, f)) = forecast {
            let casing = [0.03, 0.07, 0.17];
            let pale = [0.86, 0.95, 1.0];
            let ring = |pos: Vec2, scale: f32, color: [f32; 3]| {
                let at = to_world(pos);
                let model = Mat4::from_translation(at)
                    * Mat4::from_scale(Vec3::new(scale * 1.18, 1.0, scale * 1.18));
                r.draw_mesh(&m.ring, model, casing, 0.0, 0.95);
                let model = Mat4::from_translation(at + Vec3::Y * 0.012)
                    * Mat4::from_scale(Vec3::new(scale, 1.0, scale));
                r.draw_mesh(&m.ring, model, color, 0.0, 0.95);
            };
            if let Some(swept) = f.swept {
                ring(swept, 0.78, pale);
            }
            if let Some(coast) = f.coast {
                ring(coast, 1.0 + 0.06 * (t * 7.0).sin(), team_color(team));
            }
            if let (Some(coast), Some(swept)) = (f.coast, f.swept) {
                let (p0, p1) = (to_world(coast), to_world(swept));
                let delta = p1 - p0;
                let len = delta.length();
                if len > 0.7 {
                    let model = Mat4::from_translation((p0 + p1) * 0.5 + Vec3::Y * 0.006)
                        * Mat4::from_rotation_y(delta.x.atan2(delta.z))
                        * Mat4::from_scale(Vec3::new(0.8, 1.0, len - 0.62));
                    r.draw_mesh(&m.dash, model, pale, 0.0, 0.7);
                }
            }
        }

        // Live path preview for the human thrower (replaces the old floating 2D timing meter).
        if let Some(preview) = human_preview {
            let end = *preview.points.last().unwrap_or(&Vec2::ZERO);
            let in_house = end.distance(Vec2::new(0.0, TEE_Y)) <= HOUSE_R + STONE_R;
            let tint = match preview.outcome {
                PreviewOutcome::Hits => [1.0, 0.55, 0.20],
                PreviewOutcome::LeavesSheet => [1.0, 0.30, 0.34],
                PreviewOutcome::Stops if in_house => [0.32, 1.0, 0.52],
                PreviewOutcome::Stops if end.y - STONE_R < HOG_Y => [1.0, 0.30, 0.34],
                PreviewOutcome::Stops => [1.0, 0.86, 0.30],
            };
            let is_weight = self.meter.stage() == MeterStage::Weight;
            // Solid bright ribbon over a wider dark casing, emerging directly from the poised stone.
            let casing = [0.03, 0.07, 0.17];
            let mut pts = Vec::with_capacity(preview.points.len() + 1);
            if let Some(sp) = ready_stone_pos {
                pts.push(sp);
            }
            pts.extend_from_slice(&preview.points);
            for (width, lift, color) in [(2.7, 0.0, casing), (1.45, 0.008, tint)] {
                for i in 0..pts.len().saturating_sub(1) {
                    let (p0, p1) = (to_world(pts[i]), to_world(pts[i + 1]));
                    let delta = p1 - p0;
                    let len = delta.length();
                    if len < 0.005 {
                        continue;
                    }
                    let model = Mat4::from_translation((p0 + p1) * 0.5 + Vec3::Y * lift)
                        * Mat4::from_rotation_y(delta.x.atan2(delta.z))
                        * Mat4::from_scale(Vec3::new(width, 1.0, len + 0.04));
                    r.draw_mesh(&m.dash, model, color, 0.0, 0.95);
                }
            }
            let base_scale = if is_weight { 1.18 } else { 1.0 };
            let pulse = base_scale
                * if preview.outcome == PreviewOutcome::Hits {
                    1.15 + 0.2 * (t * 13.0).sin()
                } else if in_house && is_weight {
                    1.08 + 0.10 * (t * 8.0).sin()
                } else {
                    1.0 + 0.06 * (t * 6.0).sin()
                };
            if preview.outcome == PreviewOutcome::Stops {
                let mut swept_sim = self.sim.fork();
                swept_sim.throw(self.meter.current_shot());
                if let Some(reach) = swept_sim.sweep_forecast().and_then(|f| f.swept) {
                    let model = Mat4::from_translation(to_world(reach) + Vec3::Y * 0.004)
                        * Mat4::from_scale(Vec3::new(0.78, 1.0, 0.78));
                    r.draw_mesh(&m.ring, model, [0.86, 0.95, 1.0], 0.0, 0.8);
                }
            }
            let at = to_world(end);
            let model = Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(pulse * 1.18, 1.0, pulse * 1.18));
            r.draw_mesh(&m.ring, model, casing, 0.0, 0.95);
            let model = Mat4::from_translation(at + Vec3::Y * 0.012) * Mat4::from_scale(Vec3::new(pulse, 1.0, pulse));
            r.draw_mesh(&m.ring, model, tint, 0.0, 0.95);
        }

        // Ice chips & confetti
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(
                glam::EulerRot::YXZ,
                t * 7.0 + p.spin_phase,
                t * 5.0 + p.spin_phase,
                0.0,
            );
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            r.draw_mesh(&m.spark, model, p.color, 0.1, 0.8);
        }

        // Gentle snowfall
        for flake in &self.snow {
            r.draw_mesh(
                &m.snow,
                Mat4::from_translation(flake.pos),
                [0.96, 0.98, 1.0],
                0.0,
                0.8,
            );
        }

        view_proj
    }
}

/// Small path glyph for a curl pad: a stone track that bends left or right at the far end.
fn curl_icon(left: bool) -> String {
    let flip = if left { " transform=\"translate(24 0) scale(-1 1)\"" } else { "" };
    format!(
        "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><g{flip} fill=\"none\" stroke=\"currentColor\" \
         stroke-width=\"2.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\
         <path d=\"M8 21 V12 Q8 5 17 5\"/><path d=\"M13.5 1.5 L17.5 5 L13.5 8.5\"/></g></svg>"
    )
}

fn record_key(mode: Mode) -> String {
    format!("penguin-curling.record.{}", mode.storage_tag())
}

fn load_record(window: &Window, mode: Mode) -> [u32; 3] {
    let mut out = [0; 3];
    let stored = window
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(&record_key(mode)).ok().flatten());
    if let Some(text) = stored {
        for (slot, part) in out.iter_mut().zip(text.split(',')) {
            *slot = part.parse().unwrap_or(0);
        }
    }
    out
}

fn save_record(window: &Window, mode: Mode, record: [u32; 3]) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(
            &record_key(mode),
            &format!("{},{},{}", record[0], record[1], record[2]),
        );
    }
}

fn extract_data_action(ev: &Event) -> Option<String> {
    let target = ev.target()?;
    let el = target.dyn_into::<Element>().ok()?;
    let action_el = el.closest("[data-action]").ok()??;
    action_el.get_attribute("data-action")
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
                st.borrow_mut().handle_primary_tap(now_ms());
            } else if ev.button() == 2 {
                let mut s = st.borrow_mut();
                if s.human_aiming() {
                    s.house_peek_hold = true;
                }
            }
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if ev.button() == 2 {
                st.borrow_mut().house_peek_hold = false;
            }
        });
        window
            .add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerup bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            st.borrow_mut().house_peek_hold = false;
        });
        window
            .add_event_listener_with_callback("blur", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("blur bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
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

    // Delegated clicks for the Start / Mode Picker modal.
    if let Some(menu) = document.get_element_by_id("curling-menu") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            ev.stop_propagation();
            if let Some(action) = extract_data_action(&ev) {
                st.borrow_mut().handle_overlay_action(&action);
            } else if ev
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .is_some_and(|e| e.id() == "curling-menu")
            {
                // Clicking backdrop outside the card resumes if a match is already underway.
                st.borrow_mut().resume_from_menu();
            }
        });
        menu.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("curling-menu bind failed: {e:?}"))?;
        cb.forget();
    }

    // Click/tap anywhere on the 2P Hot-Seat Handoff overlay to confirm Ready.
    if let Some(handoff) = document.get_element_by_id("curling-handoff") {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            ev.stop_propagation();
            if ev.button() == 0 {
                st.borrow_mut().dismiss_handoff(now_ms());
            }
        });
        handoff
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("curling-handoff bind failed: {e:?}"))?;
        cb.forget();
    }

    // Delegated clicks for Game Over result card actions (Rematch / Switch Mode).
    if let Some(board) = document.get_element_by_id("hud-scoreboard") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            if let Some(action) = extract_data_action(&ev) {
                ev.stop_propagation();
                st.borrow_mut().handle_overlay_action(&action);
            }
        });
        board
            .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("hud-scoreboard bind failed: {e:?}"))?;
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
    bind_button("btn-alley", AppState::open_mode_menu)?;
    bind_button("btn-cam-view", AppState::toggle_camera_view)?;
    bind_button("curl-left", |s: &mut AppState| s.set_curl(-1.0))?;
    bind_button("curl-right", |s: &mut AppState| s.set_curl(1.0))?;
    bind_button("btn-reset", AppState::new_game)?;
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
