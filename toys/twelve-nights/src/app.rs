//! Browser front end: input, camera, HUD and drawing. All the rules live in `sim`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, WheelEvent, Window};

use crate::bot::{Bot, Strategy};
use crate::scene::{self, CHUNKS_PER_SIDE};
use crate::sim::{
    Action, BRAZIER_RADIUS, BuildError, Event, FUEL_CAP, Goal, Item, Kind, MAX_BOUNCE, NIGHT_SECS, ORE_CAP, PARTS_GOAL,
    Phase, Sim, Status, Structure, ToyKind, ToyState, WOOD_CAP,
};
use crate::world::{Dir, HARVEST_REACH, NodeKind, Tile};

const BEST_KEY: &str = "twelve-nights-best-spare";
const WINS_KEY: &str = "twelve-nights-wins";
/// Milliseconds after the night ends before a tap starts the next one.
const RETRY_DELAY_MS: f64 = 900.0;

const HUD_HTML: &str = r#"
<div class="tn-row tn-clock" title="The night">
  <span class="tn-moon"></span>
  <div class="tn-track tn-night"><i id="tn-night-fill"></i></div>
  <span class="tn-sun"></span>
  <b id="tn-clock-label">9:00</b>
</div>
<div class="tn-row"><label>Warmth</label><div id="tn-warm" class="tn-track tn-warm"><i id="tn-warm-fill"></i></div></div>
<div class="tn-row"><label>Sleigh</label><div class="tn-track tn-sleigh"><i id="tn-sleigh-fill"></i><span id="tn-sleigh-label">0 / 36 runners</span></div></div>
<div class="tn-pockets">
  <span class="tn-chip tn-c-wood"><i></i><b id="tn-wood">0</b><small>/16 wood</small></span>
  <span class="tn-chip tn-c-ore"><i></i><b id="tn-ore">0</b><small>/8 ore</small></span>
  <span class="tn-chip tn-c-part"><i></i><b id="tn-part">0</b><small>/8 runners</small></span>
</div>
"#;

const INTRO_HTML: &str = r#"
<h2>Twelve Nights</h2>
<p class="tn-intro-sub">Night One &mdash; the sleigh is down.</p>
<ul>
  <li><b>Stay warm.</b> Fires keep you alive and thaw your wind-up toys. Fires eat wood.</li>
  <li><b>Wake the toys.</b> Nutcrackers chop pines, Tin-Bots mine star ore, Teddies hammer runners, and Trampolines bounce cargo across the snow.</li>
  <li><b>Fit 36 runners</b> to the sleigh before dawn. Star ore glows out in the cold.</li>
</ul>
<p class="tn-intro-keys">Click to walk &amp; use &bull; WASD + Space &bull; 1&ndash;5 toys &bull; drag trampolines to aim &bull; R turn &bull; H hop &bull; X pack up</p>
<p class="tn-intro-go">Tap or press any key to begin</p>
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    None,
    Build(Kind),
    Remove,
}

/// A DOM element whose text/style/class we only touch when they actually change.
#[derive(Default)]
struct Dom {
    el: Option<HtmlElement>,
    text: String,
    style: String,
    class: String,
    html: String,
}

impl Dom {
    fn new(el: Option<HtmlElement>) -> Self {
        Self {
            el,
            ..Default::default()
        }
    }

    fn text(&mut self, s: &str) {
        if self.text != s {
            self.text.clear();
            self.text.push_str(s);
            if let Some(el) = &self.el {
                el.set_text_content(Some(s));
            }
        }
    }

    fn html(&mut self, s: &str) {
        if self.html != s {
            self.html.clear();
            self.html.push_str(s);
            if let Some(el) = &self.el {
                el.set_inner_html(s);
            }
        }
    }

    fn style(&mut self, s: &str) {
        if self.style != s {
            self.style.clear();
            self.style.push_str(s);
            if let Some(el) = &self.el {
                let _ = el.set_attribute("style", s);
            }
        }
    }

    fn class(&mut self, s: &str) {
        if self.class != s {
            self.class.clear();
            self.class.push_str(s);
            if let Some(el) = &self.el {
                el.set_class_name(s);
            }
        }
    }
}

struct Hud {
    sub: Dom,
    status: Dom,
    layer: Dom,
    card: Dom,
    mute: Dom,
    night_fill: Dom,
    clock: Dom,
    warm: Dom,
    warm_fill: Dom,
    sleigh_fill: Dom,
    sleigh_label: Dom,
    wood: Dom,
    ore: Dom,
    part: Dom,
    tools: Vec<Dom>,
    rot: Dom,
    rot_label: Dom,
    del: Dom,
    frost: Dom,
    intro: Dom,
    mark_ore: Dom,
    mark_camp: Dom,
}

struct Meshes {
    ore: GpuMesh,
    rubble: GpuMesh,
    sleigh: GpuMesh,
    gifts: GpuMesh,
    campfire: GpuMesh,
    flame: GpuMesh,
    embers: GpuMesh,
    brazier: GpuMesh,
    trampoline_base: GpuMesh,
    trampoline_pad: GpuMesh,
    windup_key: GpuMesh,
    nutcracker_box: GpuMesh,
    nutcracker_lid: GpuMesh,
    miner_box: GpuMesh,
    miner_lid: GpuMesh,
    workshop: GpuMesh,
    teddy: GpuMesh,
    hammer: GpuMesh,
    nutcracker_body: GpuMesh,
    nutcracker_leg: GpuMesh,
    nutcracker_arm: GpuMesh,
    tinbot_body: GpuMesh,
    tinbot_leg: GpuMesh,
    tinbot_arm: GpuMesh,
    wood: GpuMesh,
    ore_item: GpuMesh,
    part: GpuMesh,
    elf_body: GpuMesh,
    elf_leg: GpuMesh,
    elf_arm: GpuMesh,
    arrow: GpuMesh,
    landing_ring: GpuMesh,
    reach: GpuMesh,
    tile_outline: GpuMesh,
    bay: GpuMesh,
    marker: GpuMesh,
    gem: GpuMesh,
}

struct Popup {
    pos: Vec3,
    text: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

struct Flake {
    pos: Vec3,
    fall: f32,
    phase: f32,
}

#[derive(Default)]
struct Keys {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    using: bool,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    renderer: Renderer,
    audio: SynthAudio,
    sim: Sim,
    bot: Option<Bot>,
    demo: bool,
    seed: u64,
    timestep: FixedTimestep,
    time: f32,
    last_time_ms: Option<f64>,
    now_ms: f64,
    started: bool,
    over_at_ms: f64,

    keys: Keys,
    tool: Tool,
    rot: Dir,
    /// Optional manual trampoline hop (`1..=MAX_BOUNCE`); `None` auto-snaps to receivers.
    bounce_reach: Option<u8>,
    /// Tile where a click-drag trampoline aim started.
    aim_origin: Option<Tile>,
    pointer: Option<Vec2>,
    pointer_down: bool,
    drag_walk: bool,

    cam_target: Vec3,
    cam_pos: Vec3,
    zoom: f32,
    view_proj: Mat4,

    chunks: Vec<Option<GpuMesh>>,
    dirty: Vec<bool>,
    meshes: Meshes,
    rings: HashMap<(i32, i32, i32), (GpuMesh, bool)>,

    walk_phase: f32,
    snow: Vec<Flake>,
    popups: Vec<Popup>,
    toast: String,
    toast_ttl: f32,
    deliver_flash: f32,
    last_bounce_sfx: f32,
    hud: Hud,
    best: Option<u32>,
    wins: u32,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn clock(secs: f32) -> String {
    let s = secs.max(0.0).ceil() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn item_name(item: Item) -> &'static str {
    match item {
        Item::Wood => "wood",
        Item::Ore => "ore",
        Item::Part => "runner",
    }
}

fn dir_label(dir: Dir) -> &'static str {
    match dir {
        Dir::N => "\u{2191} north",
        Dir::E => "\u{2192} east",
        Dir::S => "\u{2193} south",
        Dir::W => "\u{2190} west",
    }
}

fn url_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == key).then(|| v.to_string())
    })
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window.document().ok_or_else(|| "window has no document".to_string())?;
        let get_el = |id: &str| {
            document
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        };

        build_dom(&document);
        if let Some(btn) = get_el("btn-reset") {
            btn.set_text_content(Some("New Night"));
        }
        if let Some(btn) = get_el("btn-alley") {
            let _ = btn.set_attribute("style", "display:none");
        }
        if let Some(meter) = get_el("hud-meter") {
            meter.set_hidden(true);
        }

        let hud = Hud {
            sub: Dom::new(get_el("hud-pins")),
            status: Dom::new(get_el("hud-status")),
            layer: Dom::new(get_el("hud-bubbles")),
            card: Dom::new(get_el("hud-scoreboard")),
            mute: Dom::new(get_el("btn-mute")),
            night_fill: Dom::new(get_el("tn-night-fill")),
            clock: Dom::new(get_el("tn-clock-label")),
            warm: Dom::new(get_el("tn-warm")),
            warm_fill: Dom::new(get_el("tn-warm-fill")),
            sleigh_fill: Dom::new(get_el("tn-sleigh-fill")),
            sleigh_label: Dom::new(get_el("tn-sleigh-label")),
            wood: Dom::new(get_el("tn-wood")),
            ore: Dom::new(get_el("tn-ore")),
            part: Dom::new(get_el("tn-part")),
            tools: (0..Kind::BUILDABLE.len())
                .map(|i| Dom::new(get_el(&format!("tn-tool-{i}"))))
                .collect(),
            rot: Dom::new(get_el("tn-rot")),
            rot_label: Dom::new(get_el("tn-rot-dir")),
            del: Dom::new(get_el("tn-del")),
            frost: Dom::new(get_el("tn-frost")),
            intro: Dom::new(get_el("tn-intro")),
            mark_ore: Dom::new(get_el("tn-mark-ore")),
            mark_camp: Dom::new(get_el("tn-mark-camp")),
        };

        let renderer = Renderer::from_canvas(&canvas)?;
        let up = |m| renderer.upload_mesh(&m);
        let meshes = Meshes {
            ore: up(scene::build_ore())?,
            rubble: up(scene::build_rubble())?,
            sleigh: up(scene::build_sleigh())?,
            gifts: up(scene::build_spilled_gifts())?,
            campfire: up(scene::build_campfire())?,
            flame: up(scene::build_flame())?,
            embers: up(scene::build_embers())?,
            brazier: up(scene::build_brazier())?,
            trampoline_base: up(scene::build_trampoline_base())?,
            trampoline_pad: up(scene::build_trampoline_pad())?,
            windup_key: up(scene::build_windup_key())?,
            nutcracker_box: up(scene::build_nutcracker_box())?,
            nutcracker_lid: up(scene::build_nutcracker_lid())?,
            miner_box: up(scene::build_miner_box())?,
            miner_lid: up(scene::build_miner_lid())?,
            workshop: up(scene::build_workshop())?,
            teddy: up(scene::build_teddy())?,
            hammer: up(scene::build_hammer())?,
            nutcracker_body: up(scene::build_nutcracker_body())?,
            nutcracker_leg: up(scene::build_nutcracker_leg())?,
            nutcracker_arm: up(scene::build_nutcracker_arm())?,
            tinbot_body: up(scene::build_tinbot_body())?,
            tinbot_leg: up(scene::build_tinbot_leg())?,
            tinbot_arm: up(scene::build_tinbot_arm())?,
            wood: up(scene::build_item(Item::Wood))?,
            ore_item: up(scene::build_item(Item::Ore))?,
            part: up(scene::build_item(Item::Part))?,
            elf_body: up(scene::build_elf_body())?,
            elf_leg: up(scene::build_elf_leg())?,
            elf_arm: up(scene::build_elf_arm())?,
            arrow: up(scene::build_arrow())?,
            landing_ring: up(scene::build_landing_ring())?,
            reach: up(scene::build_square_outline((HARVEST_REACH * 2 + 1) as f32, 0.09))?,
            tile_outline: up(scene::build_square_outline(1.0, 0.07))?,
            bay: up(scene::build_rect_outline(3.0, 2.0, 0.11))?,
            marker: up(scene::build_marker())?,
            gem: up(scene::build_gem())?,
        };

        let url = document.url().unwrap_or_default();
        let demo = url_param(&url, "demo").is_some();
        let seed = url_param(&url, "seed")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or_else(|| seed_from_clock(&window));
        let skip = url_param(&url, "skip")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.0);

        let mut snow_rng = Rng::new(1224);
        let snow = (0..150)
            .map(|_| Flake {
                pos: Vec3::new(
                    snow_rng.range_f32(-16.0, 16.0),
                    snow_rng.range_f32(0.0, 12.0),
                    snow_rng.range_f32(-16.0, 16.0),
                ),
                fall: snow_rng.range_f32(0.9, 2.0),
                phase: snow_rng.range_f32(0.0, TAU),
            })
            .collect();

        let mut sim = Sim::new(seed);
        // `?sandbox`: start with full pockets, for trying out toys & trampolines (and UI testing).
        if url_param(&url, "sandbox").is_some() {
            sim.player.wood = WOOD_CAP;
            sim.player.ore = ORE_CAP;
        }
        let start = sim.world.point(sim.player.pos);
        let n_chunks = (CHUNKS_PER_SIDE * CHUNKS_PER_SIDE) as usize;
        let mut app = Self {
            best: load_u32(&window, BEST_KEY),
            wins: load_u32(&window, WINS_KEY).unwrap_or(0),
            window,
            canvas,
            renderer,
            audio: SynthAudio::new(),
            sim,
            bot: demo.then(|| Bot::new(Strategy::Toyshop)),
            demo,
            seed,
            timestep: FixedTimestep::new(1.0 / 60.0),
            time: 0.0,
            last_time_ms: None,
            now_ms: 0.0,
            started: demo,
            over_at_ms: 0.0,
            keys: Keys::default(),
            tool: Tool::None,
            rot: Dir::N,
            bounce_reach: None,
            aim_origin: None,
            pointer: None,
            pointer_down: false,
            drag_walk: false,
            cam_target: start,
            cam_pos: start + Vec3::new(0.0, 12.0, 9.0),
            zoom: 1.0,
            view_proj: Mat4::IDENTITY,
            chunks: (0..n_chunks).map(|_| None).collect(),
            dirty: vec![true; n_chunks],
            meshes,
            rings: HashMap::new(),
            walk_phase: 0.0,
            snow,
            popups: Vec::new(),
            toast: String::new(),
            toast_ttl: 0.0,
            deliver_flash: 0.0,
            last_bounce_sfx: -1.0,
            hud,
        };
        if skip > 0.0 {
            let steps = (skip.min(NIGHT_SECS) * 60.0) as u32;
            for _ in 0..steps {
                if let Some(bot) = app.bot.as_mut() {
                    bot.update(&mut app.sim);
                }
                app.sim.step(1.0 / 60.0);
                app.sim.events.retain(|e| matches!(e, Event::Won | Event::Lost));
            }
            app.started = true;
            app.cam_target = app.sim.world.point(app.sim.player.pos);
        }
        Ok(app)
    }

    fn restart(&mut self, new_valley: bool) {
        if new_valley {
            self.seed = seed_from_clock(&self.window);
        }
        self.sim = Sim::new(self.seed);
        self.bot = self.demo.then(|| Bot::new(Strategy::Toyshop));
        self.timestep.reset();
        self.started = true;
        self.tool = Tool::None;
        self.rot = Dir::N;
        self.bounce_reach = None;
        self.aim_origin = None;
        self.popups.clear();
        self.toast_ttl = 0.0;
        self.dirty.iter_mut().for_each(|d| *d = true);
        self.cam_target = self.sim.world.point(self.sim.player.pos);
        self.hud.card.html("");
    }

    fn new_night(&mut self) {
        self.restart(true);
    }

    fn toggle_mute(&mut self) {
        self.audio.unlock();
        let muted = self.audio.toggle_mute();
        self.hud.mute.text(if muted { "SFX: OFF" } else { "SFX: ON" });
    }

    fn say(&mut self, text: &str) {
        self.toast.clear();
        self.toast.push_str(text);
        self.toast_ttl = 3.2;
    }

    fn select(&mut self, tool: Tool) {
        self.audio.unlock();
        self.start();
        self.tool = if self.tool == tool { Tool::None } else { tool };
        self.aim_origin = None;
        if self.tool != Tool::Build(Kind::Trampoline) {
            self.bounce_reach = None;
        }
        self.audio.play_note(1, 520.0, 640.0, 0.0, 0.05, 0.05);
    }

    fn rotate(&mut self) {
        self.rot = self.rot.cw();
        self.audio.play_note(1, 700.0, 760.0, 0.0, 0.04, 0.04);
    }

    fn cycle_hop(&mut self) {
        self.bounce_reach = match self.bounce_reach {
            None => Some(2),
            Some(r) if r < MAX_BOUNCE => Some(r + 1),
            Some(_) => None,
        };
        let label = match self.bounce_reach {
            None => "Trampoline hop: Auto (snaps to receivers, or 4 tiles)".to_string(),
            Some(r) => format!("Trampoline hop: {r} tiles (press H for Auto)"),
        };
        self.say(&label);
        self.audio.play_note(1, 560.0, 720.0, 0.0, 0.05, 0.045);
    }

    fn start(&mut self) {
        if !self.started {
            self.started = true;
            self.audio.play_wind_gust(0.5);
        }
    }

    /// The night is over and the result card has been up long enough: go again?
    fn maybe_retry(&mut self) -> bool {
        if self.sim.phase == Phase::Playing {
            return false;
        }
        if self.now_ms - self.over_at_ms > RETRY_DELAY_MS {
            self.restart(self.sim.phase == Phase::Won);
        }
        true
    }

    /// Effective `(dir, reach)` for a trampoline previewed or dragged at `tile`.
    fn trampoline_aim(&self, origin: Tile) -> (Dir, u8) {
        if self.aim_origin == Some(origin)
            && let Some(hover) = self.hover_tile()
            && hover != origin
        {
            let d = Vec2::new((hover.x - origin.x) as f32, (hover.z - origin.z) as f32);
            let dir = Dir::nearest(d);
            let along = match dir {
                Dir::N => origin.z - hover.z,
                Dir::S => hover.z - origin.z,
                Dir::E => hover.x - origin.x,
                Dir::W => origin.x - hover.x,
            };
            let reach = along.clamp(1, MAX_BOUNCE as i32) as u8;
            return (dir, reach);
        }
        let reach = self
            .bounce_reach
            .unwrap_or_else(|| self.sim.auto_bounce_reach(origin, self.rot));
        (self.rot, reach)
    }

    // ------------------------------------------------------------- picking

    fn project(&self, p: Vec3) -> Option<Vec2> {
        let clip = self.view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
        if clip.w <= 0.1 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let w = self.canvas.client_width().max(1) as f32;
        let h = self.canvas.client_height().max(1) as f32;
        Some(Vec2::new((ndc.x * 0.5 + 0.5) * w, (1.0 - (ndc.y * 0.5 + 0.5)) * h))
    }

    fn ray(&self, screen: Vec2) -> (Vec3, Vec3) {
        let w = self.canvas.client_width().max(1) as f32;
        let h = self.canvas.client_height().max(1) as f32;
        let ndc = Vec2::new(screen.x / w * 2.0 - 1.0, 1.0 - screen.y / h * 2.0);
        let inv = self.view_proj.inverse();
        let near = inv.project_point3(Vec3::new(ndc.x, ndc.y, -1.0));
        let far = inv.project_point3(Vec3::new(ndc.x, ndc.y, 1.0));
        (near, (far - near).normalize_or_zero())
    }

    fn pick_ground(&self, screen: Vec2) -> Option<Vec3> {
        let (origin, dir) = self.ray(screen);
        self.sim.world.raycast(origin, dir)
    }

    /// The tree, boulder, toybox or trampoline under the pointer.
    fn pick_object(&self, screen: Vec2, ground: Vec3) -> Option<Tile> {
        let (origin, dir) = self.ray(screen);
        let around = Tile::of(Vec2::new(ground.x, ground.z));
        let mut best: Option<(f32, Tile)> = None;
        for dz in -1..=4 {
            for dx in -2..=2 {
                let t = around.offset(dx, dz);
                let height = if let Some(n) = self.sim.world.node_at(t) {
                    match n.kind {
                        NodeKind::Pine if n.amount > 0 => 1.9,
                        NodeKind::Pine => 0.3,
                        NodeKind::StarOre => 0.7,
                    }
                } else {
                    match self.sim.structure_at(t).map(|s| s.kind) {
                        Some(Kind::Trampoline) => 0.3,
                        Some(Kind::Sleigh) => 1.2,
                        Some(_) => 1.0,
                        None => continue,
                    }
                };
                let base = self.sim.world.point(t.center());
                for i in 0..=4 {
                    let p = base + Vec3::Y * (height * i as f32 / 4.0);
                    let along = (p - origin).dot(dir);
                    let miss = (origin + dir * along).distance(p);
                    if miss < 0.46 && best.is_none_or(|(a, _)| along < a) {
                        best = Some((along, t));
                    }
                }
            }
        }
        best.map(|(_, t)| t)
    }

    fn hover_tile(&self) -> Option<Tile> {
        let ground = self.pick_ground(self.pointer?)?;
        Some(Tile::of(Vec2::new(ground.x, ground.z)))
    }

    // --------------------------------------------------------------- input

    fn try_build(&mut self, kind: Kind, tile: Tile) -> bool {
        match self.sim.build(kind, tile, self.rot) {
            Ok(()) => {
                if kind != Kind::Trampoline {
                    self.tool = Tool::None;
                }
                true
            }
            Err(BuildError::TooFar) => {
                self.sim.set_goal(Goal::Walk(tile.center()));
                false
            }
            Err(err) => {
                self.say(err.message());
                self.audio.play_note(2, 190.0, 140.0, 0.0, 0.12, 0.05);
                false
            }
        }
    }

    fn pointer_down(&mut self, screen: Vec2) {
        self.audio.unlock();
        if !self.started {
            self.start();
            return;
        }
        if self.maybe_retry() || self.demo {
            return;
        }
        self.pointer = Some(screen);
        self.pointer_down = true;
        self.drag_walk = false;
        self.aim_origin = None;
        let Some(ground) = self.pick_ground(screen) else {
            return;
        };
        let flat = Vec2::new(ground.x, ground.z);
        match self.tool {
            Tool::None => match self.pick_object(screen, ground) {
                Some(tile) if self.sim.usable(tile) => self.sim.set_goal(Goal::Use(tile)),
                _ => {
                    self.sim.set_goal(Goal::Walk(flat));
                    self.drag_walk = true;
                }
            },
            Tool::Build(Kind::Trampoline) => {
                let tile = Tile::of(flat);
                match self.sim.can_build(Kind::Trampoline, tile) {
                    Ok(()) => {
                        // Start aiming: releasing here places with auto-snap, dragging aims to exact tile!
                        self.aim_origin = Some(tile);
                    }
                    Err(BuildError::TooFar) => {
                        self.sim.set_goal(Goal::Walk(tile.center()));
                    }
                    Err(err) => {
                        self.say(err.message());
                        self.audio.play_note(2, 190.0, 140.0, 0.0, 0.12, 0.05);
                    }
                }
            }
            Tool::Build(kind) => {
                self.try_build(kind, Tile::of(flat));
            }
            Tool::Remove => {
                let tile = self
                    .pick_object(screen, ground)
                    .filter(|t| self.sim.structure_at(*t).is_some())
                    .unwrap_or(Tile::of(flat));
                if !self.sim.remove(tile) {
                    match self.sim.structure_at(tile).map(|s| s.kind) {
                        Some(Kind::Sleigh | Kind::Campfire) => self.say("That stays where it is"),
                        Some(_) => self.sim.set_goal(Goal::Walk(tile.center())),
                        None => self.sim.set_goal(Goal::Walk(flat)),
                    }
                }
            }
        }
    }

    fn pointer_move(&mut self, screen: Vec2) {
        self.pointer = Some(screen);
        if !self.pointer_down || self.demo || self.sim.phase != Phase::Playing {
            return;
        }
        let Some(ground) = self.pick_ground(screen) else {
            return;
        };
        let flat = Vec2::new(ground.x, ground.z);
        if self.tool == Tool::None && self.drag_walk {
            self.sim.set_goal(Goal::Walk(flat));
        }
    }

    fn pointer_up(&mut self) {
        if let Some(origin) = self.aim_origin.take()
            && self.tool == Tool::Build(Kind::Trampoline)
            && !self.demo
            && self.sim.phase == Phase::Playing
        {
            let (dir, reach) = self.trampoline_aim(origin);
            self.rot = dir;
            if let Err(err) = self.sim.build_trampoline(origin, dir, reach) {
                match err {
                    BuildError::TooFar => self.sim.set_goal(Goal::Walk(origin.center())),
                    _ => {
                        self.say(err.message());
                        self.audio.play_note(2, 190.0, 140.0, 0.0, 0.12, 0.05);
                    }
                }
            }
        }
        self.pointer_down = false;
        self.drag_walk = false;
    }

    fn wheel(&mut self, delta: f32) {
        self.zoom = (self.zoom * (1.0 + delta.signum() * 0.1)).clamp(0.55, 1.7);
    }

    fn on_key(&mut self, ev: &KeyboardEvent, down: bool) {
        if down && (ev.ctrl_key() || ev.meta_key() || ev.alt_key()) {
            return;
        }
        let key = ev.key();
        let k = key.to_ascii_lowercase();
        let handled = match k.as_str() {
            "w" | "arrowup" => {
                self.keys.up = down;
                true
            }
            "s" | "arrowdown" => {
                self.keys.down = down;
                true
            }
            "a" | "arrowleft" => {
                self.keys.left = down;
                true
            }
            "d" | "arrowright" => {
                self.keys.right = down;
                true
            }
            " " | "e" | "enter" => {
                self.keys.using = down;
                true
            }
            _ => false,
        };
        if handled {
            ev.prevent_default();
        }
        if !down || ev.repeat() {
            return;
        }
        self.audio.unlock();
        if !self.started {
            if k != "f" && k != "m" {
                self.start();
            }
            if k == "m" {
                self.toggle_mute();
            }
            return;
        }
        match k.as_str() {
            "m" => self.toggle_mute(),
            "n" if self.sim.phase != Phase::Playing => self.restart(true),
            "t" if self.sim.phase != Phase::Playing => self.restart(false),
            " " | "enter" if self.sim.phase != Phase::Playing => {
                self.maybe_retry();
            }
            "1" | "2" | "3" | "4" | "5" => {
                let i = (k.as_bytes()[0] - b'1') as usize;
                self.select(Tool::Build(Kind::BUILDABLE[i]));
            }
            "x" | "delete" | "backspace" => self.select(Tool::Remove),
            "q" | "escape" => {
                self.tool = Tool::None;
                self.aim_origin = None;
            }
            "r" => self.rotate(),
            "h" if self.tool == Tool::Build(Kind::Trampoline) => self.cycle_hop(),
            "=" | "+" => self.wheel(-1.0),
            "-" => self.wheel(1.0),
            _ => {}
        }
    }

    fn release_keys(&mut self) {
        self.keys = Keys::default();
        self.pointer_up();
    }

    // -------------------------------------------------------------- events

    fn pop(&mut self, at: Vec2, lift: f32, text: String, class: &'static str) {
        if self.popups.len() >= 14 {
            self.popups.remove(0);
        }
        let pos = self.sim.world.point(at) + Vec3::Y * lift;
        self.popups.push(Popup {
            pos,
            text,
            class,
            ttl: 1.1,
            max_ttl: 1.1,
        });
    }

    fn near_camera(&self, tile: Tile) -> bool {
        let p = tile.center();
        Vec2::new(self.cam_target.x, self.cam_target.z).distance(p) < 16.0
    }

    fn handle_events(&mut self) {
        let events = std::mem::take(&mut self.sim.events);
        for ev in &events {
            match *ev {
                Event::Chop { tile } => {
                    self.audio.play_wood_thump(0.55);
                    self.pop(tile.center(), 1.6, "+1 wood".into(), "tn-pop tn-pop-wood");
                }
                Event::Mine { tile } => {
                    self.audio.play_stone_clack(0.6, false);
                    self.audio.play_note(0, 1320.0, 1760.0, 0.02, 0.09, 0.03);
                    self.pop(tile.center(), 1.0, "+1 ore".into(), "tn-pop tn-pop-ore");
                }
                Event::NodeChanged { tile } => {
                    self.dirty[scene::chunk_index(tile)] = true;
                    if self
                        .sim
                        .world
                        .node_at(tile)
                        .is_some_and(|n| n.kind == NodeKind::Pine && n.amount == 0)
                        && self.near_camera(tile)
                    {
                        self.audio.play_snow_plop();
                    }
                }
                Event::Gave { tile, item } => {
                    match item {
                        Item::Wood if self.sim.structure_at(tile).is_some_and(|s| s.kind.is_fire()) => {
                            self.audio.play_noise(900.0, 0.8, 0.0, 0.12, 0.05);
                            self.audio.play_note(1, 220.0, 330.0, 0.0, 0.1, 0.04);
                        }
                        _ => self.audio.play_note(1, 440.0, 520.0, 0.0, 0.05, 0.04),
                    }
                    self.pop(
                        tile.center(),
                        1.1,
                        format!("\u{2212}1 {}", item_name(item)),
                        "tn-pop tn-pop-give",
                    );
                }
                Event::Took { tile, item } => {
                    self.audio.play_note(1, 620.0, 760.0, 0.0, 0.05, 0.04);
                    self.pop(tile.center(), 1.1, format!("+1 {}", item_name(item)), "tn-pop");
                }
                Event::Built { tile, kind } => {
                    if kind == Kind::Trampoline {
                        self.audio.play_note(1, 360.0, 620.0, 0.0, 0.09, 0.055);
                        self.pop(tile.center(), 1.0, "Boing!".into(), "tn-pop tn-pop-build");
                    } else {
                        self.audio.play_wood_thump(0.75);
                        self.audio.play_note(1, 523.25, 659.25, 0.02, 0.10, 0.055);
                        self.audio.play_note(0, 783.99, 1046.5, 0.07, 0.12, 0.04);
                        self.pop(tile.center(), 1.3, kind.name().into(), "tn-pop tn-pop-build");
                    }
                }
                Event::Removed { .. } => self.audio.play_note(1, 520.0, 300.0, 0.0, 0.1, 0.05),
                Event::Produced { tile, item } => {
                    if item == Item::Part && self.near_camera(tile) {
                        self.audio.play_stone_clack(0.35, true);
                    }
                }
                Event::Bounce { from, item, .. } => {
                    if self.near_camera(from) && self.time - self.last_bounce_sfx > 0.11 {
                        self.last_bounce_sfx = self.time;
                        let (lo, hi) = match item {
                            Item::Wood => (240.0, 440.0),
                            Item::Ore => (340.0, 660.0),
                            Item::Part => (420.0, 820.0),
                        };
                        self.audio.play_note(0, lo, hi, 0.0, 0.085, 0.032);
                    }
                }
                Event::Delivered { total, .. } => {
                    self.deliver_flash = 1.0;
                    let milestone = total % 6 == 0;
                    self.audio.play_chimney_chime((total / 3).min(12), milestone);
                    let at = self.sim.structure_at(self.sim.sleigh_tile).map(Structure::centre);
                    if let Some(at) = at {
                        self.pop(at, 1.7, format!("{total} / {PARTS_GOAL}"), "tn-pop tn-pop-part");
                    }
                }
                Event::PocketsFull { item } => {
                    self.say(match item {
                        Item::Wood => "Pockets full of wood \u{2014} feed a fire or place a toybox",
                        Item::Ore => "Pockets full of ore \u{2014} take it to a Teddy Toybox",
                        Item::Part => "Arms full of runners \u{2014} take them to the sleigh",
                    });
                    self.audio.play_note(2, 240.0, 200.0, 0.0, 0.08, 0.04);
                }
                Event::FireLow { tile } => {
                    if tile == self.sim.campfire_tile {
                        self.say("The campfire is burning low!");
                    } else {
                        self.say("A Yule Brazier is burning low");
                    }
                    self.audio.play_creak_warning();
                }
                Event::FireOut { tile } => {
                    if tile == self.sim.campfire_tile {
                        self.say("The campfire is down to embers \u{2014} feed it wood!");
                    } else {
                        self.say("A Yule Brazier has gone out");
                    }
                    self.audio.play_wind_gust(0.7);
                }
                Event::Blackout => {
                    self.say(
                        "You froze. The reindeer dragged you back to the fire \u{2014} pockets emptied, time lost.",
                    );
                    self.audio.play_wind_gust(1.0);
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    self.cam_target = self.sim.world.point(self.sim.player.pos);
                }
                Event::Won => {
                    self.over_at_ms = self.now_ms;
                    self.audio.play_fanfare(FanfareKind::Strike);
                    let spare = self.sim.stats.time_to_spare.floor() as u32;
                    if !self.demo {
                        self.wins += 1;
                        save_u32(&self.window, WINS_KEY, self.wins);
                        if self.best.is_none_or(|b| spare > b) {
                            self.best = Some(spare);
                            save_u32(&self.window, BEST_KEY, spare);
                        }
                    }
                    self.show_card();
                }
                Event::Lost => {
                    self.over_at_ms = self.now_ms;
                    self.audio.play_fanfare(FanfareKind::GameOver);
                    self.show_card();
                }
            }
        }
    }

    fn show_card(&mut self) {
        let s = &self.sim.stats;
        let has = |kind: Kind| self.sim.structures().any(|st| st.kind == kind);
        let mut html = String::new();
        if self.sim.phase == Phase::Won {
            html.push_str("<h3>The runners are on!</h3>");
            html.push_str(&format!(
                "<p class=\"tn-card-big\">{} <small>to spare</small></p>",
                clock(s.time_to_spare)
            ));
            if let Some(best) = self.best {
                html.push_str(&format!("<p>Best: {} to spare</p>", clock(best as f32)));
            }
        } else {
            html.push_str("<h3>Dawn broke too soon</h3>");
            html.push_str(&format!(
                "<p class=\"tn-card-big\">{} <small>/ {PARTS_GOAL} runners</small></p>",
                self.sim.delivered
            ));
            let tip = if !has(Kind::NutcrackerBox) {
                "Tip: a Nutcracker Toybox bouncing logs into the campfire keeps it fed all night."
            } else if !has(Kind::Workshop) {
                "Tip: place a Teddy Toybox facing the sleigh and feed it wood and star ore."
            } else if !has(Kind::MinerBox) {
                "Tip: a Tin-Bot Toybox by the fallen star, bounced home on Trampolines, hauls ore for you."
            } else {
                "Tip: another Nutcracker Toybox, or a second Teddy Toybox, makes runners faster."
            };
            html.push_str(&format!("<p>{tip}</p>"));
        }
        html.push_str(&format!(
            "<p class=\"tn-card-stats\">Wood {} by hand, {} by Nutcrackers &bull; Ore {} by hand, {} by Tin-Bots &bull; {} bounces{}</p>",
            s.wood_by_hand,
            s.wood_by_toy,
            s.ore_by_hand,
            s.ore_by_toy,
            s.bounces,
            if s.blackouts > 0 { format!(" &bull; froze {}&times;", s.blackouts) } else { String::new() },
        ));
        html.push_str(if self.sim.phase == Phase::Won {
            "<p class=\"tn-card-go\">Tap for a new valley<br><small>Night Two is still snowed in &mdash; more nights to come.</small></p>"
        } else {
            "<p class=\"tn-card-go\">Tap to try this valley again &bull; <b>New Night</b> for another</p>"
        });
        self.hud.card.html(&html);
    }

    // ----------------------------------------------------------------- hud

    fn describe(&self, tile: Tile) -> Option<String> {
        if let Some(n) = self.sim.world.node_at(tile) {
            return Some(match n.kind {
                NodeKind::Pine if n.amount > 0 => format!("Pine \u{2014} {} wood left", n.amount),
                NodeKind::Pine => "Stump \u{2014} it will grow back".into(),
                NodeKind::StarOre if n.amount > 0 => {
                    format!("Fallen star \u{2014} {} ore left, and warm while it lasts", n.amount)
                }
                NodeKind::StarOre => "Burnt-out star".into(),
            });
        }
        let s = self.sim.structure_at(tile)?;
        let name = s.kind.name();
        Some(match s.kind {
            Kind::Trampoline => {
                let dest = s.landing_tile();
                match self.sim.structure_at(dest).map(|d| d.kind) {
                    Some(k) => format!("Trampoline \u{2014} bounces {} tiles into the {}", s.reach, k.name()),
                    None => format!(
                        "Trampoline \u{2014} bounces {} tiles into open snow. Place a trampoline or receiver where it lands",
                        s.reach
                    ),
                }
            }
            Kind::Sleigh => format!("Sleigh \u{2014} {} of {PARTS_GOAL} runners fitted", self.sim.delivered),
            Kind::Campfire | Kind::Brazier if s.fuel > 0.0 => {
                format!(
                    "{name} \u{2014} {} of {} logs, burns one every 10s",
                    s.fuel.ceil(),
                    FUEL_CAP
                )
            }
            Kind::Campfire => "Campfire \u{2014} embers only. Feed it wood!".into(),
            Kind::Brazier => "Yule Brazier \u{2014} out. Feed it wood to light it".into(),
            Kind::NutcrackerBox | Kind::MinerBox | Kind::Workshop => match s.status {
                Status::Cold => format!("{name} \u{2014} springs frozen shut: needs a lit fire or glowing star nearby"),
                Status::Blocked if sim_dead_end(&self.sim, s) => {
                    format!(
                        "{name} \u{2014} chute full and nothing in front. Place a Trampoline there, or take it by hand"
                    )
                }
                Status::Blocked => format!("{name} \u{2014} chute full: whatever it feeds is backed up"),
                Status::Starved if s.kind == Kind::NutcrackerBox => {
                    format!("{name} \u{2014} Nutcrackers waiting for pines to grow back")
                }
                Status::Starved if s.kind == Kind::MinerBox => {
                    format!("{name} \u{2014} Tin-Bots have mined every star boulder in reach")
                }
                Status::Starved => format!(
                    "{name} \u{2014} Teddy needs wood and ore ({} wood, {} ore in)",
                    s.wood, s.ore
                ),
                _ if s.kind == Kind::Workshop => {
                    format!(
                        "{name} \u{2014} Teddy hammering runners ({} wood, {} ore in)",
                        s.wood, s.ore
                    )
                }
                _ if s.kind == Kind::NutcrackerBox => {
                    format!("{name} \u{2014} Nutcrackers chopping pines ({} in chute)", s.out)
                }
                _ => format!("{name} \u{2014} Tin-Bots mining star ore ({} in chute)", s.out),
            },
        })
    }

    /// The one-line nudge at the bottom of the screen.
    fn coach(&self) -> String {
        let sim = &self.sim;
        let p = &sim.player;
        let has = |kind: Kind| sim.structures().any(|s| s.kind == kind);
        match sim.phase {
            Phase::Won => return "Christmas is back on. Tap for a new valley.".into(),
            Phase::Lost => return "Tap to try this valley again, or press N for a new one.".into(),
            Phase::Playing => {}
        }
        if !p.in_warmth && p.warmth < 40.0 {
            return "You are freezing \u{2014} get back to a fire or a glowing star!".into();
        }
        if let Tool::Build(kind) = self.tool {
            let (wood, ore) = kind.cost();
            let cost = if ore > 0 {
                format!("{wood} wood + {ore} ore")
            } else {
                format!("{wood} wood")
            };
            if kind == Kind::Trampoline {
                let preview = self.aim_origin.or_else(|| self.hover_tile()).map(|origin| {
                    let (dir, reach) = self.trampoline_aim(origin);
                    let (dx, dz) = dir.delta();
                    let dest = origin.offset(dx * reach as i32, dz * reach as i32);
                    match sim.structure_at(dest).map(|s| s.kind) {
                        Some(k) => format!(" Hops {reach} tiles into the {}.", k.name()),
                        None => format!(" Hops {reach} tiles into open snow."),
                    }
                });
                return format!(
                    "Trampoline ({cost}) \u{2014} bounces cargo over trees and lakes. Click to place, drag to aim, R turns, H hop.{}",
                    preview.unwrap_or_default()
                );
            }
            let hint = match kind {
                Kind::NutcrackerBox => "Nutcracker toys march out to chop pines and toss logs out the front",
                Kind::Brazier => "feed it wood: warmth for you, and thaws nearby wind-up toyboxes",
                Kind::Workshop => "Clockwork Teddy turns 1 wood + 1 ore \u{2192} 1 runner. Face it at the sleigh",
                Kind::MinerBox => "Tin-Bot toys stomp out to chip star ore; the glowing star keeps them wound",
                _ => "",
            };
            let feeds = self.hover_tile().filter(|_| kind != Kind::Brazier).map(|tile| {
                let pines = sim.world.count_in_reach(tile, NodeKind::Pine);
                let ore_near = sim.world.count_in_reach(tile, NodeKind::StarOre);
                let front = match sim.structure_at(tile.step(self.rot)).map(|s| s.kind) {
                    Some(k) => format!("Feeds the {}.", k.name()),
                    None => "Nothing in front yet.".to_string(),
                };
                match kind {
                    Kind::NutcrackerBox => format!(" Reaches {pines} pines. {front}"),
                    Kind::MinerBox => format!(" Reaches {ore_near} boulders. {front}"),
                    _ => format!(" {front}"),
                }
            });
            return format!(
                "{} ({cost}) \u{2014} {hint}. R turns it.{}",
                kind.name(),
                feeds.unwrap_or_default()
            );
        }
        if self.tool == Tool::Remove {
            return "Pack up: click a toybox, brazier, or trampoline for a full refund. Q cancels.".into();
        }
        let fire = sim.campfire();
        if fire.fuel < 2.0 && !has(Kind::NutcrackerBox) {
            return "The campfire is dying. Chop a pine (click it), then click the fire to feed it.".into();
        }
        if !has(Kind::NutcrackerBox) {
            return if p.wood < 6 {
                "Chop pines for wood: click a tree, or walk up and hold Space.".into()
            } else {
                "Place a Nutcracker Toybox [2] beside the pines inside the fire's ring, and bounce logs to the fire with Trampolines [1].".into()
            };
        }
        if !has(Kind::Workshop) {
            return if p.ore < 2 {
                "Star ore glows out past the firelight \u{2014} follow the gold marker, mine some, hurry back.".into()
            } else {
                "Place a Teddy Toybox [4] right against the sleigh, pointing at it.".into()
            };
        }
        if sim.delivered == 0 {
            return "Give the Teddy Toybox wood and ore (click it). Runners pop out its front.".into();
        }
        if !has(Kind::MinerBox) {
            return "A Tin-Bot Toybox [5] by the fallen star and a chain of Trampolines [1] will bounce ore all the way home.".into();
        }
        format!(
            "{} of {PARTS_GOAL} runners fitted. Keep the toys wound and the trampolines hopping!",
            sim.delivered
        )
    }

    fn sync_hud(&mut self, dt: f32) {
        let sim = &self.sim;
        let p = &sim.player;
        self.hud.sub.text(&format!(
            "Night 1 \u{2022} Valley #{} \u{2022} {}",
            self.seed,
            match self.best {
                Some(b) => format!("Best: {} spare", clock(b as f32)),
                None => "Best: \u{2014}".into(),
            }
        ));

        let night = sim.night_progress();
        self.hud.night_fill.style(&format!("width:{:.1}%", night * 100.0));
        self.hud.clock.text(&clock(sim.time_left()));
        self.hud.warm_fill.style(&format!("width:{:.0}%", p.warmth));
        self.hud.warm.class(if p.in_warmth {
            "tn-track tn-warm is-warming"
        } else if p.warmth < 35.0 {
            "tn-track tn-warm is-freezing"
        } else {
            "tn-track tn-warm"
        });
        let frac = sim.delivered as f32 / PARTS_GOAL as f32;
        self.hud.sleigh_fill.style(&format!("width:{:.1}%", frac * 100.0));
        self.hud
            .sleigh_label
            .text(&format!("{} / {PARTS_GOAL} runners", sim.delivered));
        self.hud.wood.text(&p.wood.to_string());
        self.hud.ore.text(&p.ore.to_string());
        self.hud.part.text(&p.parts.to_string());

        for (i, kind) in Kind::BUILDABLE.into_iter().enumerate() {
            let (wood, ore) = kind.cost();
            let afford = p.wood >= wood && p.ore >= ore;
            let class = match (self.tool == Tool::Build(kind), afford) {
                (true, _) => "tn-tool is-on",
                (false, true) => "tn-tool",
                (false, false) => "tn-tool is-poor",
            };
            self.hud.tools[i].class(class);
        }
        self.hud.del.class(if self.tool == Tool::Remove {
            "tn-tool tn-util is-on"
        } else {
            "tn-tool tn-util"
        });
        self.hud.rot.class("tn-tool tn-util");
        self.hud.rot_label.text(dir_label(self.rot));

        let frost = ((70.0 - p.warmth) / 70.0).clamp(0.0, 1.0);
        self.hud.frost.style(&format!("opacity:{:.2}", frost * frost));
        self.hud
            .intro
            .class(if self.started { "tn-intro is-gone" } else { "tn-intro" });

        self.toast_ttl = (self.toast_ttl - dt).max(0.0);
        let line = if self.demo {
            "Attract mode: a bot is playing. Remove ?demo from the address to play yourself.".to_string()
        } else if self.toast_ttl > 0.0 {
            self.toast.clone()
        } else {
            let inspect = if self.tool == Tool::None && sim.phase == Phase::Playing {
                self.pointer
                    .filter(|_| !self.pointer_down)
                    .and_then(|s| self.pick_ground(s).and_then(|g| self.pick_object(s, g)))
                    .or_else(|| sim.focus())
                    .and_then(|t| self.describe(t))
            } else {
                None
            };
            inspect.unwrap_or_else(|| self.coach())
        };
        self.hud.status.text(&line);
        self.hud.status.class(if self.toast_ttl > 0.0 && !self.demo {
            "hud-banner tn-banner is-toast"
        } else {
            "hud-banner tn-banner"
        });

        self.sync_layer(dt);
        self.sync_markers();
    }

    /// Floating numbers and fuel/stock tags over fires and Teddy toyboxes.
    fn sync_layer(&mut self, dt: f32) {
        for p in &mut self.popups {
            p.ttl -= dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        let mut html = String::new();
        let here = self.sim.player.pos;
        for s in self.sim.structures() {
            if s.centre().distance(here) > 15.0 {
                continue;
            }
            let (text, class, lift) = match s.kind {
                Kind::Campfire | Kind::Brazier => {
                    let logs = s.fuel.ceil() as u32;
                    let class = if logs == 0 {
                        "tn-tag tn-tag-out"
                    } else if logs <= 2 {
                        "tn-tag tn-tag-low"
                    } else {
                        "tn-tag tn-tag-fire"
                    };
                    (format!("{logs}"), class, 1.45)
                }
                Kind::Workshop => (format!("{}w {}o", s.wood, s.ore), "tn-tag tn-tag-bench", 1.55),
                _ => continue,
            };
            let Some(at) = self.project(self.sim.world.point(s.centre()) + Vec3::Y * lift) else {
                continue;
            };
            html.push_str(&format!(
                r#"<div class="{class}" style="left:{:.0}px;top:{:.0}px">{text}</div>"#,
                at.x, at.y
            ));
        }
        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let Some(at) = self.project(p.pos + Vec3::Y * (age * 0.9)) else {
                continue;
            };
            let opacity = (p.ttl / 0.35).clamp(0.0, 1.0);
            html.push_str(&format!(
                r#"<div class="{}" style="left:{:.0}px;top:{:.0}px;opacity:{opacity:.2}">{}</div>"#,
                p.class, at.x, at.y, p.text
            ));
        }
        self.hud.layer.html(&html);
    }

    /// Edge-of-screen pointers to the nearest live star and back to camp.
    fn sync_markers(&mut self) {
        let w = self.canvas.client_width().max(1) as f32;
        let h = self.canvas.client_height().max(1) as f32;
        let here = self.sim.player.pos;
        let star = self
            .sim
            .world
            .ore_nodes
            .iter()
            .map(|id| &self.sim.world.nodes[*id as usize])
            .filter(|n| n.amount > 0)
            .map(|n| n.tile.center())
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        let camp = Some(self.sim.campfire().centre());
        let playing = self.started && self.sim.phase == Phase::Playing;

        let place = |target: Option<Vec2>, label: &str, this: &AppState| -> (String, String) {
            let Some(target) = target.filter(|_| playing) else {
                return ("display:none".into(), String::new());
            };
            let world = this.sim.world.point(target) + Vec3::Y * 0.5;
            let on_screen = this
                .project(world)
                .is_some_and(|s| s.x > 30.0 && s.x < w - 30.0 && s.y > 70.0 && s.y < h - 120.0);
            if on_screen {
                return ("display:none".into(), String::new());
            }
            let d = target - Vec2::new(this.cam_target.x, this.cam_target.z);
            let dir = d.normalize_or_zero();
            let rx = w * 0.5 - 46.0;
            let ry = h * 0.5 - 130.0;
            let k = (rx / dir.x.abs().max(1e-3)).min(ry.max(60.0) / dir.y.abs().max(1e-3));
            let at = Vec2::new(w * 0.5, h * 0.5 - 10.0) + dir * k;
            let angle = dir.y.atan2(dir.x).to_degrees();
            (
                format!("left:{:.0}px;top:{:.0}px", at.x, at.y),
                format!(
                    r#"<i style="transform:rotate({angle:.0}deg)"></i><b>{label}</b><small>{:.0}m</small>"#,
                    target.distance(here)
                ),
            )
        };
        let (style, html) = place(star, "ORE", self);
        self.hud.mark_ore.style(&style);
        self.hud.mark_ore.html(&html);
        let (style, html) = place(camp, "CAMP", self);
        self.hud.mark_camp.style(&style);
        self.hud.mark_camp.html(&html);
    }

    // --------------------------------------------------------------- frame

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.now_ms = now_ms;
        self.time += raw_dt;

        if self.started {
            if !self.demo {
                let mv = Vec2::new(
                    (self.keys.right as i32 - self.keys.left as i32) as f32,
                    (self.keys.down as i32 - self.keys.up as i32) as f32,
                );
                self.sim.set_input(mv.normalize_or_zero(), self.keys.using);
            }
            let sim = &mut self.sim;
            let bot = &mut self.bot;
            self.timestep.advance(raw_dt, |dt| {
                if let Some(bot) = bot.as_mut() {
                    bot.update(sim);
                }
                sim.step(dt);
            });
        }
        self.handle_events();
        if self.demo && self.sim.phase != Phase::Playing && now_ms - self.over_at_ms > 10000.0 {
            self.restart(true);
        }

        self.walk_phase += self.sim.player.vel.length() * raw_dt * 3.4;
        self.deliver_flash = (self.deliver_flash - raw_dt * 1.6).max(0.0);

        self.render(raw_dt);
        self.sync_hud(raw_dt);
    }

    fn lighting(&self) -> LightingEnv {
        let p = self.sim.night_progress();
        let dusk = (
            [0.12, 0.09, 0.23],
            [0.52, 0.40, 0.50],
            [0.33, 0.31, 0.60],
            [0.13, 0.12, 0.25],
        );
        let deep = (
            [0.018, 0.035, 0.10],
            [0.29, 0.37, 0.62],
            [0.19, 0.27, 0.54],
            [0.06, 0.09, 0.21],
        );
        let dawn = (
            [0.30, 0.20, 0.27],
            [0.86, 0.60, 0.50],
            [0.42, 0.38, 0.58],
            [0.20, 0.16, 0.24],
        );
        let (a, b, t) = if p < 0.3 {
            (dusk, deep, p / 0.3)
        } else if p < 0.82 {
            (deep, deep, 0.0)
        } else {
            (deep, dawn, (p - 0.82) / 0.18)
        };
        let clear = lerp3(a.0, b.0, t);
        let mut env = LightingEnv {
            clear_color: clear,
            fog_color: scale3(clear, 1.25),
            light_dir: Vec3::new(0.38, 0.86, 0.34).normalize(),
            key_color: lerp3(a.1, b.1, t),
            sky_color: lerp3(a.2, b.2, t),
            ground_color: lerp3(a.3, b.3, t),
            point_pos: [Vec3::ZERO; 4],
            point_col: [[0.0; 3]; 4],
        };

        let elf = self.sim.world.point(self.sim.player.pos);
        env.point_pos[0] = elf + Vec3::Y * 1.3;
        env.point_col[0] = [0.34, 0.29, 0.21];
        let focus = Vec2::new(self.cam_target.x, self.cam_target.z);
        let mut lights: Vec<(f32, Vec3, [f32; 3])> = Vec::new();
        for s in self.sim.structures() {
            if !s.kind.is_fire() {
                continue;
            }
            let c = s.centre();
            let flick = 0.86 + 0.14 * (self.time * 9.0 + c.x * 3.1).sin() * (self.time * 5.3 + c.y).cos();
            let power = if s.fuel > 0.0 {
                (0.75 + 0.5 * (s.fuel / 6.0).min(1.0)) * if s.kind == Kind::Campfire { 1.25 } else { 0.9 }
            } else if s.kind == Kind::Campfire {
                0.28
            } else {
                0.0
            };
            if power > 0.0 {
                lights.push((
                    c.distance(focus),
                    self.sim.world.point(c) + Vec3::Y * 1.1,
                    scale3([1.3, 0.62, 0.22], power * flick),
                ));
            }
        }
        for d in &self.sim.world.deposits {
            let alive = self.sim.world.ore_nodes.iter().any(|id| {
                let n = &self.sim.world.nodes[*id as usize];
                n.amount > 0 && n.tile.cheb(*d) <= 1
            });
            if alive {
                let pulse = 0.85 + 0.15 * (self.time * 1.7 + d.x as f32).sin();
                lights.push((
                    d.center().distance(focus),
                    self.sim.world.point(d.center()) + Vec3::Y * 1.2,
                    scale3([0.85, 0.68, 0.28], 0.9 * pulse),
                ));
            }
        }
        lights.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (i, (_, pos, col)) in lights.into_iter().take(3).enumerate() {
            env.point_pos[i + 1] = pos;
            env.point_col[i + 1] = col;
        }
        env
    }

    fn tile_model(&self, tile: Tile, dir: Dir) -> Mat4 {
        Mat4::from_translation(self.sim.world.point(tile.center())) * Mat4::from_rotation_y(dir.yaw())
    }

    /// A trampoline sits flush with the slope it is placed on.
    fn pad_model(&self, tile: Tile, dir: Dir) -> Mat4 {
        let w = &self.sim.world;
        let c = tile.center();
        let dx = w.height_at(c + Vec2::new(0.45, 0.0)) - w.height_at(c - Vec2::new(0.45, 0.0));
        let dz = w.height_at(c + Vec2::new(0.0, 0.45)) - w.height_at(c - Vec2::new(0.0, 0.45));
        let normal = Vec3::new(-dx / 0.9, 1.0, -dz / 0.9).normalize();
        Mat4::from_translation(w.point(c))
            * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, normal))
            * Mat4::from_rotation_y(dir.yaw())
    }

    fn draw_item(&self, item: Item, m: Mat4) {
        let (mesh, glow) = match item {
            Item::Wood => (&self.meshes.wood, 0.0),
            Item::Ore => (&self.meshes.ore_item, 0.55),
            Item::Part => (&self.meshes.part, 0.28),
        };
        self.renderer.draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.4, glow);
    }

    /// Draw a glowing beaded parabolic arc from `from` to `to` (for trampoline aiming & network view).
    fn draw_bounce_arc(&self, from: Tile, to: Tile, color: [f32; 3], alpha: f32, bead_scale: f32, show_ring: bool) {
        let arc = self.sim.bounce_arc_height(from, to);
        let a = self.sim.world.point(from.center()) + Vec3::Y * 0.26;
        let b = self.sim.world.point(to.center()) + Vec3::Y * 0.26;
        let beads = (from.cheb(to).max(1) * 3 + 3).min(18);
        let flow = (self.time * 1.4).fract();
        for i in 1..beads {
            let u = ((i as f32 + flow) / beads as f32).min(0.98);
            let p = a.lerp(b, u) + Vec3::Y * (4.0 * u * (1.0 - u) * arc);
            let s = bead_scale * (0.75 + 0.35 * (u * std::f32::consts::PI).sin());
            let m = Mat4::from_translation(p) * Mat4::from_scale(Vec3::splat(s));
            self.renderer.draw_translucent(&self.meshes.gem, m, color, 1.0, alpha);
        }
        if show_ring {
            let dest_y = self.sim.world.point(to.center()) + Vec3::Y * 0.28;
            let pulse = 0.92 + 0.1 * (self.time * 5.0).sin();
            let rm = Mat4::from_translation(dest_y) * Mat4::from_scale(Vec3::splat(pulse));
            self.renderer.draw_overlay(&self.meshes.landing_ring, rm, color, 1.0);
        }
    }

    fn ring_mesh(&mut self, centre: Vec2, radius: f32) -> Option<(i32, i32, i32)> {
        let key = (
            (centre.x * 2.0).round() as i32,
            (centre.y * 2.0).round() as i32,
            (radius * 10.0).round() as i32,
        );
        if let Some(entry) = self.rings.get_mut(&key) {
            entry.1 = true;
            return Some(key);
        }
        let mesh = self
            .renderer
            .upload_mesh(&scene::build_ring(&self.sim.world, centre, radius))
            .ok()?;
        self.rings.insert(key, (mesh, true));
        Some(key)
    }

    fn render(&mut self, raw_dt: f32) {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }
        let aspect = target_w as f32 / target_h.max(1) as f32;

        let mut budget = if self.chunks.iter().all(|c| c.is_none()) {
            usize::MAX
        } else {
            2
        };
        for i in 0..self.chunks.len() {
            if !self.dirty[i] || budget == 0 {
                continue;
            }
            budget -= 1;
            self.dirty[i] = false;
            let (cx, cz) = (i as i32 % CHUNKS_PER_SIDE, i as i32 / CHUNKS_PER_SIDE);
            if let Ok(mesh) = self.renderer.upload_mesh(&scene::build_chunk(&self.sim.world, cx, cz))
                && let Some(old) = self.chunks[i].replace(mesh)
            {
                self.renderer.delete_mesh(old);
            }
        }

        let elf = self.sim.world.point(self.sim.player.pos);
        let k = (1.0 - (-7.0 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_target += (elf - self.cam_target) * k;
        let portrait = aspect < 0.9;
        let fov = if portrait { 56.0f32 } else { 42.0 }.to_radians();
        let reach = if portrait { 1.15 } else { 1.0 } * self.zoom;
        let look = self.cam_target + Vec3::new(0.0, 0.4, -1.2);
        self.cam_pos = look + Vec3::new(0.0, 13.5, 10.0) * reach;
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.5, 200.0);
        let view = glam::camera::rh::view::look_at_mat4(self.cam_pos, look, Vec3::Y);
        self.view_proj = proj * view;

        let env = self.lighting();
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, self.view_proj, self.cam_pos);
        let white = [1.0, 1.0, 1.0];
        let t = self.time;

        for chunk in self.chunks.iter().flatten() {
            self.renderer.draw_mesh(chunk, Mat4::IDENTITY, white, 0.12, 0.0);
        }

        // --- ore boulders
        for id in &self.sim.world.ore_nodes {
            let n = &self.sim.world.nodes[*id as usize];
            let base = self.sim.world.point(n.tile.center());
            let turn = crate::world::tile_hash(self.sim.world.seed, n.tile, 9) * TAU;
            if n.amount == 0 {
                let m = Mat4::from_translation(base) * Mat4::from_rotation_y(turn);
                self.renderer.draw_mesh(&self.meshes.rubble, m, white, 0.1, 0.0);
                continue;
            }
            let frac = n.amount as f32 / n.max as f32;
            let s = 0.55 + 0.4 * frac;
            let m = Mat4::from_translation(base)
                * Mat4::from_rotation_y(turn)
                * Mat4::from_scale(Vec3::new(s, s * (0.8 + 0.25 * frac), s));
            let glow = 0.42 + 0.14 * (t * 1.9 + n.tile.x as f32 * 1.3).sin();
            self.renderer.draw_shadow(&self.meshes.ore, m, base.y);
            self.renderer.draw_mesh(&self.meshes.ore, m, white, 0.6, glow);
        }

        // --- structures
        let goal_frac = (self.sim.delivered as f32 / PARTS_GOAL as f32).min(1.0);
        let won = self.sim.phase == Phase::Won;
        let mut flames: Vec<(Mat4, bool)> = Vec::new();
        let mut gems: Vec<(Vec3, [f32; 3])> = Vec::new();
        let mut bay: Option<Mat4> = None;
        let show_network = self.tool == Tool::Build(Kind::Trampoline);
        let mut network_arcs: Vec<(Tile, Tile)> = Vec::new();

        for s in self.sim.structures() {
            let ground = self.sim.world.point(s.centre());
            match s.kind {
                Kind::Trampoline => {
                    let m = self.pad_model(s.tile, s.dir);
                    self.renderer.draw_shadow(&self.meshes.trampoline_base, m, ground.y);
                    self.renderer
                        .draw_mesh(&self.meshes.trampoline_base, m, white, 0.35, 0.0);
                    // Springy boing oscillation on landing & launch!
                    let spring = if s.since_output < 0.45 {
                        (-s.since_output * 11.0).exp() * (s.since_output * 26.0).sin()
                    } else {
                        0.0
                    };
                    let dip = if s.item.is_some() && s.status != Status::Blocked {
                        -0.045 * (s.progress * std::f32::consts::PI).sin()
                    } else {
                        0.0
                    };
                    let pad_m = m
                        * Mat4::from_translation(Vec3::Y * (spring * 0.08 + dip))
                        * Mat4::from_scale(Vec3::new(1.0 - spring * 0.08, 1.0 + spring * 0.18, 1.0 - spring * 0.08));
                    self.renderer
                        .draw_mesh(&self.meshes.trampoline_pad, pad_m, white, 0.35, 0.05);

                    if let Some(item) = s.item {
                        let idle_hop = if s.status == Status::Blocked {
                            (t * 6.5 + ground.x * 1.7).sin().abs() * 0.24
                        } else {
                            0.0
                        };
                        let pos = ground + Vec3::Y * (0.24 + dip + idle_hop);
                        let im = Mat4::from_translation(pos) * Mat4::from_rotation_y(s.dir.yaw());
                        self.draw_item(item, im);
                    }
                    if show_network && self.near_camera(s.tile) {
                        network_arcs.push((s.tile, s.landing_tile()));
                    }
                }
                Kind::Sleigh => {
                    let lean = 1.0 - goal_frac;
                    let lift = if won { 0.25 + 0.08 * (t * 2.0).sin() } else { 0.0 };
                    let m = Mat4::from_translation(ground + Vec3::Y * (lift - 0.07 * lean))
                        * Mat4::from_rotation_x(-0.12 * lean)
                        * Mat4::from_rotation_z(0.16 * lean);
                    self.renderer.draw_shadow(&self.meshes.sleigh, m, ground.y);
                    self.renderer.draw_mesh(
                        &self.meshes.sleigh,
                        m,
                        white,
                        0.5,
                        0.12 * self.deliver_flash + if won { 0.2 } else { 0.0 },
                    );
                    let gm = Mat4::from_translation(ground);
                    self.renderer.draw_mesh(&self.meshes.gifts, gm, white, 0.3, 0.0);
                    bay = Some(Mat4::from_translation(ground + Vec3::Y * 0.05));
                }
                Kind::Campfire | Kind::Brazier => {
                    let m = self.tile_model(s.tile, Dir::N);
                    let (mesh, top, size) = if s.kind == Kind::Campfire {
                        (&self.meshes.campfire, 0.06, 1.35)
                    } else {
                        (&self.meshes.brazier, 0.64, 0.95)
                    };
                    self.renderer.draw_shadow(mesh, m, ground.y);
                    self.renderer.draw_mesh(mesh, m, white, 0.2, 0.0);
                    let base = ground + Vec3::Y * top;
                    if s.fuel > 0.0 {
                        let flick = 1.0 + 0.12 * (t * 13.0 + ground.x * 2.0).sin() + 0.07 * (t * 21.0).cos();
                        let h = size * (0.55 + 0.55 * (s.fuel / 6.0).min(1.0)) * flick;
                        let w = size * (0.8 + 0.25 * (s.fuel / 6.0).min(1.0));
                        flames.push((
                            Mat4::from_translation(base)
                                * Mat4::from_rotation_y(t * 1.3 + ground.z)
                                * Mat4::from_scale(Vec3::new(w, h, w)),
                            true,
                        ));
                    } else if s.kind == Kind::Campfire {
                        flames.push((Mat4::from_translation(base), false));
                    } else {
                        gems.push((ground + Vec3::Y * 1.2, [1.0, 0.45, 0.2]));
                    }
                }
                Kind::NutcrackerBox | Kind::MinerBox | Kind::Workshop => {
                    let m = self.tile_model(s.tile, s.dir);
                    let working = s.status == Status::Working;
                    let kick = (1.0 - s.since_output * 5.0).max(0.0);
                    let squash = Mat4::from_scale(Vec3::new(1.0 + 0.06 * kick, 1.0 - 0.08 * kick, 1.0 + 0.06 * kick));
                    let body = m * squash;
                    let phase = t + s.tile.x as f32 * 0.37 + s.tile.z as f32 * 0.71;
                    let key_spin = if working { phase * 5.5 } else { 0.3 };

                    match s.kind {
                        Kind::NutcrackerBox => {
                            self.renderer.draw_shadow(&self.meshes.nutcracker_box, body, ground.y);
                            self.renderer
                                .draw_mesh(&self.meshes.nutcracker_box, body, white, 0.25, 0.0);
                            let lid_m = body
                                * Mat4::from_translation(Vec3::new(0.0, 0.48, 0.36))
                                * Mat4::from_rotation_x(s.lid_open * 1.55);
                            self.renderer
                                .draw_mesh(&self.meshes.nutcracker_lid, lid_m, white, 0.25, 0.0);
                            let key_m = body
                                * Mat4::from_translation(Vec3::new(0.0, 0.29, 0.38))
                                * Mat4::from_rotation_z(key_spin);
                            self.renderer
                                .draw_mesh(&self.meshes.windup_key, key_m, white, 0.65, 0.08);
                        }
                        Kind::MinerBox => {
                            self.renderer.draw_shadow(&self.meshes.miner_box, body, ground.y);
                            self.renderer.draw_mesh(&self.meshes.miner_box, body, white, 0.35, 0.08);
                            let lid_m = body
                                * Mat4::from_translation(Vec3::new(0.0, 0.48, 0.36))
                                * Mat4::from_rotation_x(s.lid_open * 1.55);
                            self.renderer
                                .draw_mesh(&self.meshes.miner_lid, lid_m, white, 0.35, 0.08);
                            let key_m = body
                                * Mat4::from_translation(Vec3::new(0.0, 0.29, 0.38))
                                * Mat4::from_rotation_z(key_spin);
                            self.renderer
                                .draw_mesh(&self.meshes.windup_key, key_m, white, 0.65, 0.08);
                        }
                        _ => {
                            self.renderer.draw_shadow(&self.meshes.workshop, body, ground.y);
                            self.renderer.draw_mesh(&self.meshes.workshop, body, white, 0.25, 0.0);
                            // Clockwork Teddy Bear behind the workbench!
                            let bounce = if working { (phase * 8.0).sin().abs() * 0.04 } else { 0.0 };
                            let cold_slump = if s.status == Status::Cold { -0.22 } else { 0.0 };
                            let teddy_m = body
                                * Mat4::from_translation(Vec3::new(0.04, 0.44 + bounce, 0.14))
                                * Mat4::from_rotation_x(cold_slump);
                            self.renderer.draw_mesh(&self.meshes.teddy, teddy_m, white, 0.2, 0.12);
                            let key_m = teddy_m
                                * Mat4::from_translation(Vec3::new(0.0, 0.22, 0.14))
                                * Mat4::from_rotation_z(key_spin)
                                * Mat4::from_scale(Vec3::splat(0.65));
                            self.renderer
                                .draw_mesh(&self.meshes.windup_key, key_m, white, 0.65, 0.08);
                            let swing = if working {
                                (phase * 8.0).sin().max(0.0) * 1.05
                            } else {
                                0.35
                            };
                            let hammer = teddy_m
                                * Mat4::from_translation(Vec3::new(0.18, 0.24, -0.02))
                                * Mat4::from_rotation_x(swing);
                            self.renderer.draw_mesh(&self.meshes.hammer, hammer, white, 0.65, 0.05);
                            // Finished runners wait on the bench.
                            for i in 0..s.out.min(3) {
                                let pm = m * Mat4::from_translation(Vec3::new(-0.26 + 0.2 * i as f32, 0.47, -0.24));
                                self.draw_item(Item::Part, pm);
                            }
                        }
                    }

                    if s.kind != Kind::Workshop {
                        let item = if s.kind == Kind::NutcrackerBox {
                            Item::Wood
                        } else {
                            Item::Ore
                        };
                        for i in 0..s.out.min(4) {
                            let pm =
                                m * Mat4::from_translation(Vec3::new(
                                    -0.12 + 0.24 * (i % 2) as f32,
                                    0.20 + 0.13 * (i / 2) as f32,
                                    -0.43,
                                )) * Mat4::from_scale(Vec3::splat(0.78));
                            self.draw_item(item, pm);
                        }
                    }
                    let bob = Vec3::Y * (1.45 + 0.07 * (t * 3.0 + ground.x).sin());
                    match s.status {
                        Status::Cold => gems.push((ground + bob, [0.45, 0.75, 1.0])),
                        Status::Starved => gems.push((ground + bob, [1.0, 0.72, 0.2])),
                        Status::Blocked if sim_dead_end(&self.sim, s) => gems.push((ground + bob, [1.0, 0.3, 0.3])),
                        _ => {}
                    }
                }
            }
        }

        // --- live wind-up toys marching, chopping, mining, and carrying cargo!
        for toy in self.sim.toys() {
            if toy.state == ToyState::Inside {
                continue;
            }
            let base = self.sim.world.point(toy.pos);
            let walking = matches!(toy.state, ToyState::GoingOut | ToyState::Returning);
            let hop = if walking {
                (toy.walk_phase * 2.0).sin().abs() * 0.055
            } else {
                0.0
            };
            let waddle = if walking { toy.walk_phase.sin() * 0.08 } else { 0.0 };
            let yaw = (-toy.facing.x).atan2(-toy.facing.y);
            let root = Mat4::from_translation(base + Vec3::Y * hop)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_rotation_z(waddle)
                * Mat4::from_scale(Vec3::splat(1.06));
            let stride = if walking { toy.walk_phase.sin() * 0.75 } else { 0.0 };
            let arm_swing = if toy.carrying.is_some() {
                2.55
            } else if toy.state == ToyState::Working {
                let chop_cycle = (toy.work_timer * 7.0).sin();
                1.35 + 1.25 * chop_cycle
            } else {
                -stride * 0.5
            };
            let key_spin = t * 8.5 + toy.slot as f32 * 2.0;

            match toy.kind {
                ToyKind::Nutcracker => {
                    self.renderer.draw_shadow(&self.meshes.nutcracker_body, root, base.y);
                    self.renderer
                        .draw_mesh(&self.meshes.nutcracker_body, root, white, 0.22, 0.16);
                    for (x, sign) in [(-0.06, 1.0), (0.06, -1.0)] {
                        let leg = root
                            * Mat4::from_translation(Vec3::new(x, 0.21, 0.0))
                            * Mat4::from_rotation_x(stride * sign);
                        self.renderer
                            .draw_mesh(&self.meshes.nutcracker_leg, leg, white, 0.18, 0.14);
                    }
                    let arm =
                        root * Mat4::from_translation(Vec3::new(0.145, 0.43, 0.0)) * Mat4::from_rotation_x(arm_swing);
                    self.renderer
                        .draw_mesh(&self.meshes.nutcracker_arm, arm, white, 0.35, 0.15);
                }
                ToyKind::TinBot => {
                    self.renderer.draw_shadow(&self.meshes.tinbot_body, root, base.y);
                    self.renderer
                        .draw_mesh(&self.meshes.tinbot_body, root, white, 0.55, 0.24);
                    for (x, sign) in [(-0.075, 1.0), (0.075, -1.0)] {
                        let leg = root
                            * Mat4::from_translation(Vec3::new(x, 0.20, 0.0))
                            * Mat4::from_rotation_x(stride * sign);
                        self.renderer.draw_mesh(&self.meshes.tinbot_leg, leg, white, 0.45, 0.18);
                    }
                    let arm =
                        root * Mat4::from_translation(Vec3::new(0.18, 0.42, 0.0)) * Mat4::from_rotation_x(arm_swing);
                    self.renderer.draw_mesh(&self.meshes.tinbot_arm, arm, white, 0.55, 0.22);
                }
            }
            // Spinning wind-up key on every toy's back!
            let key_m = root
                * Mat4::from_translation(Vec3::new(0.0, 0.34, 0.11))
                * Mat4::from_rotation_z(key_spin)
                * Mat4::from_scale(Vec3::splat(0.50));
            self.renderer
                .draw_mesh(&self.meshes.windup_key, key_m, white, 0.7, 0.12);

            // Cargo carried proudly overhead!
            if let Some(cargo) = toy.carrying {
                let cm =
                    root * Mat4::from_translation(Vec3::new(0.0, 0.90, -0.04)) * Mat4::from_scale(Vec3::splat(0.85));
                self.draw_item(cargo, cm);
            }
        }

        // --- flying items bouncing in parabolic arcs across the snow!
        for f in self.sim.flying() {
            let pos = f.world_pos(&self.sim.world);
            let dir_v = f.to.center() - f.from.center();
            let yaw = (-dir_v.x).atan2(-dir_v.y);
            let spin = match f.item {
                Item::Part => Mat4::from_rotation_x((0.5 - f.t) * 1.1),
                _ => Mat4::from_rotation_x(f.t * TAU * 1.5) * Mat4::from_rotation_z(f.t * 3.0),
            };
            let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw) * spin;
            let ground_y = self.sim.world.height_at(Vec2::new(pos.x, pos.z));
            let shadow_mesh = match f.item {
                Item::Wood => &self.meshes.wood,
                Item::Ore => &self.meshes.ore_item,
                Item::Part => &self.meshes.part,
            };
            self.renderer.draw_shadow(shadow_mesh, m, ground_y);
            self.draw_item(f.item, m);

            // Sparkle trail beads behind mid-air items!
            let trail_col = match f.item {
                Item::Wood => [1.0, 0.90, 0.65],
                Item::Ore => [1.0, 0.86, 0.38],
                Item::Part => [1.0, 0.78, 0.30],
            };
            for back in [0.09f32, 0.18] {
                let u = f.t - back;
                if u > 0.02 {
                    let mut ghost_f = *f;
                    ghost_f.t = u;
                    let tp = ghost_f.world_pos(&self.sim.world);
                    let s = if back < 0.12 { 0.055 } else { 0.036 };
                    let tm = Mat4::from_translation(tp) * Mat4::from_scale(Vec3::splat(s));
                    self.renderer
                        .draw_translucent(&self.meshes.gem, tm, trail_col, 1.0, 0.72);
                }
            }
        }

        // --- the elf
        let p = &self.sim.player;
        let moving = p.vel.length() > 0.4;
        let bob = if moving {
            (self.walk_phase * 2.0).sin().abs() * 0.045
        } else {
            0.0
        };
        let shiver = if p.warmth < 25.0 { (t * 38.0).sin() * 0.012 } else { 0.0 };
        let yaw = (-p.facing.x).atan2(-p.facing.y);
        let root = Mat4::from_translation(elf + Vec3::new(shiver, bob, 0.0))
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(1.25));
        self.renderer.draw_shadow(&self.meshes.elf_body, root, elf.y);
        self.renderer.draw_mesh(&self.meshes.elf_body, root, white, 0.15, 0.22);
        let stride = if moving { self.walk_phase.sin() * 0.75 } else { 0.0 };
        for (x, sign) in [(-0.08, 1.0), (0.08, -1.0)] {
            let leg = root * Mat4::from_translation(Vec3::new(x, 0.27, 0.0)) * Mat4::from_rotation_x(stride * sign);
            self.renderer.draw_mesh(&self.meshes.elf_leg, leg, white, 0.1, 0.22);
        }
        let swing = match p.action {
            Some(Action::Chop | Action::Mine) => 2.7 - 1.9 * p.action_t * p.action_t,
            Some(Action::Hand) => 1.25 + 0.25 * (t * 20.0).sin(),
            None => -stride * 0.6,
        };
        let arm = root * Mat4::from_translation(Vec3::new(0.2, 0.55, 0.0)) * Mat4::from_rotation_x(swing);
        self.renderer.draw_mesh(&self.meshes.elf_arm, arm, white, 0.3, 0.22);

        // --- fire
        for (m, lit) in &flames {
            if *lit {
                self.renderer.draw_mesh(&self.meshes.flame, *m, white, 0.0, 1.0);
            } else {
                let pulse = 0.55 + 0.25 * (t * 2.4).sin();
                self.renderer
                    .draw_mesh(&self.meshes.embers, *m, [pulse + 0.3, pulse, pulse], 0.0, 0.9);
            }
        }
        for (pos, col) in &gems {
            let m = Mat4::from_translation(*pos) * Mat4::from_rotation_y(t * 2.0) * Mat4::from_scale(Vec3::splat(0.11));
            self.renderer.draw_mesh(&self.meshes.gem, m, *col, 0.0, 1.0);
        }

        // --- the sleigh's loading bay
        if let Some(m) = bay {
            let alpha = 0.5 + 0.3 * self.deliver_flash;
            self.renderer
                .draw_translucent(&self.meshes.bay, m, [1.0, 0.82, 0.32], 1.0, alpha);
        }

        // --- existing trampoline network arcs (when building trampolines)
        for (from, to) in network_arcs {
            self.draw_bounce_arc(from, to, [0.55, 1.0, 0.72], 0.45, 0.045, false);
        }

        // --- the edge of the warmth
        for entry in self.rings.values_mut() {
            entry.1 = false;
        }
        let mut ring_draws: Vec<((i32, i32, i32), [f32; 3], f32)> = Vec::new();
        let fires: Vec<(Vec2, f32, bool)> = self
            .sim
            .structures()
            .filter(|s| s.heat_radius() > 0.0)
            .map(|s| (s.centre(), s.heat_radius(), s.fuel > 0.0))
            .collect();
        for (centre, radius, lit) in fires {
            if let Some(key) = self.ring_mesh(centre, radius) {
                let col = if lit { [1.0, 0.62, 0.22] } else { [1.0, 0.35, 0.2] };
                ring_draws.push((key, col, 0.5 + 0.12 * (t * 2.2).sin()));
            }
        }
        let ghost = match self.tool {
            Tool::Build(Kind::Trampoline) if !self.demo && self.sim.phase == Phase::Playing => self
                .aim_origin
                .or_else(|| self.hover_tile())
                .map(|tile| (Kind::Trampoline, tile)),
            Tool::Build(kind) if !self.demo && self.sim.phase == Phase::Playing => {
                self.hover_tile().map(|tile| (kind, tile))
            }
            _ => None,
        };
        if let Some((Kind::Brazier, tile)) = ghost
            && let Some(key) = self.ring_mesh(tile.center(), BRAZIER_RADIUS)
        {
            ring_draws.push((key, [1.0, 0.9, 0.6], 0.6));
        }
        for (key, col, alpha) in ring_draws {
            if let Some((mesh, _)) = self.rings.get(&key) {
                self.renderer.draw_translucent(mesh, Mat4::IDENTITY, col, 1.0, alpha);
            }
        }
        let stale: Vec<_> = self.rings.iter().filter(|(_, v)| !v.1).map(|(k, _)| *k).collect();
        for key in stale {
            if let Some((mesh, _)) = self.rings.remove(&key) {
                self.renderer.delete_mesh(mesh);
            }
        }

        // --- build ghost
        if let Some((kind, tile)) = ghost {
            let ok = self.sim.can_build(kind, tile);
            let tint = match ok {
                Ok(()) => [0.55, 1.5, 0.75],
                Err(BuildError::TooFar) => [1.5, 1.2, 0.45],
                Err(_) => [1.7, 0.4, 0.4],
            };
            if kind == Kind::Trampoline {
                let (dir, reach) = self.trampoline_aim(tile);
                let m = self.pad_model(tile, dir);
                self.renderer
                    .draw_translucent(&self.meshes.trampoline_base, m, tint, 0.55, 0.62);
                self.renderer
                    .draw_translucent(&self.meshes.trampoline_pad, m, tint, 0.55, 0.68);
                let (dx, dz) = dir.delta();
                let dest = tile.offset(dx * reach as i32, dz * reach as i32);
                let has_target = self.sim.structure_at(dest).is_some_and(|s| s.kind.is_receiver());
                let arc_col = if ok.is_err() {
                    tint
                } else if has_target {
                    [1.0, 0.90, 0.35]
                } else {
                    [0.55, 1.0, 0.75]
                };
                self.draw_bounce_arc(tile, dest, arc_col, 0.9, 0.075, true);
            } else {
                let m = self.tile_model(tile, self.rot);
                let mesh = match kind {
                    Kind::NutcrackerBox => &self.meshes.nutcracker_box,
                    Kind::MinerBox => &self.meshes.miner_box,
                    Kind::Brazier => &self.meshes.brazier,
                    _ => &self.meshes.workshop,
                };
                self.renderer.draw_translucent(mesh, m, tint, 0.55, 0.62);
                let flat = Mat4::from_translation(self.sim.world.point(tile.center()) + Vec3::Y * 0.3);
                if matches!(kind, Kind::NutcrackerBox | Kind::MinerBox) {
                    self.renderer.draw_overlay(&self.meshes.reach, flat, tint, 1.0);
                }
                if kind != Kind::Brazier {
                    let ahead = tile.step(self.rot);
                    let am = Mat4::from_translation(self.sim.world.point(ahead.center()) + Vec3::Y * 0.32)
                        * Mat4::from_rotation_y(self.rot.yaw())
                        * Mat4::from_scale(Vec3::splat(0.8));
                    self.renderer.draw_overlay(&self.meshes.arrow, am, tint, 1.0);
                }
            }
        } else if self.tool == Tool::Remove
            && !self.demo
            && let Some(tile) = self.hover_tile()
        {
            let m = Mat4::from_translation(self.sim.world.point(tile.center()) + Vec3::Y * 0.25);
            self.renderer
                .draw_overlay(&self.meshes.tile_outline, m, [1.6, 0.4, 0.4], 1.0);
        }

        // --- what the hands would use
        if !self.demo && self.sim.phase == Phase::Playing && self.tool == Tool::None {
            let target = match self.sim.goal {
                Goal::Use(tile) => Some(tile),
                _ => self.sim.focus(),
            };
            if let Some(tile) = target {
                let height = match self.sim.world.node_at(tile) {
                    Some(n) if n.kind == NodeKind::Pine && n.amount > 0 => 2.5,
                    Some(_) => 1.1,
                    None => match self.sim.structure_at(tile).map(|s| s.kind) {
                        Some(Kind::Trampoline) => 0.75,
                        Some(Kind::Sleigh) => 1.9,
                        _ => 1.75,
                    },
                };
                let at = self.sim.world.point(tile.center()) + Vec3::Y * (height + 0.1 * (t * 5.0).sin());
                let m = Mat4::from_translation(at) * Mat4::from_rotation_y(t * 2.5);
                self.renderer
                    .draw_overlay(&self.meshes.marker, m, [1.0, 0.9, 0.35], 1.0);
            }
        }

        // --- snow, heavier as the night wears on
        let night = self.sim.night_progress();
        let count = (50.0 + 100.0 * night) as usize;
        let wind = 0.6 + 1.6 * night;
        for flake in self.snow.iter_mut().take(count) {
            flake.pos.y -= flake.fall * raw_dt * (1.0 + night);
            flake.pos.x += ((t * 0.7 + flake.phase).sin() * 0.5 + wind) * raw_dt;
            if flake.pos.y < 0.0 {
                flake.pos.y += 12.0;
            }
            if flake.pos.x > 16.0 {
                flake.pos.x -= 32.0;
            }
            let world = Vec3::new(
                self.cam_target.x + flake.pos.x,
                self.cam_target.y + flake.pos.y - 1.0,
                self.cam_target.z + flake.pos.z - 2.0,
            );
            let m = Mat4::from_translation(world) * Mat4::from_scale(Vec3::splat(0.035));
            self.renderer.draw_translucent(&self.meshes.gem, m, white, 1.0, 0.8);
        }
    }
}

/// A toybox whose output has nowhere to go: nothing at all stands in front of it.
fn sim_dead_end(sim: &Sim, s: &Structure) -> bool {
    sim.structure_at(s.tile.step(s.dir)).is_none()
}

/// Add the toy's own HUD elements to the shared page shell.
fn build_dom(document: &Document) {
    let Some(body) = document.body() else {
        return;
    };
    body.set_class_name("toy-page toy-minimal-hud toy-twelve");
    let add = |id: &str, class: &str, html: &str| {
        if document.get_element_by_id(id).is_some() {
            return;
        }
        if let Ok(el) = document.create_element("div") {
            el.set_id(id);
            el.set_class_name(class);
            el.set_inner_html(html);
            let _ = body.append_child(&el);
        }
    };
    add("tn-frost", "tn-frost", "");
    add("tn-hud", "tn-hud", HUD_HTML);
    add("tn-mark-ore", "tn-mark tn-mark-ore", "");
    add("tn-mark-camp", "tn-mark tn-mark-camp", "");
    add("tn-intro", "tn-intro", INTRO_HTML);

    let mut bar = String::new();
    for (i, kind) in Kind::BUILDABLE.into_iter().enumerate() {
        let (wood, ore) = kind.cost();
        let cost = if ore > 0 {
            format!("{wood}w {ore}o")
        } else {
            format!("{wood}w")
        };
        let short = match kind {
            Kind::Trampoline => "Bounce",
            Kind::NutcrackerBox => "Nutcracker",
            Kind::Brazier => "Brazier",
            Kind::Workshop => "Teddy",
            _ => "Tin-Bot",
        };
        bar.push_str(&format!(
            r#"<button id="tn-tool-{i}" class="tn-tool" type="button" title="{}"><i class="tn-sw tn-sw-{i}"></i><b>{short}</b><small>{cost}</small><kbd>{}</kbd></button>"#,
            kind.name(),
            i + 1
        ));
    }
    bar.push_str(r#"<button id="tn-rot" class="tn-tool tn-util" type="button" title="Turn what you place"><b>Turn</b><small id="tn-rot-dir">north</small><kbd>R</kbd></button>"#);
    bar.push_str(r#"<button id="tn-del" class="tn-tool tn-util" type="button" title="Pack a toybox or trampoline back up for a refund"><b>Pack up</b><small>refund</small><kbd>X</kbd></button>"#);
    add("tn-build", "tn-build", &bar);
}

fn seed_from_clock(window: &Window) -> u64 {
    let ms = window.performance().map(|p| p.now()).unwrap_or(0.0);
    let wall = js_sys::Date::now();
    (((wall as u64) ^ ((ms * 1000.0) as u64).rotate_left(17)) % 9000) + 1000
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
    let document = window.document().ok_or_else(|| "window has no document".to_string())?;
    let canvas = document
        .get_element_by_id("game-canvas")
        .ok_or_else(|| "missing #game-canvas element".to_string())?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| "#game-canvas is not an HTMLCanvasElement".to_string())?;

    let state = Rc::new(RefCell::new(AppState::new(window.clone(), canvas.clone())?));
    let active_pointer: Rc<std::cell::Cell<Option<i32>>> = Rc::new(std::cell::Cell::new(None));
    let point = |ev: &PointerEvent| Vec2::new(ev.client_x() as f32, ev.client_y() as f32);

    {
        let st = Rc::clone(&state);
        let active = Rc::clone(&active_pointer);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 2 {
                let mut st = st.borrow_mut();
                st.tool = Tool::None;
                st.aim_origin = None;
                return;
            }
            if ev.button() == 0 && active.get().is_none() {
                active.set(Some(ev.pointer_id()));
                st.borrow_mut().pointer_down(point(&ev));
            }
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let active = Rc::clone(&active_pointer);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if active.get().is_none_or(|id| id == ev.pointer_id()) {
                st.borrow_mut().pointer_move(point(&ev));
            }
        });
        canvas
            .add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointermove bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let active = Rc::clone(&active_pointer);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if active.get() == Some(ev.pointer_id()) {
                active.set(None);
                let mut st = st.borrow_mut();
                st.pointer_up();
                if ev.pointer_type() != "mouse" && st.tool == Tool::None {
                    st.pointer = None;
                }
            }
        });
        for name in ["pointerup", "pointercancel"] {
            window
                .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
                .map_err(|e| format!("{name} bind failed: {e:?}"))?;
        }
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |_ev: PointerEvent| {
            let mut st = st.borrow_mut();
            if !st.pointer_down {
                st.pointer = None;
            }
        });
        canvas
            .add_event_listener_with_callback("pointerleave", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerleave bind failed: {e:?}"))?;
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
        let cb = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
            st.borrow_mut().wheel(ev.delta_y() as f32);
        });
        canvas
            .add_event_listener_with_callback("wheel", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("wheel bind failed: {e:?}"))?;
        cb.forget();
    }
    for (name, down) in [("keydown", true), ("keyup", false)] {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key(&ev, down);
        });
        window
            .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
            .map_err(|e| format!("{name} bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let active = Rc::clone(&active_pointer);
        let cb = Closure::<dyn FnMut()>::new(move || {
            active.set(None);
            st.borrow_mut().release_keys();
        });
        window
            .add_event_listener_with_callback("blur", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("blur bind failed: {e:?}"))?;
        cb.forget();
    }

    let bind_button = |id: &str, action: Box<dyn Fn(&mut AppState)>| -> Result<(), String> {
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
    bind_button("btn-reset", Box::new(AppState::new_night))?;
    bind_button("btn-mute", Box::new(AppState::toggle_mute))?;
    bind_button("tn-rot", Box::new(AppState::rotate))?;
    bind_button("tn-del", Box::new(|st| st.select(Tool::Remove)))?;
    for (i, kind) in Kind::BUILDABLE.into_iter().enumerate() {
        bind_button(
            &format!("tn-tool-{i}"),
            Box::new(move |st| st.select(Tool::Build(kind))),
        )?;
    }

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
