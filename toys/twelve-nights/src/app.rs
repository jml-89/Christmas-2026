//! Browser front end: input, camera, HUD and drawing. All the rules live in `sim`.

use std::collections::HashMap;
use std::f32::consts::TAU;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use engine::ui::{App, Node, Page, PopupLook, Popups, Projector, Store, client_pos};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use web_sys::{Event as DomEvent, KeyboardEvent, PointerEvent, WheelEvent};

use crate::bot::{Bot, Strategy};
use crate::scene::{self, CHUNKS_PER_SIDE};
use crate::sim::{
    Action, BAUBLES_GOAL, BOUNCE_RADIUS, BRAZIER_RADIUS, BUILD_REACH, BuildError, DAWN_SECS, Event, FUEL_CAP,
    GOLD_NIGHT, GREMLIN_DEMAND, Gift, Goal, Item, Kind, Medal, NIGHT_SECS, NIGHTS, NightKind, ORE_CAP, Phase,
    SEASONED_GLOW, SILVER_NIGHT, Sim, Status, Structure, ToyKind, ToyState, WOOD_CAP, YETI_BOUNCE_RADIUS, YETI_DEMAND,
    night_at, record_secs,
};
use crate::world::{Dir, HARVEST_REACH, NodeKind, Tile};

const BEST_KEY: &str = "twelve-nights-best-clear";
const WINS_KEY: &str = "twelve-nights-wins";
/// Milliseconds after the sleigh launches before a tap starts the next valley.
const RETRY_DELAY_MS: f64 = 900.0;
/// Pointer movement in CSS pixels before a press on a building or build button becomes a drag.
const DRAG_THRESHOLD_PX: f32 = 12.0;
/// Seconds a fresh gift offer ignores presses, so a tap already on its way cannot choose by accident.
const GIFT_GUARD_SECS: f32 = 0.45;
/// Upward screen offset while touch-dragging a building so the fingertip does not hide the target tile.
const TOUCH_AIM_LIFT_PX: f32 = 46.0;

const HUD_HTML: &str = r#"
<div class="tn-row tn-journey" title="Spatial valley progression">
  <span id="tn-step-0" class="tn-pip is-on">Camp</span>
  <span id="tn-step-1" class="tn-pip">Gremlin</span>
  <span id="tn-step-2" class="tn-pip">Yeti</span>
  <b id="tn-clock-label">0:00</b>
</div>
<div id="tn-cal" class="tn-cal" title="The twelve nights: tonight, tomorrow's forecast, and the medal lines"></div>
<div class="tn-nightline"><b id="tn-night-label">Night 1 of 12</b><span id="tn-forecast"></span></div>
<div class="tn-row"><label>Warmth</label><div id="tn-warm" class="tn-track tn-warm"><i id="tn-warm-fill"></i></div></div>
<div class="tn-row"><label>Sleigh</label><div class="tn-track tn-sleigh"><i id="tn-sleigh-fill"></i><span id="tn-sleigh-label">0 / 40 baubles</span></div></div>
<div class="tn-pockets">
  <span class="tn-chip tn-c-wood"><i></i><b id="tn-wood">0</b><small id="tn-wood-cap">/16 wood</small></span>
  <span class="tn-chip tn-c-ore"><i></i><b id="tn-ore">0</b><small id="tn-ore-cap">/8 ore</small></span>
  <span class="tn-chip tn-c-part"><i></i><b id="tn-part">0</b><small id="tn-part-cap">/8 baubles</small></span>
</div>
<div id="tn-gifts" class="tn-gifts"></div>
"#;

const BANNER_HTML: &str =
    r#"<small id="tn-banner-night"></small><b id="tn-banner-name"></b><span id="tn-banner-blurb"></span>"#;

const ORDINALS: [&str; 12] = [
    "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth", "Tenth", "Eleventh",
    "Twelfth",
];

/// Seconds the nightfall banner stays up.
const BANNER_SECS: f32 = 5.5;
/// Seconds before nightfall that tomorrow's weather is called out.
const FORECAST_WARN_SECS: f32 = 12.0;

/// The CSS class that colours a night of `kind` on the calendar and the banner.
fn night_class(kind: NightKind) -> &'static str {
    match kind {
        NightKind::Still => "k-still",
        NightKind::FallingStars => "k-stars",
        NightKind::Aurora => "k-aurora",
        NightKind::Whiteout => "k-white",
        NightKind::Bitter => "k-bitter",
        NightKind::Longest => "k-longest",
    }
}

const GIFT_HTML: &str = r#"
<div id="tn-gift-head" class="tn-gift-head"></div>
<div class="tn-gift-row">
  <button id="tn-gift-0" class="tn-gift-btn" type="button"><b id="tn-gift-0-name"></b><small id="tn-gift-0-blurb"></small><kbd>G</kbd></button>
  <button id="tn-gift-1" class="tn-gift-btn" type="button"><b id="tn-gift-1-name"></b><small id="tn-gift-1-blurb"></small><kbd>H</kbd></button>
</div>
"#;

const INTRO_HTML: &str = r#"
<h2>Twelve Nights</h2>
<p class="tn-intro-sub">Hang 40 Baubles on the Sleigh before dawn ends the twelfth night.</p>
<ul>
  <li><b>Twelve nights, then dawn.</b> Lift off by Night 6 for Gold, Night 9 for Silver, Night 12 for Bronze. At dawn the run is over, flown or not.</li>
  <li><b>Every night has its weather.</b> Falling Stars, Northern Lights, a Whiteout, a Bitter Frost: the calendar shows tonight and forecasts tomorrow, so get ready for it.</li>
  <li><b>A gift every nightfall.</b> Each night is colder, but the North Wind leaves a choice of two gifts. Take the one your valley needs.</li>
  <li><b>Let the toys do the work.</b> Nutcrackers chop, Tin-Bots mine, Teddies craft Baubles, Trampolines bounce it all home &mdash; but only beside a burning fire, a lit garland or a glowing star.</li>
  <li><b>Pay the Gremlin &amp; the Yeti.</b> Baubles open the deeper rings, where the rich star ore is. Freeze out there and you lose your pockets and a long thaw.</li>
</ul>
<p class="tn-intro-keys">Tap or click to walk &amp; use &bull; Drag buildings to move &bull; Drag from bar to place &bull; WASD + Space &bull; 1&ndash;5 build &bull; X pack up &bull; G / H take a gift</p>
<p class="tn-intro-go">Tap or press any key to begin</p>
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    None,
    Build(Kind),
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DragState {
    None,
    /// Dragging on open ground to steer the elf continuously.
    Walk,
    /// Pressed on an existing movable building: short tap uses it, dragging moves it.
    PendingMove {
        from: Tile,
        kind: Kind,
        start: Vec2,
    },
    /// Actively dragging an existing building from `from` to a new tile (or onto Pack up).
    MoveBuilding {
        from: Tile,
        kind: Kind,
    },
    /// Pressed on a build-bar button: short tap toggles the tool, dragging places onto the snow.
    PendingBarBuild {
        kind: Kind,
        start: Vec2,
    },
    /// Actively aiming a new building ghost; releasing commits the build.
    PlaceBuilding {
        kind: Kind,
        from_bar: bool,
    },
}

struct Hud {
    sub: Node,
    status: Node,
    layer: Node,
    card: Node,
    mute: Node,
    steps: [Node; 3],
    clock: Node,
    warm: Node,
    warm_fill: Node,
    sleigh_fill: Node,
    sleigh_label: Node,
    days: Vec<Node>,
    night_label: Node,
    forecast: Node,
    banner: Node,
    banner_night: Node,
    banner_name: Node,
    banner_blurb: Node,
    wood: Node,
    ore: Node,
    bauble: Node,
    caps: [Node; 3],
    gifts: Node,
    gift: Node,
    gift_head: Node,
    gift_names: [Node; 2],
    gift_blurbs: [Node; 2],
    build_bar: Node,
    tools: Vec<Node>,
    del: Node,
    frost: Node,
    veil: Node,
    intro: Node,
    mark_ore: Node,
    mark_camp: Node,
    mark_gate: Node,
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
    bauble: GpuMesh,
    gremlin: GpuMesh,
    yeti: GpuMesh,
    gate_barrier: GpuMesh,
    wire_seg: GpuMesh,
    elf_body: GpuMesh,
    elf_leg: GpuMesh,
    elf_arm: GpuMesh,
    landing_ring: GpuMesh,
    reach: GpuMesh,
    tile_outline: GpuMesh,
    bay: GpuMesh,
    marker: GpuMesh,
    gem: GpuMesh,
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
    page: Page,
    store: Store,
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
    pointer: Option<Vec2>,
    pointer_down: bool,
    pointer_is_touch: bool,
    /// The pointer that owns the current press; other fingers are ignored until it lifts.
    active_pointer: Option<i32>,
    drag: DragState,
    /// Queued walk-and-build target when the player places a building slightly beyond BUILD_REACH.
    pending_build: Option<(Kind, Tile)>,
    /// Queued walk-and-pack-up target when the player packs up something out of reach.
    pending_remove: Option<Tile>,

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
    popups: Popups,
    toast: String,
    toast_ttl: f32,
    deliver_flash: f32,
    starfall_flash: f32,
    last_bounce_sfx: f32,
    /// Seconds the current gift offer has been on screen.
    gift_age: f32,
    /// Seconds the nightfall banner has left on screen.
    banner_ttl: f32,
    /// The night whose forecast has already been called out.
    forecast_called: u32,
    /// How much of each weather is in the air right now (whiteout, aurora, frost), eased 0..1.
    weather: [f32; 3],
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
    let s = secs.max(0.0).floor() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn item_name(item: Item) -> &'static str {
    match item {
        Item::Wood => "wood",
        Item::Ore => "ore",
        Item::Bauble => "bauble",
    }
}

impl AppState {
    fn new(page: &Page) -> Result<Self, String> {
        let hud = Hud::new(page);
        page.node("btn-reset").text("New Valley");
        page.node("btn-alley").style("display:none");
        page.node("hud-meter").show(false);

        let renderer = Renderer::from_canvas(&page.canvas)?;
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
            bauble: up(scene::build_item(Item::Bauble))?,
            gremlin: up(scene::build_gremlin())?,
            yeti: up(scene::build_yeti())?,
            gate_barrier: up(scene::build_gate_barrier())?,
            wire_seg: up(scene::build_wire_seg())?,
            elf_body: up(scene::build_elf_body())?,
            elf_leg: up(scene::build_elf_leg())?,
            elf_arm: up(scene::build_elf_arm())?,
            landing_ring: up(scene::build_landing_ring())?,
            reach: up(scene::build_square_outline((HARVEST_REACH * 2 + 1) as f32, 0.09))?,
            tile_outline: up(scene::build_square_outline(1.0, 0.07))?,
            bay: up(scene::build_rect_outline(3.0, 2.0, 0.11))?,
            marker: up(scene::build_marker())?,
            gem: up(scene::build_gem())?,
        };

        let demo = page.url_param("demo").is_some();
        let seed = page
            .url_param("seed")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or_else(|| page.seed_from_clock());
        let skip = page
            .url_param("skip")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.0);

        let mut snow_rng = Rng::new(1224);
        let snow = (0..360)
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
        // `?sandbox`: start with full pockets, for trying out toys, lights & gates.
        if page.url_param("sandbox").is_some() {
            sim.player.wood = WOOD_CAP;
            sim.player.ore = ORE_CAP;
            sim.player.baubles = 6;
        }
        let start = sim.world.point(sim.player.pos);
        let n_chunks = (CHUNKS_PER_SIDE * CHUNKS_PER_SIDE) as usize;
        let store = page.store();
        let mut app = Self {
            best: store.get(BEST_KEY),
            wins: store.get(WINS_KEY).unwrap_or(0),
            page: page.clone(),
            store,
            renderer,
            audio: SynthAudio::new(),
            sim,
            bot: demo.then(|| Bot::new(Strategy::Toyshop)),
            demo,
            gift_age: 0.0,
            banner_ttl: 0.0,
            forecast_called: 0,
            weather: [0.0; 3],
            seed,
            timestep: FixedTimestep::new(1.0 / 60.0),
            time: 0.0,
            last_time_ms: None,
            now_ms: 0.0,
            started: demo,
            over_at_ms: 0.0,
            keys: Keys::default(),
            tool: Tool::None,
            pointer: None,
            pointer_down: false,
            pointer_is_touch: false,
            active_pointer: None,
            drag: DragState::None,
            pending_build: None,
            pending_remove: None,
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
            popups: Popups::new(14),
            toast: String::new(),
            toast_ttl: 0.0,
            deliver_flash: 0.0,
            starfall_flash: 0.0,
            last_bounce_sfx: -1.0,
            hud,
        };
        if skip > 0.0 {
            let steps = (skip.min(900.0) * 60.0) as u32;
            for _ in 0..steps {
                if let Some(bot) = app.bot.as_mut() {
                    bot.update(&mut app.sim);
                }
                app.sim.step(1.0 / 60.0);
                app.sim.events.retain(|e| matches!(e, Event::Won | Event::Dawn));
            }
            app.started = true;
            app.cam_target = app.sim.world.point(app.sim.player.pos);
        }
        Ok(app)
    }

    fn restart(&mut self, new_valley: bool) {
        if new_valley {
            self.seed = self.page.seed_from_clock();
        }
        self.sim = Sim::new(self.seed);
        self.bot = self.demo.then(|| Bot::new(Strategy::Toyshop));
        self.timestep.reset();
        self.started = true;
        self.tool = Tool::None;
        self.drag = DragState::None;
        self.pending_build = None;
        self.pending_remove = None;
        // Warmth and bounce rings are draped over the terrain: a ring kept from the last valley
        // (the campfire's sits on the same tile every time) would hang over the wrong snow.
        for (_, (mesh, _)) in self.rings.drain() {
            self.renderer.delete_mesh(mesh);
        }
        self.popups.clear();
        self.toast_ttl = 0.0;
        self.forecast_called = 0;
        self.show_banner();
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

    /// Take gift `which` (0 or 1) of the two on offer.
    fn choose_gift(&mut self, which: usize) {
        self.audio.unlock();
        if self.demo || !self.started || self.gift_age < GIFT_GUARD_SECS {
            return;
        }
        self.sim.choose_gift(which);
    }

    fn say(&mut self, text: &str) {
        self.toast.clear();
        self.toast.push_str(text);
        self.toast_ttl = 3.2;
    }

    fn select(&mut self, tool: Tool) {
        self.audio.unlock();
        self.start();
        self.pending_build = None;
        self.tool = if self.tool == tool { Tool::None } else { tool };
        self.audio.play_note(1, 520.0, 640.0, 0.0, 0.05, 0.05);
    }

    fn start(&mut self) {
        if !self.started {
            self.started = true;
            self.audio.play_wind_gust(0.5);
            self.show_banner();
        }
    }

    /// Call tomorrow's weather out while there is still time to get ready for it.
    fn call_forecast(&mut self) {
        let sim = &self.sim;
        let night = sim.night();
        if sim.phase != Phase::Playing
            || self.demo
            || self.forecast_called == night
            || sim.night_progress() * NIGHT_SECS < NIGHT_SECS - FORECAST_WARN_SECS
        {
            return;
        }
        self.forecast_called = night;
        if let Some(next) = sim.forecast().filter(|k| *k != NightKind::Still) {
            let line = format!("Tomorrow night: {} \u{2014} {}.", next.name(), next.prepare());
            self.say(&line);
            self.toast_ttl = 6.0;
            self.audio.play_note(0, 523.0, 659.0, 0.0, 0.22, 0.04);
        }
    }

    /// Announce tonight: which night it is, its weather, and what that does.
    fn show_banner(&mut self) {
        let night = self.sim.night().clamp(1, NIGHTS);
        let kind = self.sim.tonight();
        self.hud
            .banner_night
            .text(&format!("The {} Night", ORDINALS[night as usize - 1]));
        self.hud.banner_name.text(kind.name());
        self.hud.banner_blurb.text(kind.blurb());
        self.banner_ttl = BANNER_SECS;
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

    // ------------------------------------------------------------- picking

    fn projector(&self) -> Projector {
        let size = self.page.css_size();
        Projector::new(self.view_proj, size.x, size.y)
    }

    fn ray(&self, screen: Vec2) -> (Vec3, Vec3) {
        let size = self.page.css_size();
        let ndc = Vec2::new(screen.x / size.x * 2.0 - 1.0, 1.0 - screen.y / size.y * 2.0);
        let inv = self.view_proj.inverse();
        let near = inv.project_point3(Vec3::new(ndc.x, ndc.y, -1.0));
        let far = inv.project_point3(Vec3::new(ndc.x, ndc.y, 1.0));
        (near, (far - near).normalize_or_zero())
    }

    fn pick_ground(&self, screen: Vec2) -> Option<Vec3> {
        let (origin, dir) = self.ray(screen);
        self.sim.world.raycast_pick(origin, dir)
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

    fn screen_over_el(node: &Node, screen: Vec2, pad: f32) -> bool {
        let Some(el) = node.el() else {
            return false;
        };
        let rect = el.get_bounding_client_rect();
        let x = screen.x as f64;
        let y = screen.y as f64;
        let p = pad as f64;
        x >= rect.left() - p && x <= rect.right() + p && y >= rect.top() - p && y <= rect.bottom() + p
    }

    fn aim_screen(&self) -> Option<Vec2> {
        let s = self.pointer?;
        let lifted = self.pointer_is_touch
            && matches!(
                self.drag,
                DragState::MoveBuilding { .. } | DragState::PlaceBuilding { .. }
            );
        if lifted {
            Some(Vec2::new(s.x, (s.y - TOUCH_AIM_LIFT_PX).max(8.0)))
        } else {
            Some(s)
        }
    }

    fn aim_tile(&self) -> Option<Tile> {
        let ground = self.pick_ground(self.aim_screen()?)?;
        Some(Tile::of(Vec2::new(ground.x, ground.z)))
    }

    fn hover_tile(&self) -> Option<Tile> {
        let ground = self.pick_ground(self.pointer?)?;
        Some(Tile::of(Vec2::new(ground.x, ground.z)))
    }

    /// Pick a player-built movable structure under the pointer (body hit or footprint tile).
    fn pick_movable_building(&self, screen: Vec2, ground: Vec3) -> Option<(Tile, Kind)> {
        if let Some(tile) = self.pick_object(screen, ground)
            && let Some(s) = self.sim.structure_at(tile)
            && s.kind.is_movable()
        {
            return Some((s.tile, s.kind));
        }
        let tile = Tile::of(Vec2::new(ground.x, ground.z));
        self.sim
            .structure_at(tile)
            .filter(|s| s.kind.is_movable())
            .map(|s| (s.tile, s.kind))
    }

    /// Active placement/relocation preview: `(kind, target_tile, moving_from)`.
    fn ghost_preview(&self) -> Option<(Kind, Tile, Option<Tile>)> {
        if self.demo || self.sim.phase != Phase::Playing {
            return None;
        }
        match self.drag {
            DragState::MoveBuilding { from, kind } => {
                if self
                    .pointer
                    .is_some_and(|s| Self::screen_over_el(&self.hud.build_bar, s, 4.0))
                {
                    return None;
                }
                self.aim_tile().map(|t| (kind, t, Some(from)))
            }
            DragState::PlaceBuilding { kind, .. } => {
                if self
                    .pointer
                    .is_some_and(|s| Self::screen_over_el(&self.hud.build_bar, s, 4.0))
                {
                    return None;
                }
                self.aim_tile().map(|t| (kind, t, None))
            }
            _ => match self.tool {
                Tool::Build(kind) if !self.pointer_is_touch => self.hover_tile().map(|t| (kind, t, None)),
                _ => self.pending_build.map(|(kind, tile)| (kind, tile, None)),
            },
        }
    }

    // --------------------------------------------------------------- input

    fn try_build(&mut self, kind: Kind, tile: Tile) -> bool {
        match self.sim.build(kind, tile) {
            Ok(()) => {
                self.pending_build = None;
                if kind != Kind::Trampoline {
                    self.tool = Tool::None;
                }
                true
            }
            Err(BuildError::TooFar) => {
                self.pending_build = Some((kind, tile));
                let to = tile.center() - self.sim.player.pos;
                let stop = tile.center() - to.normalize_or_zero() * (BUILD_REACH - 1.8).max(1.0);
                self.sim.set_goal(Goal::Walk(stop));
                self.say("Walking closer to place\u{2026}");
                false
            }
            Err(err) => {
                self.pending_build = None;
                self.say(err.message());
                self.audio.play_note(2, 190.0, 140.0, 0.0, 0.12, 0.05);
                false
            }
        }
    }

    /// Pack up the thing on `tile`, walking over first if the elf cannot reach it.
    fn try_remove(&mut self, tile: Tile) -> bool {
        match self.sim.can_remove(tile) {
            Ok(()) => {
                self.pending_remove = None;
                self.sim.remove(tile)
            }
            Err(BuildError::TooFar) => {
                self.pending_remove = Some(tile);
                let to = tile.center() - self.sim.player.pos;
                let stop = tile.center() - to.normalize_or_zero() * (BUILD_REACH - 1.8).max(1.0);
                self.sim.set_goal(Goal::Walk(stop));
                self.say("Walking over to pack it up\u{2026}");
                false
            }
            Err(_) => {
                self.pending_remove = None;
                false
            }
        }
    }

    fn pointer_down(&mut self, screen: Vec2, is_touch: bool) {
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
        self.pointer_is_touch = is_touch;
        self.drag = DragState::None;
        self.pending_build = None;
        self.pending_remove = None;
        let Some(ground) = self.pick_ground(screen) else {
            return;
        };
        let flat = Vec2::new(ground.x, ground.z);
        match self.tool {
            Tool::None => {
                if let Some((from, kind)) = self.pick_movable_building(screen, ground) {
                    self.drag = DragState::PendingMove {
                        from,
                        kind,
                        start: screen,
                    };
                } else if let Some(tile) = self.pick_object(screen, ground)
                    && self.sim.usable(tile)
                {
                    self.sim.set_goal(Goal::Use(tile));
                } else {
                    self.sim.set_goal(Goal::Walk(flat));
                    self.drag = DragState::Walk;
                }
            }
            Tool::Build(kind) => {
                // Pressing directly on an existing movable building lets you drag-adjust it
                // right away without leaving build mode!
                let tile = Tile::of(flat);
                if let Some(s) = self.sim.structure_at(tile)
                    && s.kind.is_movable()
                {
                    self.drag = DragState::PendingMove {
                        from: s.tile,
                        kind: s.kind,
                        start: screen,
                    };
                } else {
                    self.drag = DragState::PlaceBuilding { kind, from_bar: false };
                }
            }
            Tool::Remove => {
                let tile = self
                    .pick_object(screen, ground)
                    .filter(|t| self.sim.structure_at(*t).is_some())
                    .unwrap_or(Tile::of(flat));
                match self.sim.structure_at(tile).map(|s| s.kind) {
                    Some(kind) if kind.is_movable() => {
                        self.try_remove(tile);
                    }
                    Some(_) => self.say("That stays where it is"),
                    None => self.sim.set_goal(Goal::Walk(flat)),
                }
            }
        }
    }

    fn bar_pointer_down(&mut self, kind: Kind, screen: Vec2, is_touch: bool) {
        self.audio.unlock();
        if !self.started {
            self.start();
        }
        if self.maybe_retry() || self.demo {
            return;
        }
        self.pointer = Some(screen);
        self.pointer_down = true;
        self.pointer_is_touch = is_touch;
        self.pending_build = None;
        self.drag = DragState::PendingBarBuild { kind, start: screen };
    }

    fn pointer_move(&mut self, screen: Vec2, is_touch: bool) {
        self.pointer = Some(screen);
        self.pointer_is_touch = is_touch;
        if !self.pointer_down || self.demo || self.sim.phase != Phase::Playing {
            return;
        }
        match self.drag {
            DragState::Walk => {
                if self.tool == Tool::None
                    && let Some(ground) = self.pick_ground(screen)
                {
                    self.sim.set_goal(Goal::Walk(Vec2::new(ground.x, ground.z)));
                }
            }
            DragState::PendingMove { from, kind, start } => {
                if screen.distance(start) >= DRAG_THRESHOLD_PX
                    && self.sim.structure_at(from).is_some_and(|s| s.kind == kind)
                {
                    self.drag = DragState::MoveBuilding { from, kind };
                    self.audio.play_note(1, 420.0, 560.0, 0.0, 0.04, 0.04);
                }
            }
            DragState::PendingBarBuild { kind, start } => {
                if screen.distance(start) >= DRAG_THRESHOLD_PX
                    || !Self::screen_over_el(&self.hud.build_bar, screen, 0.0)
                {
                    self.drag = DragState::PlaceBuilding { kind, from_bar: true };
                    self.tool = Tool::Build(kind);
                    self.audio.play_note(1, 520.0, 660.0, 0.0, 0.045, 0.045);
                }
            }
            DragState::MoveBuilding { .. } | DragState::PlaceBuilding { .. } | DragState::None => {}
        }
    }

    fn pointer_up(&mut self, screen: Option<Vec2>, cancelled: bool) {
        if let Some(s) = screen {
            self.pointer = Some(s);
        }
        let target_tile = self.aim_tile();
        let drag = self.drag;
        self.pointer_down = false;
        self.drag = DragState::None;
        if cancelled || self.demo || self.sim.phase != Phase::Playing {
            if let DragState::PlaceBuilding { from_bar: true, .. } = drag {
                self.tool = Tool::None;
            }
            return;
        }
        match drag {
            DragState::PendingMove { from, .. } => match self.tool {
                Tool::None => {
                    if self.sim.usable(from) {
                        self.sim.set_goal(Goal::Use(from));
                    } else {
                        self.sim.set_goal(Goal::Walk(from.center()));
                    }
                }
                Tool::Build(kind) => {
                    self.try_build(kind, from);
                }
                Tool::Remove => {}
            },
            DragState::MoveBuilding { from, .. } => {
                if screen.is_some_and(|s| Self::screen_over_el(&self.hud.del, s, 8.0)) {
                    if self.try_remove(from) {
                        self.say("Packed up \u{2014} refunded!");
                    }
                    return;
                }
                if screen.is_some_and(|s| Self::screen_over_el(&self.hud.build_bar, s, 4.0)) {
                    return;
                }
                let Some(to) = target_tile else {
                    return;
                };
                if to == from {
                    return;
                }
                if let Err(err) = self.sim.move_structure(from, to) {
                    self.say(err.message());
                    self.audio.play_note(2, 190.0, 140.0, 0.0, 0.12, 0.05);
                }
            }
            DragState::PendingBarBuild { kind, .. } => {
                self.select(Tool::Build(kind));
            }
            DragState::PlaceBuilding { kind, from_bar } => {
                if screen.is_some_and(|s| Self::screen_over_el(&self.hud.build_bar, s, 4.0)) {
                    if from_bar {
                        self.tool = Tool::None;
                    }
                    return;
                }
                if let Some(tile) = target_tile {
                    self.try_build(kind, tile);
                }
                if from_bar {
                    self.tool = Tool::None;
                }
            }
            DragState::Walk | DragState::None => {}
        }
    }

    fn wheel(&mut self, delta: f32) {
        self.zoom = (self.zoom * (1.0 + delta.signum() * 0.1)).clamp(0.55, 1.85);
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
            if down {
                self.pending_build = None;
            }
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
            "g" => self.choose_gift(0),
            "h" => self.choose_gift(1),
            "x" | "delete" | "backspace" => self.select(Tool::Remove),
            "q" | "escape" => {
                self.tool = Tool::None;
                self.pending_build = None;
                self.drag = DragState::None;
            }
            "=" | "+" => self.wheel(-1.0),
            "-" => self.wheel(1.0),
            _ => {}
        }
    }

    fn release_keys(&mut self) {
        self.keys = Keys::default();
        self.pointer_up(None, true);
    }

    // -------------------------------------------------------------- events

    fn pop(&mut self, at: Vec2, lift: f32, text: String, class: &'static str) {
        let pos = self.sim.world.point(at) + Vec3::Y * lift;
        self.popups.push(pos, text, class, 1.2);
    }

    fn near_camera(&self, tile: Tile) -> bool {
        let p = tile.center();
        Vec2::new(self.cam_target.x, self.cam_target.z).distance(p) < 18.0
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
                Event::Moved { to, kind, .. } => {
                    if kind == Kind::Trampoline {
                        self.audio.play_note(1, 360.0, 620.0, 0.0, 0.09, 0.055);
                        self.pop(to.center(), 1.0, "Boing!".into(), "tn-pop tn-pop-build");
                    } else {
                        self.audio.play_wood_thump(0.65);
                        self.audio.play_note(1, 523.25, 659.25, 0.02, 0.09, 0.05);
                        self.pop(to.center(), 1.25, "Moved".into(), "tn-pop tn-pop-build");
                    }
                }
                Event::Removed { .. } => self.audio.play_note(1, 520.0, 300.0, 0.0, 0.1, 0.05),
                Event::Produced { tile, item } => {
                    if item == Item::Bauble && self.near_camera(tile) {
                        self.audio.play_note(0, 880.0, 1320.0, 0.0, 0.09, 0.032);
                    }
                }
                Event::Bounce { from, item, .. } => {
                    if self.near_camera(from) && self.time - self.last_bounce_sfx > 0.11 {
                        self.last_bounce_sfx = self.time;
                        let (lo, hi) = match item {
                            Item::Wood => (240.0, 440.0),
                            Item::Ore => (340.0, 660.0),
                            Item::Bauble => (520.0, 980.0),
                        };
                        self.audio.play_note(0, lo, hi, 0.0, 0.085, 0.032);
                    }
                }
                Event::GateOffered {
                    tile, offered, demand, ..
                } => {
                    self.audio.play_chimney_chime(offered.min(12), offered == demand);
                    self.pop(
                        tile.center(),
                        1.7,
                        format!("{offered} / {demand}"),
                        "tn-pop tn-pop-gate",
                    );
                }
                Event::GateOpened { tile, kind } => {
                    self.audio.play_fanfare(FanfareKind::Strike);
                    if kind == Kind::GremlinGate {
                        self.say(
                            "The Gremlin cheers and opens the Mid-Valley pass! He now warms & boosts nearby toys.",
                        );
                        self.pop(tile.center(), 2.0, "GREMLIN FRIEND!".into(), "tn-pop tn-pop-gate");
                    } else {
                        self.say(
                            "The Yeti grins and opens the Starfall Basin! He now belly-bounces cargo 10 tiles home!",
                        );
                        self.pop(tile.center(), 2.2, "YETI FRIEND!".into(), "tn-pop tn-pop-gate");
                    }
                }
                Event::GateBlocked { zone } => {
                    if zone == 1 {
                        self.say("Gremlin Pass is sealed — bounce or hand 6 Baubles to the Gremlin first!");
                    } else {
                        self.say("Yeti Crossing is sealed — string Christmas lights to the Yeti and bring 10 Baubles!");
                    }
                    self.audio.play_note(2, 220.0, 170.0, 0.0, 0.10, 0.05);
                }
                Event::StarfallStarted { zone, .. } => {
                    self.audio.play_note(0, 1560.0, 620.0, 0.0, 0.45, 0.045);
                    if zone == 0 {
                        self.say("Starfall! A fresh glowing star streaks into the Inner Clearing!");
                    } else if zone == 1 {
                        self.say("Starfall! A glowing comet streaks beyond the Gremlin Pass!");
                    } else {
                        self.say("Starfall! Fresh fallen stars rain into the Outer Basin!");
                    }
                }
                Event::StarfallLanded { tile, .. } => {
                    self.starfall_flash = 1.0;
                    self.audio.play_stone_clack(0.8, false);
                    self.audio.play_chimney_chime(9, true);
                    self.pop(tile.center(), 1.9, "\u{2605} STARFALL!".into(), "tn-pop tn-pop-ore");
                }
                Event::Delivered { total, .. } => {
                    self.deliver_flash = 1.0;
                    let milestone = total % 8 == 0;
                    self.audio.play_chimney_chime((total / 4).min(12), milestone);
                    let at = self.sim.structure_at(self.sim.sleigh_tile).map(Structure::centre);
                    if let Some(at) = at {
                        self.pop(at, 1.7, format!("{total} / {BAUBLES_GOAL}"), "tn-pop tn-pop-part");
                    }
                }
                Event::PocketsFull { item } => {
                    self.say(match item {
                        Item::Wood => "Pockets full of wood \u{2014} feed a fire or place a toybox",
                        Item::Ore => "Pockets full of ore \u{2014} take it to a Teddy Toybox",
                        Item::Bauble => "Arms full of baubles \u{2014} offer them to a gatekeeper or the Sleigh",
                    });
                    self.audio.play_note(2, 240.0, 200.0, 0.0, 0.08, 0.04);
                }
                Event::FireLow { tile } => {
                    if tile == self.sim.campfire_tile {
                        self.say("The campfire is burning low!");
                    } else {
                        self.say("A Yule Brazier is burning low \u{2014} its Christmas lights may blink out");
                    }
                    self.audio.play_creak_warning();
                }
                Event::FireOut { tile } => {
                    if tile == self.sim.campfire_tile {
                        self.say("The campfire is down to embers \u{2014} feed it wood!");
                    } else {
                        self.say("A Yule Brazier went out and its Christmas lights went dark");
                    }
                    self.audio.play_wind_gust(0.7);
                }
                Event::Blackout => {
                    self.say(if self.sim.has_gift(Gift::FurCoat) {
                        "You froze in the dark and were dragged back to the fire \u{2014} thawing out."
                    } else {
                        "You froze in the dark and were dragged back to the fire \u{2014} pockets emptied, thawing out."
                    });
                    self.toast_ttl = 6.0;
                    self.pending_build = None;
                    self.pending_remove = None;
                    self.audio.play_wind_gust(1.0);
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    self.cam_target = self.sim.world.point(self.sim.player.pos);
                }
                Event::Nightfall { night, kind } => {
                    self.show_banner();
                    if night == NIGHTS {
                        self.say(
                            "The twelfth night. Dawn is coming \u{2014} hang the last Baubles or stay in the snow.",
                        );
                    } else {
                        self.say(&format!("Night {night}: {}. {}", kind.name(), kind.blurb()));
                    }
                    self.toast_ttl = 5.0;
                    self.audio.play_wind_gust(if kind.is_harsh() { 1.0 } else { 0.6 });
                    // The valley's bell tolls the night: count the strokes and you know which it is.
                    for stroke in 0..night.min(NIGHTS) {
                        let at = stroke as f64 * 0.3;
                        self.audio.play_note(0, 392.0, 388.0, at, 0.55, 0.05);
                        self.audio.play_note(0, 784.0, 780.0, at, 0.3, 0.018);
                    }
                }
                Event::GiftOffered => {
                    self.gift_age = 0.0;
                    self.audio.play_chimney_chime(6, false);
                }
                Event::GiftTaken { gift } => {
                    self.say(&format!("{} \u{2014} {}.", gift.name(), gift.blurb()));
                    self.audio.play_chimney_chime(10, true);
                    self.pop(
                        self.sim.player.pos,
                        2.0,
                        gift.name().to_uppercase(),
                        "tn-pop tn-pop-gate",
                    );
                }
                Event::Dawn => {
                    self.over_at_ms = self.now_ms;
                    self.tool = Tool::None;
                    self.drag = DragState::None;
                    self.pending_build = None;
                    self.pending_remove = None;
                    self.audio.play_wind_gust(0.6);
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    self.show_card();
                }
                Event::Won => {
                    self.over_at_ms = self.now_ms;
                    self.audio.play_fanfare(FanfareKind::Strike);
                    let secs = record_secs(self.sim.stats.clear_secs);
                    if !self.demo {
                        self.wins += 1;
                        self.store.set(WINS_KEY, self.wins);
                        if self.best.is_none_or(|b| secs < b) {
                            self.best = Some(secs);
                            self.store.set(BEST_KEY, secs);
                        }
                    }
                    self.show_card();
                }
            }
        }
    }

    fn show_card(&mut self) {
        let s = &self.sim.stats;
        let lit_strands = self.sim.light_links().iter().filter(|l| l.lit).count();
        let mut html = String::new();
        let gifts = if self.sim.gifts().is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = self.sim.gifts().iter().map(|g| g.name()).collect();
            format!("<p class=\"tn-card-stats\">Gifts: {}</p>", names.join(" &bull; "))
        };
        if self.sim.phase == Phase::Dawn {
            html.push_str("<h3>Dawn. The Sleigh never flew.</h3>");
            html.push_str(&format!(
                "<p class=\"tn-card-big\">{} / {BAUBLES_GOAL} <small>Baubles hung</small></p>",
                self.sim.delivered
            ));
            html.push_str(match self.sim.unlocked_zone() {
                0 => "<p>The Gremlin never opened his pass. Get a Teddy Toybox crafting early and pay him first.</p>",
                1 => "<p>The Yeti slept through it. Light a garland chain to him: the rich ore is beyond.</p>",
                _ => {
                    "<p>So close. More Tin-Bots on the Outer Basin stars, and a second Teddy to keep up with them.</p>"
                }
            });
            html.push_str(&gifts);
            html.push_str(&format!(
                "<p class=\"tn-card-stats\">{} starfalls &bull; {} bounces &bull; Wood {}/{} &bull; Ore {}/{}{}</p>",
                s.starfalls,
                s.bounces,
                s.wood_by_hand,
                s.wood_by_toy,
                s.ore_by_hand,
                s.ore_by_toy,
                if s.blackouts > 0 {
                    format!(" &bull; froze {}&times;", s.blackouts)
                } else {
                    String::new()
                },
            ));
            html.push_str("<p class=\"tn-card-go\">Tap to try this valley again &bull; <b>N</b> for a new one</p>");
            self.hud.card.html(&html);
            return;
        }
        html.push_str("<h3>The Sleigh lifts into the Aurora!</h3>");
        let medal = Medal::for_night(s.clear_night);
        html.push_str(&format!(
            "<p class=\"tn-card-big\">Night {} <small>{} &bull; {}</small></p>",
            s.clear_night,
            medal.map_or("no medal", Medal::name),
            clock(s.clear_secs)
        ));
        html.push_str(&format!(
            "<p>{}</p>",
            match medal {
                Some(Medal::Gold) => "Gold: off before the worst of the cold.".to_string(),
                Some(Medal::Silver) => format!("Silver. Lift off by Night {} for Gold.", GOLD_NIGHT),
                Some(Medal::Bronze) => format!("Bronze. Lift off by Night {} for Silver.", SILVER_NIGHT),
                None => String::new(),
            }
        ));
        html.push_str(&gifts);
        if let Some(best) = self.best {
            html.push_str(&format!(
                "<p>Best: Night {} ({})</p>",
                night_at(best as f32),
                clock(best as f32)
            ));
        }
        html.push_str(&format!(
            "<p class=\"tn-card-stats\">{} lit light strands &bull; {} starfalls &bull; {} bounces &bull; Wood {}/{} &bull; Ore {}/{}{}</p>",
            lit_strands,
            s.starfalls,
            s.bounces,
            s.wood_by_hand,
            s.wood_by_toy,
            s.ore_by_hand,
            s.ore_by_toy,
            if s.blackouts > 0 { format!(" &bull; froze {}&times;", s.blackouts) } else { String::new() },
        ));
        html.push_str("<p class=\"tn-card-go\">Tap for a new valley &bull; <b>T</b> to replay this seed</p>");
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
        if s.setting_up() {
            return Some(format!("{name} \u{2014} setting up again after the move\u{2026}"));
        }
        Some(match s.kind {
            Kind::GremlinGate if !s.unlocked => format!(
                "Gremlin Gatekeeper \u{2014} demands {}/{} Baubles to open the Mid-Valley pass (bounce or hand them over)",
                s.offered, GREMLIN_DEMAND
            ),
            Kind::GremlinGate => {
                "Friendly Gremlin Tinker \u{2014} radiates warmth, relays cargo, and speeds up nearby toys 1.6\u{00d7}!"
                    .into()
            }
            Kind::YetiGate if !s.unlocked => {
                let light_note = if self.sim.yeti_lit {
                    "Christmas lights connected \u{2713}"
                } else {
                    "needs a lit Christmas-light chain from camp"
                };
                format!(
                    "Slumbering Yeti \u{2014} {}/{} Baubles, {light_note}",
                    s.offered, YETI_DEMAND
                )
            }
            Kind::YetiGate => {
                "Friendly Yeti Belly-Bouncer \u{2014} radiates warmth and flings cargo 10.5 tiles across the snow!"
                    .into()
            }
            Kind::Trampoline => {
                let links = self.sim.linked_structures(tile);
                if links.is_empty() {
                    "Trampoline \u{2014} nothing inside its bounce ring yet. Place a toybox, fire, gate, or Trampoline nearby"
                        .into()
                } else {
                    format!(
                        "Trampoline \u{2014} auto-routes cargo between {}",
                        summarize_kinds(links.iter().map(|(_, k)| *k))
                    )
                }
            }
            Kind::Sleigh if self.sim.delivered > 0 && self.sim.player.baubles == 0 => format!(
                "Sleigh \u{2014} {} of {BAUBLES_GOAL} glowing Baubles hung (tap empty-handed to take baubles back)",
                self.sim.delivered
            ),
            Kind::Sleigh => format!(
                "Sleigh \u{2014} {} of {BAUBLES_GOAL} glowing Baubles hung",
                self.sim.delivered
            ),
            Kind::Campfire | Kind::Brazier if s.fuel > 0.0 => {
                format!(
                    "{name} \u{2014} {} of {} logs; auto-strings Christmas lights to fires within 12 tiles",
                    s.fuel.ceil(),
                    FUEL_CAP
                )
            }
            Kind::Campfire => {
                "Campfire \u{2014} embers only: warm enough for you, not for toyboxes or garlands. Feed it wood!".into()
            }
            Kind::Brazier => {
                "Yule Brazier \u{2014} out. Feed it wood to light it and power its Christmas lights".into()
            }
            Kind::NutcrackerBox | Kind::MinerBox | Kind::Workshop => match s.status {
                Status::Cold => {
                    format!("{name} \u{2014} springs frozen shut: needs a lit fire, Christmas lights, or glowing star")
                }
                Status::Blocked if sim_dead_end(&self.sim, s) => {
                    format!(
                        "{name} \u{2014} chute full: no Trampoline path to storage. Place a Trampoline nearby, or take it by hand"
                    )
                }
                Status::Blocked => format!("{name} \u{2014} chute full: every destination in reach is stocked"),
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
                        "{name} \u{2014} Teddy crafting luminous Baubles ({} wood, {} ore in)",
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

    /// One-line live link/reach summary for placing or moving `kind` onto `tile`.
    fn placement_preview_note(&self, kind: Kind, tile: Tile, ignore: Option<Tile>) -> String {
        let sim = &self.sim;
        if kind == Kind::Trampoline {
            let links = sim.bounce_links_for_ignoring(Kind::Trampoline, tile, ignore);
            if links.is_empty() {
                " Nothing in its ring yet.".to_string()
            } else {
                format!(" Links {}.", summarize_kinds(links.iter().map(|(_, _, k)| *k)))
            }
        } else if kind == Kind::Brazier {
            let links = sim.light_preview_links_ignoring(tile, ignore);
            if links.is_empty() {
                " Place within 12 tiles of a fire to string Christmas lights.".to_string()
            } else {
                format!(" Strings {} Christmas-light strand(s)!", links.len())
            }
        } else {
            let links = sim.bounce_links_for_ignoring(kind, tile, ignore);
            let link_note = if !links.is_empty() {
                format!("Links {}.", summarize_kinds(links.iter().map(|(_, _, k)| *k)))
            } else {
                "Place a Trampoline nearby to bounce cargo.".to_string()
            };
            match kind {
                Kind::NutcrackerBox => {
                    let pines = sim.world.count_in_reach(tile, NodeKind::Pine);
                    format!(" Reaches {pines} pines. {link_note}")
                }
                Kind::MinerBox => {
                    let ore_near = sim.world.count_in_reach(tile, NodeKind::StarOre);
                    format!(" Reaches {ore_near} boulders. {link_note}")
                }
                _ => format!(" {link_note}"),
            }
        }
    }

    /// The one-line nudge at the bottom of the screen.
    fn coach(&self) -> String {
        let sim = &self.sim;
        let p = &sim.player;
        let has = |kind: Kind| sim.structures().any(|s| s.kind == kind);
        if sim.phase == Phase::Won {
            return "The Sleigh has launched into the Aurora! Tap for a new valley.".into();
        }
        if sim.phase == Phase::Dawn {
            return "Dawn broke with the Sleigh still in the snow. Tap to try this valley again.".into();
        }
        if let DragState::MoveBuilding { from, kind } = self.drag {
            if self
                .pointer
                .is_some_and(|s| Self::screen_over_el(&self.hud.del, s, 8.0))
            {
                return format!("Release on Pack up for a full refund of {}.", kind.name());
            }
            let note = self
                .aim_tile()
                .map(|tile| self.placement_preview_note(kind, tile, Some(from)))
                .unwrap_or_default();
            return format!(
                "Moving {} \u{2014} release to drop, or drag onto Pack up.{}",
                kind.name(),
                note
            );
        }
        if sim.tonight() == NightKind::Whiteout {
            let cold = sim
                .structures()
                .filter(|s| s.kind.needs_heat() && s.status == Status::Cold)
                .count();
            if cold > 0 {
                return format!(
                    "Whiteout: {cold} toybox{} out of the glow. Drag {} closer to a fire, or light a Brazier beside {}.",
                    if cold == 1 { " is" } else { "es are" },
                    if cold == 1 { "it" } else { "them" },
                    if cold == 1 { "it" } else { "them" },
                );
            }
        }
        if p.thaw > 0.0 {
            return format!(
                "Thawing out by the fire\u{2026} {:.0}s. Next time, turn back while the Warmth bar still has a third left.",
                p.thaw.ceil()
            );
        }
        if !p.in_warmth && p.warmth < 40.0 {
            return "You are freezing \u{2014} get back to a fire, lit Christmas lights, or a glowing star!".into();
        }
        let build_kind = match self.drag {
            DragState::PlaceBuilding { kind, .. } => Some(kind),
            _ => match self.tool {
                Tool::Build(kind) => Some(kind),
                _ => None,
            },
        };
        if let Some(kind) = build_kind {
            if matches!(self.drag, DragState::PlaceBuilding { .. })
                && self
                    .pointer
                    .is_some_and(|s| Self::screen_over_el(&self.hud.build_bar, s, 4.0))
            {
                return "Release over the bar to cancel placement.".into();
            }
            let (wood, ore) = kind.cost();
            let cost = if ore > 0 {
                format!("{wood} wood + {ore} ore")
            } else {
                format!("{wood} wood")
            };
            let preview_tile = if matches!(self.drag, DragState::PlaceBuilding { .. }) {
                self.aim_tile()
            } else if !self.pointer_is_touch {
                self.hover_tile()
            } else {
                None
            };
            let preview = preview_tile
                .map(|tile| self.placement_preview_note(kind, tile, None))
                .unwrap_or_else(|| {
                    if self.pointer_is_touch {
                        " Touch & drag on the snow to aim, release to place.".to_string()
                    } else {
                        String::new()
                    }
                });
            let hint = match kind {
                Kind::Trampoline => "auto-bounces cargo anywhere inside its ring (gates get Baubles first!)",
                Kind::Brazier => "warmth, and a lit garland to the next fire: a warm path you walk 30% faster",
                Kind::NutcrackerBox => "Nutcrackers chop pines and bounce logs through nearby Trampolines",
                Kind::Workshop => "Clockwork Teddy turns 1 wood + 1 ore \u{2192} 1 luminous Bauble",
                Kind::MinerBox => "Tin-Bots chip star ore; the glowing star keeps them wound",
                _ => "",
            };
            return format!("{} ({cost}) \u{2014} {hint}.{preview}", kind.name());
        }
        if self.tool == Tool::Remove {
            return "Pack up: tap or click a toybox, brazier, or trampoline for a full refund. Q cancels.".into();
        }
        let fire = sim.campfire();
        if sim.embers()
            && sim
                .structures()
                .any(|s| s.kind.needs_heat() && s.status == Status::Cold)
        {
            return "The campfire is out! Embers keep you warm, but toyboxes need a burning fire \u{2014} feed it wood."
                .into();
        }
        if fire.fuel < 2.0 && !has(Kind::NutcrackerBox) {
            return "The campfire is dying. Chop a pine (tap it), then tap the fire to feed it.".into();
        }
        if !has(Kind::NutcrackerBox) {
            return if p.wood < 6 {
                "Chop pines for wood: tap a tree, or walk up and hold Space.".into()
            } else {
                "Place a Nutcracker Toybox [2] beside pines in the fire's ring, and link it with a Trampoline [1]."
                    .into()
            };
        }
        if !has(Kind::Workshop) {
            return if p.ore < 2 {
                "Star ore glows nearby \u{2014} follow the gold STAR marker, mine some, hurry back.".into()
            } else {
                "Place a Teddy Toybox [4] beside the Sleigh to craft glowing Baubles.".into()
            };
        }
        if !sim.gremlin_unlocked() {
            let g = sim.gremlin();
            if sim.delivered > 0 && p.baubles == 0 {
                return format!(
                    "Follow the GREMLIN marker \u{2014} tap the Sleigh empty-handed to take Baubles back for the Gremlin ({}/{}).",
                    g.offered, GREMLIN_DEMAND
                );
            }
            return format!(
                "Follow the GREMLIN marker \u{2014} bounce or carry {}/{} Baubles to open the Mid-Valley pass.",
                g.offered, GREMLIN_DEMAND
            );
        }
        if !sim.yeti_unlocked() {
            let y = sim.yeti();
            if !sim.yeti_lit {
                return format!(
                    "Push into Mid-Valley: string Yule Braziers [3] to bring Christmas lights to the Yeti ({}/{} Baubles).",
                    y.offered, YETI_DEMAND
                );
            }
            return format!(
                "Christmas lights reached the Yeti! Bounce or hand {}/{} Baubles to open the Starfall Basin.{}",
                y.offered,
                YETI_DEMAND,
                self.teddy_hint()
            );
        }
        if sim.structures().filter(|s| s.kind == Kind::Workshop).count() < 2 {
            return format!(
                "Outer Starfall Basin is open: rich ore, bitter cold. {} of {BAUBLES_GOAL} hung.{}",
                sim.delivered,
                self.teddy_hint()
            );
        }
        format!(
            "Outer Starfall Basin is open! {} of {BAUBLES_GOAL} Baubles hung on the Sleigh \u{2014} use the Yeti's 10-tile Belly-Bounce!",
            sim.delivered
        )
    }

    /// One Teddy is the bottleneck of every toyshop; say so until there is a second.
    fn teddy_hint(&self) -> &'static str {
        if self.sim.structures().filter(|s| s.kind == Kind::Workshop).count() < 2 {
            " One Teddy only makes a Bauble every 4 s \u{2014} a second Teddy Toybox [4] doubles the pace."
        } else {
            ""
        }
    }

    fn sync_hud(&mut self, dt: f32) {
        let sim = &self.sim;
        let p = &sim.player;
        let zone_name = match sim.unlocked_zone() {
            0 => "Inner Clearing",
            1 => "Mid-Valley",
            _ => "Starfall Basin",
        };
        self.hud.sub.text(&format!(
            "{zone_name} \u{2022} Valley #{} \u{2022} {}",
            self.seed,
            match self.best {
                Some(b) => format!("Best: Night {} ({})", night_at(b as f32), clock(b as f32)),
                None => "Twelve Nights".into(),
            }
        ));

        self.hud.steps[0].class("tn-pip is-done");
        self.hud.steps[1].class(if sim.gremlin_unlocked() {
            "tn-pip is-done"
        } else {
            "tn-pip is-next"
        });
        self.hud.steps[2].class(if sim.yeti_unlocked() {
            "tn-pip is-done"
        } else if sim.gremlin_unlocked() {
            "tn-pip is-next"
        } else {
            "tn-pip"
        });
        self.hud.clock.text(&clock(sim.time));
        let night = sim.night().min(NIGHTS);
        let tonight = sim.tonight();
        let over = sim.phase != Phase::Playing;
        for (i, day) in self.hud.days.iter_mut().enumerate() {
            let n = i as u32 + 1;
            // Past nights and tonight show their weather; tomorrow shows its forecast; the rest are unknown.
            let state = match n {
                _ if over && n <= night => "is-past",
                _ if n < night => "is-past",
                _ if n == night => "is-now",
                _ if n == night + 1 && !over => "is-next",
                _ => "is-hidden",
            };
            let kind = if state == "is-hidden" {
                "k-unknown"
            } else {
                night_class(sim.night_kind(n))
            };
            let medal = match n {
                GOLD_NIGHT => " m-gold",
                SILVER_NIGHT => " m-silver",
                NIGHTS => " m-bronze",
                _ => "",
            };
            day.class(&format!("tn-day {kind} {state}{medal}"));
            if state == "is-now" {
                day.style(&format!("--p:{:.0}%", sim.night_progress() * 100.0));
            }
        }
        self.hud.night_label.text(&match (sim.phase, sim.medal()) {
            (Phase::Dawn, _) => "Dawn".to_string(),
            (_, Some(Medal::Bronze)) if night >= NIGHTS => {
                format!("Night {night} \u{2022} dawn in {}", clock(sim.secs_to_dawn()))
            }
            _ => format!("Night {night} \u{2022} {}", tonight.name()),
        });
        self.hud.night_label.class(night_class(tonight));
        self.hud.forecast.text(&match sim.forecast() {
            Some(next) if !over => format!("Tomorrow: {}", next.name()),
            _ => String::new(),
        });
        self.hud.forecast.class(match sim.forecast() {
            Some(next) if next.is_harsh() => "is-harsh",
            _ => "",
        });
        self.banner_ttl = (self.banner_ttl - dt).max(0.0);
        self.hud
            .banner
            .class(&if self.banner_ttl > 0.0 && self.started && !over {
                format!("tn-banner is-on {}", night_class(tonight))
            } else {
                "tn-banner".to_string()
            });
        self.hud.warm_fill.style(&format!("width:{:.0}%", p.warmth));
        self.hud.warm.class(if p.in_warmth {
            "tn-track tn-warm is-warming"
        } else if p.warmth < 35.0 {
            "tn-track tn-warm is-freezing"
        } else {
            "tn-track tn-warm"
        });
        let frac = (sim.delivered as f32 / BAUBLES_GOAL as f32).min(1.0);
        self.hud.sleigh_fill.style(&format!("width:{:.1}%", frac * 100.0));
        self.hud
            .sleigh_label
            .text(&format!("{} / {BAUBLES_GOAL} baubles", sim.delivered));
        self.hud.wood.text(&p.wood.to_string());
        self.hud.ore.text(&p.ore.to_string());
        self.hud.bauble.text(&p.baubles.to_string());
        for (i, (item, name)) in [(Item::Wood, "wood"), (Item::Ore, "ore"), (Item::Bauble, "baubles")]
            .into_iter()
            .enumerate()
        {
            self.hud.caps[i].text(&format!("/{} {name}", p.cap(item)));
        }
        let owned: Vec<&str> = sim.gifts().iter().map(|g| g.name()).collect();
        self.hud.gifts.text(&owned.join(" \u{2022} "));

        self.gift_age += dt;
        let offer = sim
            .gift_offer()
            .filter(|_| self.started && !self.demo && sim.phase == Phase::Playing);
        self.hud.gift.class(match offer {
            Some(_) if self.gift_age < GIFT_GUARD_SECS => "tn-gift is-on is-fresh",
            Some(_) => "tn-gift is-on",
            None => "tn-gift",
        });
        if let Some(offer) = offer {
            let more = sim.gifts_waiting().saturating_sub(1);
            self.hud.gift_head.text(&if more > 0 {
                format!("The North Wind left a gift \u{2014} choose one ({more} more waiting)")
            } else {
                "The North Wind left a gift \u{2014} choose one".to_string()
            });
            for (i, gift) in offer.into_iter().enumerate() {
                self.hud.gift_names[i].text(gift.name());
                self.hud.gift_blurbs[i].text(gift.blurb());
            }
        }

        let dragging_building = matches!(
            self.drag,
            DragState::MoveBuilding { .. } | DragState::PlaceBuilding { .. }
        );
        let over_del = matches!(self.drag, DragState::MoveBuilding { .. })
            && self
                .pointer
                .is_some_and(|s| Self::screen_over_el(&self.hud.del, s, 8.0));
        self.hud.build_bar.class(if dragging_building {
            "tn-build is-dragging"
        } else {
            "tn-build"
        });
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
        self.hud.del.class(if over_del {
            "tn-tool tn-util is-drop-ready"
        } else if matches!(self.drag, DragState::MoveBuilding { .. }) {
            "tn-tool tn-util is-drop-hint"
        } else if self.tool == Tool::Remove {
            "tn-tool tn-util is-on"
        } else {
            "tn-tool tn-util"
        });

        let frost = ((70.0 - p.warmth) / 70.0).clamp(0.0, 1.0);
        self.hud.frost.style(&format!("opacity:{:.2}", frost * frost));
        let [white, lights, bitter] = self.weather;
        self.hud
            .veil
            .style(&format!("--white:{white:.2};--lights:{lights:.2};--bitter:{bitter:.2}"));
        self.hud
            .intro
            .class(if self.started { "tn-intro is-gone" } else { "tn-intro" });

        self.toast_ttl = (self.toast_ttl - dt).max(0.0);
        let line = if self.demo {
            "Attract mode: a bot is playing the full spatial progression. Remove ?demo to play yourself.".to_string()
        } else if self.toast_ttl > 0.0 && !dragging_building {
            self.toast.clone()
        } else {
            let inspect = if self.tool == Tool::None && !dragging_building && sim.phase == Phase::Playing {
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
        self.hud
            .status
            .class(if self.toast_ttl > 0.0 && !self.demo && !dragging_building {
                "hud-banner tn-banner is-toast"
            } else {
                "hud-banner tn-banner"
            });

        self.sync_layer(dt);
        self.sync_markers();
    }

    /// Floating numbers and fuel/stock/demand tags over fires, workshops, and gatekeepers.
    fn sync_layer(&mut self, dt: f32) {
        self.popups.tick(dt);
        let cam = self.projector();

        let mut html = String::new();
        let here = self.sim.player.pos;
        for s in self.sim.structures() {
            let max_d = if s.kind.is_gate() { 24.0 } else { 15.0 };
            if s.centre().distance(here) > max_d {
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
                Kind::GremlinGate => {
                    if !s.unlocked {
                        (
                            format!("Gremlin {}/{GREMLIN_DEMAND}", s.offered),
                            "tn-tag tn-tag-gate",
                            1.85,
                        )
                    } else {
                        ("Tinker 1.6\u{00d7}".into(), "tn-tag tn-tag-friend", 1.85)
                    }
                }
                Kind::YetiGate => {
                    if !s.unlocked {
                        let light = if self.sim.yeti_lit {
                            "Lit \u{2713}"
                        } else {
                            "Needs lights"
                        };
                        (
                            format!("Yeti {}/{YETI_DEMAND} \u{2022} {light}", s.offered),
                            "tn-tag tn-tag-gate",
                            2.15,
                        )
                    } else {
                        ("Yeti Relay".into(), "tn-tag tn-tag-friend", 2.25)
                    }
                }
                _ => continue,
            };
            let Some(at) = cam.screen(self.sim.world.point(s.centre()) + Vec3::Y * lift) else {
                continue;
            };
            html.push_str(&format!(
                r#"<div class="{class}" style="left:{:.0}px;top:{:.0}px">{text}</div>"#,
                at.x, at.y
            ));
        }
        for p in self.popups.placed(&cam, PopupLook::rise(0.9), Vec3::ZERO) {
            html.push_str(&format!(
                r#"<div class="{}" style="left:{:.0}px;top:{:.0}px;opacity:{:.2}">{}</div>"#,
                p.popup.class, p.x, p.y, p.opacity, p.popup.html
            ));
        }
        self.hud.layer.html(&html);
    }

    /// Edge-of-screen pointers to the nearest live unlocked star, camp, and next gatekeeper.
    fn sync_markers(&mut self) {
        let cam = self.projector();
        let (w, h) = (cam.size.x, cam.size.y);
        let here = self.sim.player.pos;
        let star = self
            .sim
            .world
            .ore_nodes
            .iter()
            .map(|id| &self.sim.world.nodes[*id as usize])
            .filter(|n| n.amount > 0 && self.sim.tile_unlocked(n.tile))
            .map(|n| n.tile.center())
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        let camp = Some(self.sim.campfire().centre());
        let (gate_pos, gate_label) = if !self.sim.gremlin_unlocked() {
            (Some(self.sim.gremlin_tile.center()), "GREMLIN")
        } else if !self.sim.yeti_unlocked() {
            (Some(self.sim.yeti_tile.center()), "YETI")
        } else {
            (None, "")
        };
        let playing = self.started && self.sim.phase == Phase::Playing;

        let place = |target: Option<Vec2>, label: &str, this: &AppState| -> (String, String) {
            let Some(target) = target.filter(|_| playing) else {
                return ("display:none".into(), String::new());
            };
            let world = this.sim.world.point(target) + Vec3::Y * 0.5;
            let on_screen = cam
                .screen(world)
                .is_some_and(|s| s.x > 30.0 && s.x < w - 30.0 && s.y > 70.0 && s.y < h - 120.0);
            if on_screen {
                return ("display:none".into(), String::new());
            }
            let d = target - Vec2::new(this.cam_target.x, this.cam_target.z);
            let dir = d.normalize_or_zero();
            let rx = (w * 0.5 - 58.0).max(60.0);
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
        let (style, html) = place(star, "STAR", self);
        self.hud.mark_ore.style(&style);
        self.hud.mark_ore.html(&html);
        let (style, html) = place(camp, "CAMP", self);
        self.hud.mark_camp.style(&style);
        self.hud.mark_camp.html(&html);
        let (style, html) = place(gate_pos, gate_label, self);
        self.hud.mark_gate.style(&style);
        self.hud.mark_gate.html(&html);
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
            if !self.demo
                && self.sim.phase == Phase::Playing
                && let Some((kind, tile)) = self.pending_build
            {
                match self.sim.build(kind, tile) {
                    Ok(()) => {
                        self.pending_build = None;
                        if kind != Kind::Trampoline {
                            self.tool = Tool::None;
                        }
                    }
                    Err(BuildError::TooFar) => {
                        if self.sim.goal == Goal::None {
                            self.pending_build = None;
                        }
                    }
                    Err(err) => {
                        self.pending_build = None;
                        self.say(err.message());
                        self.audio.play_note(2, 190.0, 140.0, 0.0, 0.12, 0.05);
                    }
                }
            }
        }
        if self.started
            && !self.demo
            && self.sim.phase == Phase::Playing
            && let Some(tile) = self.pending_remove
        {
            match self.sim.can_remove(tile) {
                Ok(()) => {
                    self.pending_remove = None;
                    if self.sim.remove(tile) {
                        self.say("Packed up \u{2014} refunded!");
                    }
                }
                Err(BuildError::TooFar) if self.sim.goal != Goal::None => {}
                Err(_) => self.pending_remove = None,
            }
        }
        self.handle_events();
        self.call_forecast();
        let target = match self.sim.tonight() {
            _ if self.sim.phase != Phase::Playing => [0.0; 3],
            NightKind::Whiteout => [1.0, 0.0, 0.0],
            NightKind::Aurora => [0.0, 1.0, 0.0],
            NightKind::Bitter | NightKind::Longest => [0.0, 0.0, 1.0],
            NightKind::Still | NightKind::FallingStars => [0.0; 3],
        };
        for (w, t) in self.weather.iter_mut().zip(target) {
            *w += (t - *w) * (raw_dt * 0.9).min(1.0);
        }
        if self.demo && self.sim.phase != Phase::Playing && now_ms - self.over_at_ms > 10000.0 {
            self.restart(true);
        }

        self.walk_phase += self.sim.player.vel.length() * raw_dt * 3.4;
        self.deliver_flash = (self.deliver_flash - raw_dt * 1.6).max(0.0);
        self.starfall_flash = (self.starfall_flash - raw_dt * 1.1).max(0.0);

        self.render(raw_dt);
        self.sync_hud(raw_dt);
    }

    fn lighting(&self) -> LightingEnv {
        let p = self.sim.spatial_progress();
        let aurora_wave = 0.5 + 0.5 * (self.time * 0.45).sin();
        // Endless polar night: Indigo Dusk -> Emerald Aurora -> Deep Solstice Starlight -> Festival Gold.
        let dusk = (
            [0.065, 0.065, 0.175],
            [0.44, 0.42, 0.62],
            [0.27, 0.29, 0.56],
            [0.09, 0.10, 0.22],
        );
        let aurora = (
            [0.022, 0.068 + 0.016 * aurora_wave, 0.105],
            [0.32, 0.52 + 0.06 * aurora_wave, 0.58],
            [0.16, 0.44 + 0.08 * aurora_wave, 0.46],
            [0.05, 0.12, 0.18],
        );
        let solstice = (
            [0.028, 0.036, 0.125],
            [0.46, 0.46, 0.72],
            [0.24, 0.34, 0.66],
            [0.07, 0.09, 0.22],
        );
        let festival = (
            [0.07, 0.08, 0.18],
            [0.74, 0.66, 0.54],
            [0.28, 0.50, 0.56],
            [0.12, 0.14, 0.22],
        );
        // The nights deepen one by one, and the twelfth pales toward dawn.
        let deep = (self.sim.time / DAWN_SECS).clamp(0.0, 1.0);
        let dawn = match self.sim.phase {
            Phase::Dawn => 1.0,
            Phase::Won => 0.0,
            Phase::Playing => ((self.sim.time - (DAWN_SECS - NIGHT_SECS)) / NIGHT_SECS)
                .clamp(0.0, 1.0)
                .powi(2),
        };
        let dim = if self.sim.phase == Phase::Won {
            1.0
        } else {
            1.0 - 0.3 * deep * (1.0 - dawn)
        };
        let (a, b, t) = if self.sim.phase == Phase::Won {
            (solstice, festival, 1.0)
        } else if p < 0.45 {
            (dusk, aurora, p / 0.45)
        } else {
            (aurora, solstice, (p - 0.45) / 0.55)
        };
        let flash = self.starfall_flash * 0.18;
        // Tonight's weather: a whiteout greys everything out, the aurora washes it green, frost blues it.
        let [white, lights, frost] = self.weather;
        let lights = lights * (0.75 + 0.25 * aurora_wave);
        let weather = |c: [f32; 3], grey: [f32; 3], k: f32| {
            let c = lerp3(c, grey, white * k);
            let c = [c[0] * (1.0 - 0.25 * lights), c[1] + 0.16 * lights, c[2] + 0.05 * lights];
            [
                c[0] * (1.0 - 0.3 * frost),
                c[1] * (1.0 - 0.14 * frost),
                c[2] * (1.0 + 0.12 * frost),
            ]
        };
        let clear = lerp3(scale3(lerp3(a.0, b.0, t), dim), [0.42, 0.27, 0.3], dawn * 0.85);
        let clear = weather(clear, [0.3, 0.33, 0.42], 0.75);
        let key_base = lerp3(scale3(lerp3(a.1, b.1, t), dim), [0.95, 0.7, 0.55], dawn * 0.8);
        let key_base = weather(key_base, [0.4, 0.42, 0.5], 0.5);
        let mut env = LightingEnv {
            clear_color: [clear[0] + flash * 0.4, clear[1] + flash * 0.3, clear[2] + flash * 0.1],
            fog_color: scale3(clear, 1.28),
            light_dir: Vec3::new(0.38, 0.86, 0.34).normalize(),
            key_color: [
                key_base[0] + flash,
                key_base[1] + flash * 0.8,
                key_base[2] + flash * 0.3,
            ],
            sky_color: lerp3(scale3(lerp3(a.2, b.2, t), dim), [0.62, 0.42, 0.44], dawn * 0.8),
            ground_color: lerp3(scale3(lerp3(a.3, b.3, t), dim), [0.2, 0.14, 0.2], dawn * 0.6),
            point_pos: [Vec3::ZERO; 4],
            point_col: [[0.0; 3]; 4],
        };

        let elf = self.sim.world.point(self.sim.player.pos);
        env.point_pos[0] = elf + Vec3::Y * 1.3;
        env.point_col[0] = [0.36, 0.31, 0.22];
        let focus = Vec2::new(self.cam_target.x, self.cam_target.z);
        let mut lights: Vec<(f32, Vec3, [f32; 3])> = Vec::new();
        for s in self.sim.structures() {
            let c = s.centre();
            if s.kind.is_fire() {
                let flick = 0.86 + 0.14 * (self.time * 9.0 + c.x * 3.1).sin() * (self.time * 5.3 + c.y).cos();
                let power = if s.fuel > 0.0 {
                    (0.75 + 0.5 * (s.fuel / 6.0).min(1.0)) * if s.kind == Kind::Campfire { 1.25 } else { 0.95 }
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
            } else if s.friendly() {
                let col = if s.kind == Kind::GremlinGate {
                    [0.95, 0.88, 0.36]
                } else {
                    [0.72, 0.92, 1.25]
                };
                lights.push((c.distance(focus), self.sim.world.point(c) + Vec3::Y * 1.6, col));
            }
        }
        for star in self.sim.falling_stars() {
            let p = star.world_pos(&self.sim.world);
            lights.push((Vec2::new(p.x, p.z).distance(focus) * 0.35, p, [1.8, 1.45, 0.65]));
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
    fn pad_model(&self, tile: Tile) -> Mat4 {
        let w = &self.sim.world;
        let c = tile.center();
        let dx = w.height_at(c + Vec2::new(0.45, 0.0)) - w.height_at(c - Vec2::new(0.45, 0.0));
        let dz = w.height_at(c + Vec2::new(0.0, 0.45)) - w.height_at(c - Vec2::new(0.0, 0.45));
        let normal = Vec3::new(-dx / 0.9, 1.0, -dz / 0.9).normalize();
        Mat4::from_translation(w.point(c)) * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, normal))
    }

    fn draw_item(&self, item: Item, m: Mat4) {
        let (mesh, glow) = match item {
            Item::Wood => (&self.meshes.wood, 0.0),
            Item::Ore => (&self.meshes.ore_item, 0.55),
            Item::Bauble => (&self.meshes.bauble, 0.72),
        };
        self.renderer.draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.5, glow);
    }

    /// Draw a sagging garland of multicolor Christmas lights between two tiles.
    fn draw_light_strand(&self, a: Tile, b: Tile, lit: bool, preview: bool) {
        let pa = self.sim.world.point(a.center()) + Vec3::Y * 1.48;
        let pb = self.sim.world.point(b.center()) + Vec3::Y * 1.48;
        let dist = a.center().distance(b.center()).max(1.0);
        let segs = (dist.ceil() as usize).clamp(5, 13);
        let sag = (0.34 + dist * 0.042).min(0.92);
        let pt = |i: usize| -> Vec3 {
            let u = i as f32 / segs as f32;
            let p = pa.lerp(pb, u);
            let ground = self.sim.world.height_at(Vec2::new(p.x, p.z)) + 0.55;
            let y = (p.y - 4.0 * u * (1.0 - u) * sag).max(ground);
            Vec3::new(p.x, y, p.z)
        };
        const PALETTE: [[f32; 3]; 4] = [
            [1.0, 0.24, 0.22],  // ruby red
            [1.0, 0.84, 0.26],  // warm gold
            [0.24, 0.96, 0.44], // emerald
            [0.34, 0.76, 1.0],  // frost blue
        ];

        for i in 0..segs {
            let p0 = pt(i);
            let p1 = pt(i + 1);
            let d = p1 - p0;
            let len = d.length();
            if len > 1e-3 && !preview {
                let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
                let wm = Mat4::from_translation(p0) * Mat4::from_quat(rot) * Mat4::from_scale(Vec3::new(1.0, len, 1.0));
                self.renderer
                    .draw_mesh(&self.meshes.wire_seg, wm, [1.0, 1.0, 1.0], 0.1, 0.0);
            }
            if i == 0 {
                continue;
            }
            let base_col = PALETTE[(i + (a.x + a.z).unsigned_abs() as usize) % PALETTE.len()];
            let twinkle = 0.84 + 0.16 * (self.time * 3.6 - i as f32 * 0.75).sin();
            if preview {
                let bm = Mat4::from_translation(p0) * Mat4::from_scale(Vec3::splat(0.085));
                self.renderer
                    .draw_translucent(&self.meshes.gem, bm, base_col, 1.0, 0.78);
            } else if lit {
                let col = scale3(base_col, twinkle);
                let bm = Mat4::from_translation(p0) * Mat4::from_scale(Vec3::splat(0.082));
                self.renderer.draw_mesh(&self.meshes.gem, bm, col, 0.0, 1.0);
                // Soft warm glow pool on the snow corridor under every second lit bulb.
                if i % 2 == 1 {
                    let snow_y = self.sim.world.height_at(Vec2::new(p0.x, p0.z)) + 0.09;
                    let gm = Mat4::from_translation(Vec3::new(p0.x, snow_y, p0.z))
                        * Mat4::from_scale(Vec3::new(0.85, 0.02, 0.85));
                    self.renderer
                        .draw_translucent(&self.meshes.gem, gm, [1.0, 0.76, 0.34], 1.0, 0.14);
                }
            } else {
                let bm = Mat4::from_translation(p0) * Mat4::from_scale(Vec3::splat(0.068));
                self.renderer
                    .draw_mesh(&self.meshes.gem, bm, [0.24, 0.28, 0.36], 0.2, 0.04);
            }
        }
    }

    /// Draw a glowing beaded parabolic arc from `from` to `to` (for bounce network previews).
    fn draw_bounce_arc(&self, from: Tile, to: Tile, color: [f32; 3], alpha: f32, bead_scale: f32, show_ring: bool) {
        let arc = self.sim.bounce_arc_height(from, to);
        let a = self.sim.world.point(from.center()) + Vec3::Y * 0.26;
        let b = self.sim.world.point(to.center()) + Vec3::Y * 0.26;
        let dist = from.center().distance(to.center()).max(1.0);
        let beads = (dist.ceil() as i32 * 3 + 3).min(20);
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
        let vp = self.page.fit_canvas();
        let aspect = vp.aspect();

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
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.5, 220.0);
        let view = glam::camera::rh::view::look_at_mat4(self.cam_pos, look, Vec3::Y);
        self.view_proj = proj * view;

        let env = self.lighting();
        self.renderer
            .begin_frame_env(vp.width as i32, vp.height as i32, &env, self.view_proj, self.cam_pos);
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

        // --- locked frost barriers sealing unopened passes
        for (zone, unlocked) in [(1u8, self.sim.gremlin_unlocked()), (2u8, self.sim.yeti_unlocked())] {
            if unlocked {
                continue;
            }
            for bt in self.sim.world.gate_barrier_tiles(zone) {
                let base = self.sim.world.point(bt.center());
                let turn = crate::world::tile_hash(self.sim.world.seed, bt, 77) * TAU;
                let pulse = 0.96 + 0.04 * (t * 2.5 + bt.x as f32).sin();
                let m = Mat4::from_translation(base)
                    * Mat4::from_rotation_y(turn)
                    * Mat4::from_scale(Vec3::new(1.0, pulse, 1.0));
                self.renderer.draw_shadow(&self.meshes.gate_barrier, m, base.y);
                self.renderer.draw_mesh(&self.meshes.gate_barrier, m, white, 0.65, 0.28);
            }
        }

        // --- structures (including Gremlin & Yeti gatekeepers/helpers)
        let goal_frac = (self.sim.delivered as f32 / BAUBLES_GOAL as f32).min(1.0);
        let won = self.sim.phase == Phase::Won;
        let mut flames: Vec<(Mat4, bool)> = Vec::new();
        let mut gems: Vec<(Vec3, [f32; 3])> = Vec::new();
        let mut bay: Option<Mat4> = None;
        let ghost = self.ghost_preview();
        let moving_from = match self.drag {
            DragState::MoveBuilding { from, .. } => Some(from),
            _ => None,
        };
        let show_network =
            self.tool == Tool::Build(Kind::Trampoline) || matches!(ghost, Some((Kind::Trampoline, _, _)));
        let mut relay_rings: Vec<(Tile, f32)> = Vec::new();

        for s in self.sim.structures() {
            if moving_from == Some(s.tile) {
                continue;
            }
            let ground = self.sim.world.point(s.centre());
            match s.kind {
                Kind::GremlinGate => {
                    let base_m = self.tile_model(s.tile, s.dir);
                    let spring = if s.since_output < 0.45 {
                        (-s.since_output * 11.0).exp() * (s.since_output * 24.0).sin()
                    } else {
                        0.0
                    };
                    let hop = if s.unlocked {
                        (t * 3.4).sin().abs() * 0.07
                    } else {
                        (t * 5.2).sin().abs() * 0.05
                    };
                    let m = base_m
                        * Mat4::from_translation(Vec3::Y * hop)
                        * Mat4::from_scale(Vec3::new(1.0 - spring * 0.08, 1.0 + spring * 0.16, 1.0 - spring * 0.08));
                    self.renderer.draw_shadow(&self.meshes.gremlin, m, ground.y);
                    self.renderer.draw_mesh(
                        &self.meshes.gremlin,
                        m,
                        white,
                        0.28,
                        if s.unlocked { 0.18 } else { 0.08 },
                    );
                    // Baubles piled in his offering bowl while locked.
                    if !s.unlocked {
                        for i in 0..s.offered.min(4) {
                            let ox = -0.10 + 0.08 * (i % 2) as f32;
                            let oz = -0.34 + 0.06 * (i / 2) as f32;
                            let bm = base_m
                                * Mat4::from_translation(Vec3::new(ox, 0.14 + 0.07 * (i / 2) as f32, oz))
                                * Mat4::from_scale(Vec3::splat(0.72));
                            self.draw_item(Item::Bauble, bm);
                        }
                    } else {
                        // Glowing warm brass lantern orb atop his post!
                        let lantern = (base_m * Vec4::new(0.36, 1.44, 0.18, 1.0)).truncate();
                        gems.push((lantern, [1.0, 0.88, 0.34]));
                        for (slot_i, slot) in s.pad.iter().take(2).enumerate() {
                            let pos = ground + Vec3::Y * (1.2 + slot_i as f32 * 0.25);
                            let im = Mat4::from_translation(pos) * Mat4::from_rotation_y(t * 2.0);
                            self.draw_item(slot.item, im);
                        }
                        if show_network && self.near_camera(s.tile) {
                            relay_rings.push((s.tile, BOUNCE_RADIUS));
                        }
                    }
                }
                Kind::YetiGate => {
                    let base_m = self.tile_model(s.tile, s.dir);
                    let spring = if s.since_output < 0.50 {
                        (-s.since_output * 9.0).exp() * (s.since_output * 22.0).sin()
                    } else {
                        0.0
                    };
                    let breathe = 0.03 * (t * 2.0).sin();
                    let (sx, sy, sz) = if s.unlocked {
                        (
                            1.12 - spring * 0.14,
                            1.12 + spring * 0.22 + breathe,
                            1.12 - spring * 0.14,
                        )
                    } else {
                        (1.08, 0.84 + breathe * 0.6, 1.08)
                    };
                    let m = base_m * Mat4::from_scale(Vec3::new(sx, sy, sz));
                    self.renderer.draw_shadow(&self.meshes.yeti, m, ground.y);
                    self.renderer
                        .draw_mesh(&self.meshes.yeti, m, white, 0.32, if s.unlocked { 0.22 } else { 0.08 });
                    // Glowing star orb atop his pole when Christmas lights reach him or he's awakened!
                    if self.sim.yeti_lit || s.unlocked {
                        let pole_top = (base_m * Vec4::new(0.56, 1.74, -0.14, 1.0)).truncate();
                        gems.push((pole_top, [1.0, 0.86, 0.32]));
                    }
                    if !s.unlocked {
                        for i in 0..s.offered.min(5) {
                            let ang = (i as f32 / 5.0) * TAU + t * 0.35;
                            let bm = base_m
                                * Mat4::from_translation(Vec3::new(ang.cos() * 0.44, 0.12, -0.52 + ang.sin() * 0.14))
                                * Mat4::from_scale(Vec3::splat(0.75));
                            self.draw_item(Item::Bauble, bm);
                        }
                    } else {
                        for (slot_i, slot) in s.pad.iter().take(2).enumerate() {
                            let pos = ground + Vec3::Y * (1.75 + slot_i as f32 * 0.25);
                            let im = Mat4::from_translation(pos) * Mat4::from_rotation_y(t * 2.2);
                            self.draw_item(slot.item, im);
                        }
                        if show_network && self.near_camera(s.tile) {
                            relay_rings.push((s.tile, YETI_BOUNCE_RADIUS));
                        }
                    }
                }
                Kind::Trampoline => {
                    let m = self.pad_model(s.tile);
                    self.renderer.draw_shadow(&self.meshes.trampoline_base, m, ground.y);
                    self.renderer
                        .draw_mesh(&self.meshes.trampoline_base, m, white, 0.35, 0.0);
                    let spring = if s.since_output < 0.45 {
                        (-s.since_output * 11.0).exp() * (s.since_output * 26.0).sin()
                    } else {
                        0.0
                    };
                    let dip = if !s.pad.is_empty() && s.status != Status::Blocked {
                        -0.045 * (s.progress * std::f32::consts::PI).sin()
                    } else {
                        0.0
                    };
                    let pad_m = m
                        * Mat4::from_translation(Vec3::Y * (spring * 0.08 + dip))
                        * Mat4::from_scale(Vec3::new(1.0 - spring * 0.08, 1.0 + spring * 0.18, 1.0 - spring * 0.08));
                    self.renderer
                        .draw_mesh(&self.meshes.trampoline_pad, pad_m, white, 0.35, 0.05);

                    for (slot_i, slot) in s.pad.iter().take(2).enumerate() {
                        let idle_hop = if s.status == Status::Blocked {
                            (t * 6.5 + ground.x * 1.7 + slot_i as f32 * 1.3).sin().abs() * 0.24
                        } else {
                            0.0
                        };
                        let spread = if s.pad.len() > 1 {
                            Vec3::new(if slot_i == 0 { -0.14 } else { 0.14 }, 0.0, 0.0)
                        } else {
                            Vec3::ZERO
                        };
                        let pos = ground + spread + Vec3::Y * (0.24 + dip + idle_hop);
                        let im = Mat4::from_translation(pos) * Mat4::from_rotation_y(t * 1.2 + slot_i as f32);
                        self.draw_item(slot.item, im);
                    }
                    if show_network && self.near_camera(s.tile) {
                        relay_rings.push((s.tile, BOUNCE_RADIUS));
                    }
                }
                Kind::Sleigh => {
                    let lean = 1.0 - goal_frac;
                    let lift = if won { 0.32 + 0.10 * (t * 2.0).sin() } else { 0.0 };
                    let m = Mat4::from_translation(ground + Vec3::Y * (lift - 0.07 * lean))
                        * Mat4::from_rotation_x(-0.12 * lean)
                        * Mat4::from_rotation_z(0.16 * lean);
                    self.renderer.draw_shadow(&self.meshes.sleigh, m, ground.y);
                    self.renderer.draw_mesh(
                        &self.meshes.sleigh,
                        m,
                        white,
                        0.5,
                        0.15 * goal_frac + 0.18 * self.deliver_flash + if won { 0.25 } else { 0.0 },
                    );
                    let gm = Mat4::from_translation(ground);
                    self.renderer.draw_mesh(&self.meshes.gifts, gm, white, 0.3, 0.0);
                    // Hanging festive baubles light up along the sleigh rim as you deliver them!
                    let hung = (self.sim.delivered / 4).min(10);
                    for i in 0..hung {
                        let fx = -0.95 + (i % 5) as f32 * 0.47;
                        let fz = if i < 5 { -0.58 } else { 0.58 };
                        let bm =
                            m * Mat4::from_translation(Vec3::new(fx, 0.72, fz)) * Mat4::from_scale(Vec3::splat(0.72));
                        self.draw_item(Item::Bauble, bm);
                    }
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
                            for i in 0..s.out.min(3) {
                                let pm = m * Mat4::from_translation(Vec3::new(-0.26 + 0.2 * i as f32, 0.47, -0.24));
                                self.draw_item(Item::Bauble, pm);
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

        // --- sagging Christmas-light garlands connecting outposts!
        for link in self.sim.light_links() {
            self.draw_light_strand(link.a, link.b, link.lit, false);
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
            let key_m = root
                * Mat4::from_translation(Vec3::new(0.0, 0.34, 0.11))
                * Mat4::from_rotation_z(key_spin)
                * Mat4::from_scale(Vec3::splat(0.50));
            self.renderer
                .draw_mesh(&self.meshes.windup_key, key_m, white, 0.7, 0.12);

            if let Some(cargo) = toy.carrying {
                let cm =
                    root * Mat4::from_translation(Vec3::new(0.0, 0.90, -0.04)) * Mat4::from_scale(Vec3::splat(0.85));
                self.draw_item(cargo, cm);
            }
        }

        // --- live Starfall meteors streaking down across the night sky!
        for star in self.sim.falling_stars() {
            let pos = star.world_pos(&self.sim.world);
            let core_m =
                Mat4::from_translation(pos) * Mat4::from_rotation_y(t * 7.0) * Mat4::from_scale(Vec3::splat(0.42));
            self.renderer
                .draw_mesh(&self.meshes.gem, core_m, [1.0, 0.94, 0.62], 0.0, 1.0);
            for step in 1..=6 {
                let mut prev = *star;
                prev.t = (star.t - step as f32 * 0.04).max(0.0);
                let tp = prev.world_pos(&self.sim.world);
                let s = 0.28 * (1.0 - step as f32 / 7.5);
                let tm = Mat4::from_translation(tp) * Mat4::from_scale(Vec3::splat(s));
                let col = lerp3([1.0, 0.85, 0.36], [1.0, 0.42, 0.18], step as f32 / 6.0);
                self.renderer
                    .draw_translucent(&self.meshes.gem, tm, col, 1.0, 0.85 - step as f32 * 0.11);
            }
            let ring_pos = self.sim.world.point(star.target.center()) + Vec3::Y * 0.24;
            let pulse = 1.4 + 0.5 * (t * 8.0).sin().abs();
            let rm = Mat4::from_translation(ring_pos) * Mat4::from_scale(Vec3::splat(pulse));
            self.renderer
                .draw_overlay(&self.meshes.landing_ring, rm, [1.0, 0.86, 0.32], 1.0);
        }

        // --- flying items bouncing in parabolic arcs across the snow!
        for f in self.sim.flying() {
            let pos = f.world_pos(&self.sim.world);
            let dir_v = f.to.center() - f.from.center();
            let yaw = (-dir_v.x).atan2(-dir_v.y);
            let spin = match f.item {
                Item::Bauble => Mat4::from_rotation_y(f.t * TAU * 2.0),
                _ => Mat4::from_rotation_x(f.t * TAU * 1.5) * Mat4::from_rotation_z(f.t * 3.0),
            };
            let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw) * spin;
            let ground_y = self.sim.world.height_at(Vec2::new(pos.x, pos.z));
            let shadow_mesh = match f.item {
                Item::Wood => &self.meshes.wood,
                Item::Ore => &self.meshes.ore_item,
                Item::Bauble => &self.meshes.bauble,
            };
            self.renderer.draw_shadow(shadow_mesh, m, ground_y);
            self.draw_item(f.item, m);

            let trail_col = match f.item {
                Item::Wood => [1.0, 0.90, 0.65],
                Item::Ore => [1.0, 0.86, 0.38],
                Item::Bauble => [1.0, 0.36, 0.34],
            };
            for back in [0.08f32, 0.16, 0.24] {
                if back > 0.20 && f.item != Item::Bauble {
                    continue;
                }
                let u = f.t - back;
                if u > 0.02 {
                    let mut ghost_f = *f;
                    ghost_f.t = u;
                    let tp = ghost_f.world_pos(&self.sim.world);
                    let s = if back < 0.12 {
                        0.068
                    } else if back < 0.20 {
                        0.046
                    } else {
                        0.032
                    };
                    let tm = Mat4::from_translation(tp) * Mat4::from_scale(Vec3::splat(s));
                    self.renderer
                        .draw_translucent(&self.meshes.gem, tm, trail_col, 1.0, 0.78);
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

        // --- fire & status gems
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

        // --- existing bounce network links (when placing or dragging trampolines)
        if show_network {
            for (from, to) in self.sim.active_network_links_ignoring(moving_from) {
                if self.near_camera(from) || self.near_camera(to) {
                    self.draw_bounce_arc(from, to, [0.48, 1.0, 0.72], 0.40, 0.042, false);
                }
            }
        }

        // --- warmth & bounce-radius rings
        for entry in self.rings.values_mut() {
            entry.1 = false;
        }
        let mut ring_draws: Vec<((i32, i32, i32), [f32; 3], f32)> = Vec::new();
        let warm_hubs: Vec<(Vec2, f32, [f32; 3])> = self
            .sim
            .structures()
            .filter(|s| self.sim.glow_radius(s) > 0.0 && moving_from != Some(s.tile))
            .map(|s| {
                let col = match s.kind {
                    Kind::GremlinGate => [0.55, 1.0, 0.52],
                    Kind::YetiGate => [0.55, 0.88, 1.0],
                    _ if s.fuel > 0.0 => [1.0, 0.62, 0.22],
                    _ => [1.0, 0.35, 0.2],
                };
                (s.centre(), self.sim.glow_radius(s), col)
            })
            .collect();
        for (centre, radius, col) in warm_hubs {
            if let Some(key) = self.ring_mesh(centre, radius) {
                ring_draws.push((key, col, 0.48 + 0.12 * (t * 2.2).sin()));
            }
        }
        if show_network {
            for (tile, radius) in relay_rings {
                if let Some(key) = self.ring_mesh(tile.center(), radius) {
                    let col = if radius > BOUNCE_RADIUS + 1.0 {
                        [0.52, 0.90, 1.0]
                    } else {
                        [0.35, 1.0, 0.62]
                    };
                    ring_draws.push((key, col, 0.30));
                }
            }
        } else if self.tool == Tool::None && moving_from.is_none() && !self.demo && self.sim.phase == Phase::Playing {
            let hovered_relay = self
                .pointer
                .filter(|_| !self.pointer_down)
                .and_then(|s| self.pick_ground(s).and_then(|g| self.pick_object(s, g)))
                .or_else(|| self.sim.focus())
                .and_then(|t| {
                    self.sim
                        .structure_at(t)
                        .filter(|s| s.is_relay())
                        .map(|s| (t, s.bounce_radius()))
                });
            if let Some((tile, radius)) = hovered_relay
                && let Some(key) = self.ring_mesh(tile.center(), radius)
            {
                ring_draws.push((key, [0.35, 1.0, 0.62], 0.45));
            }
        }
        if let Some((Kind::Brazier, tile, move_from)) = ghost {
            let glow = if self.sim.has_gift(Gift::SeasonedLogs) {
                BRAZIER_RADIUS + SEASONED_GLOW
            } else {
                BRAZIER_RADIUS
            };
            if let Some(key) = self.ring_mesh(tile.center(), glow) {
                ring_draws.push((key, [1.0, 0.9, 0.6], 0.6));
            }
            // Preview glowing Christmas-light garlands to every anchor within 12.5 tiles!
            for (anchor, _) in self.sim.light_preview_links_ignoring(tile, move_from) {
                self.draw_light_strand(tile, anchor, true, true);
            }
        }
        if let Some((Kind::Trampoline, tile, move_from)) = ghost
            && let Some(key) = self.ring_mesh(tile.center(), BOUNCE_RADIUS)
        {
            let check = match move_from {
                Some(from) => self.sim.can_move(from, tile),
                None => self.sim.can_build(Kind::Trampoline, tile),
            };
            let col = match check {
                Ok(()) => [0.38, 1.0, 0.65],
                Err(BuildError::TooFar) => [1.0, 0.85, 0.35],
                Err(_) => [1.0, 0.35, 0.35],
            };
            ring_draws.push((key, col, 0.68));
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

        // --- origin footprint when dragging an existing building
        if let Some(from) = moving_from {
            let m = Mat4::from_translation(self.sim.world.point(from.center()) + Vec3::Y * 0.22);
            self.renderer
                .draw_overlay(&self.meshes.tile_outline, m, [0.75, 0.85, 1.0], 0.65);
        }

        // --- build / move ghost
        if let Some((kind, tile, move_from)) = ghost {
            let ok = match move_from {
                Some(from) => self.sim.can_move(from, tile),
                None => self.sim.can_build(kind, tile),
            };
            let tint = match ok {
                Ok(()) => [0.55, 1.5, 0.75],
                Err(BuildError::TooFar) => [1.5, 1.2, 0.45],
                Err(_) => [1.7, 0.4, 0.4],
            };
            let actively_dragging = matches!(
                self.drag,
                DragState::MoveBuilding { .. } | DragState::PlaceBuilding { .. }
            );
            let lift = if actively_dragging {
                0.18 + 0.04 * (t * 6.0).sin()
            } else {
                0.0
            };
            let lift_m = Mat4::from_translation(Vec3::Y * lift);
            let tile_m = Mat4::from_translation(self.sim.world.point(tile.center()) + Vec3::Y * 0.24);
            self.renderer.draw_overlay(&self.meshes.tile_outline, tile_m, tint, 1.0);
            if kind == Kind::Trampoline {
                let m = lift_m * self.pad_model(tile);
                self.renderer
                    .draw_translucent(&self.meshes.trampoline_base, m, tint, 0.55, 0.62);
                self.renderer
                    .draw_translucent(&self.meshes.trampoline_pad, m, tint, 0.55, 0.68);
                for (from, to, other_kind) in self.sim.bounce_links_for_ignoring(Kind::Trampoline, tile, move_from) {
                    let arc_col = if ok.is_err() {
                        tint
                    } else if other_kind == Kind::Trampoline {
                        [0.50, 1.0, 0.76]
                    } else {
                        [1.0, 0.90, 0.35]
                    };
                    self.draw_bounce_arc(from, to, arc_col, 0.88, 0.068, true);
                }
            } else {
                let dir = self.sim.preview_dir(kind, tile);
                let m = lift_m * self.tile_model(tile, dir);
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
                for (from, to, _) in self.sim.bounce_links_for_ignoring(kind, tile, move_from) {
                    let arc_col = if ok.is_err() { tint } else { [1.0, 0.90, 0.35] };
                    self.draw_bounce_arc(from, to, arc_col, 0.82, 0.06, true);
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
        if !self.demo && self.sim.phase == Phase::Playing && self.tool == Tool::None && moving_from.is_none() {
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
                        Some(Kind::GremlinGate) => 1.9,
                        Some(Kind::YetiGate) => 2.3,
                        _ => 1.75,
                    },
                };
                let at = self.sim.world.point(tile.center()) + Vec3::Y * (height + 0.1 * (t * 5.0).sin());
                let m = Mat4::from_translation(at) * Mat4::from_rotation_y(t * 2.5);
                self.renderer
                    .draw_overlay(&self.meshes.marker, m, [1.0, 0.9, 0.35], 1.0);
            }
        }

        // --- snow, brisker in deeper spatial rings
        let zone_k = self.sim.world.zone_of(self.sim.player.pos) as f32 * 0.45;
        let blizzard = self.weather[0];
        let count = ((65.0 + 75.0 * zone_k + 220.0 * blizzard) as usize).min(self.snow.len());
        let wind = 0.7 + 1.1 * zone_k + 7.0 * blizzard;
        let flake_size = 0.035 + 0.02 * blizzard;
        for flake in self.snow.iter_mut().take(count) {
            flake.pos.y -= flake.fall * raw_dt * (1.0 + zone_k * 0.6 + blizzard);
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
            let m = Mat4::from_translation(world) * Mat4::from_scale(Vec3::splat(flake_size));
            self.renderer.draw_translucent(&self.meshes.gem, m, white, 1.0, 0.8);
        }
    }
}

/// Format a short human-readable list of connected structure names (deduped up to 3 entries).
fn summarize_kinds(kinds: impl IntoIterator<Item = Kind>) -> String {
    let mut names: Vec<&'static str> = Vec::new();
    let mut total = 0usize;
    for k in kinds {
        total += 1;
        let n = k.name();
        if !names.contains(&n) {
            names.push(n);
        }
    }
    match names.len() {
        0 => String::new(),
        1 => {
            if total > 1 {
                format!("{total} {}s", names[0])
            } else {
                names[0].to_string()
            }
        }
        2 => format!("{} & {}", names[0], names[1]),
        _ => format!("{}, {} & {} more", names[0], names[1], names.len() - 2),
    }
}

/// A toybox whose output has no path to any compatible storage destination.
fn sim_dead_end(sim: &Sim, s: &Structure) -> bool {
    s.output_item()
        .is_some_and(|item| !sim.has_route_from_tile(s.tile, item))
}

impl Hud {
    /// Add the toy's own HUD elements to the shared page shell and take handles on all of it.
    fn new(page: &Page) -> Self {
        page.set_body_class("toy-page toy-minimal-hud toy-twelve");
        let veil = page.add("tn-veil", "tn-veil", "<i></i><i></i><i></i>");
        let frost = page.add("tn-frost", "tn-frost", "");
        page.add("tn-hud", "tn-hud", HUD_HTML);
        let mark_ore = page.add("tn-mark-ore", "tn-mark tn-mark-ore", "");
        let mark_camp = page.add("tn-mark-camp", "tn-mark tn-mark-camp", "");
        let mark_gate = page.add("tn-mark-gate", "tn-mark tn-mark-gate", "");
        let banner = page.add("tn-banner", "tn-banner", BANNER_HTML);
        let intro = page.add("tn-intro", "tn-intro", INTRO_HTML);
        if let Some(cal) = page.el("tn-cal") {
            let pips: String = (1..=NIGHTS)
                .map(|n| format!(r#"<i id="tn-day-{n}" class="tn-day"></i>"#))
                .collect();
            cal.set_inner_html(&pips);
        }
        // The gift card rides in the bottom stack, just above the status line.
        let gift = match page.query(".toy-bottom-hud").el() {
            Some(stack) => page.add_in(stack, "div", "tn-gift", "tn-gift", GIFT_HTML),
            None => page.add("tn-gift", "tn-gift", GIFT_HTML),
        };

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
        bar.push_str(r#"<button id="tn-del" class="tn-tool tn-util" type="button" title="Pack a toybox or trampoline back up for a refund"><b>Pack up</b><small>refund</small><kbd>X</kbd></button>"#);
        let build_bar = page.add("tn-build", "tn-build", &bar);

        Self {
            sub: page.node("hud-pins"),
            status: page.node("hud-status"),
            layer: page.node("hud-bubbles"),
            card: page.node("hud-scoreboard"),
            mute: page.node("btn-mute"),
            steps: [0, 1, 2].map(|i| page.node(&format!("tn-step-{i}"))),
            clock: page.node("tn-clock-label"),
            warm: page.node("tn-warm"),
            warm_fill: page.node("tn-warm-fill"),
            sleigh_fill: page.node("tn-sleigh-fill"),
            sleigh_label: page.node("tn-sleigh-label"),
            days: (1..=NIGHTS).map(|n| page.node(&format!("tn-day-{n}"))).collect(),
            night_label: page.node("tn-night-label"),
            forecast: page.node("tn-forecast"),
            banner_night: page.node("tn-banner-night"),
            banner_name: page.node("tn-banner-name"),
            banner_blurb: page.node("tn-banner-blurb"),
            banner,
            wood: page.node("tn-wood"),
            ore: page.node("tn-ore"),
            bauble: page.node("tn-part"),
            caps: ["tn-wood-cap", "tn-ore-cap", "tn-part-cap"].map(|id| page.node(id)),
            gifts: page.node("tn-gifts"),
            gift,
            gift_head: page.node("tn-gift-head"),
            gift_names: [0, 1].map(|i| page.node(&format!("tn-gift-{i}-name"))),
            gift_blurbs: [0, 1].map(|i| page.node(&format!("tn-gift-{i}-blurb"))),
            tools: (0..Kind::BUILDABLE.len())
                .map(|i| page.node(&format!("tn-tool-{i}")))
                .collect(),
            del: page.node("tn-del"),
            build_bar,
            frost,
            veil,
            intro,
            mark_ore,
            mark_camp,
            mark_gate,
        }
    }
}

fn is_touch(ev: &PointerEvent) -> bool {
    ev.pointer_type() != "mouse"
}

pub fn run() -> Result<(), String> {
    let app = App::build(AppState::new)?;

    app.on_canvas("pointerdown", |s, ev: PointerEvent| {
        ev.prevent_default();
        if ev.button() == 2 {
            s.tool = Tool::None;
            s.pending_build = None;
            s.drag = DragState::None;
            return;
        }
        if ev.button() == 0 && s.active_pointer.is_none() {
            s.active_pointer = Some(ev.pointer_id());
            s.pointer_down(client_pos(&ev), is_touch(&ev));
        }
    })?;
    app.on_window("pointermove", |s, ev: PointerEvent| {
        if s.active_pointer.is_none_or(|id| id == ev.pointer_id()) {
            s.pointer_move(client_pos(&ev), is_touch(&ev));
        }
    })?;
    for (name, cancelled) in [("pointerup", false), ("pointercancel", true)] {
        app.on_window(name, move |s, ev: PointerEvent| {
            if s.active_pointer == Some(ev.pointer_id()) {
                s.active_pointer = None;
                s.pointer_up(Some(client_pos(&ev)), cancelled);
                if is_touch(&ev) && s.tool == Tool::None {
                    s.pointer = None;
                }
            }
        })?;
    }
    app.on_canvas("pointerleave", |s, _ev: PointerEvent| {
        if !s.pointer_down {
            s.pointer = None;
        }
    })?;
    app.no_context_menu()?;
    app.on_canvas("wheel", |s, ev: WheelEvent| s.wheel(ev.delta_y() as f32))?;
    for (name, down) in [("keydown", true), ("keyup", false)] {
        app.on_window(name, move |s, ev: KeyboardEvent| s.on_key(&ev, down))?;
    }
    app.on_window("blur", |s, _ev: DomEvent| {
        s.active_pointer = None;
        s.release_keys();
    })?;

    app.on_click("btn-reset", AppState::new_night)?;
    app.on_click("btn-mute", AppState::toggle_mute)?;
    app.on_click("tn-del", |s| s.select(Tool::Remove))?;
    for which in 0..2 {
        let Some(btn) = app.page.el(&format!("tn-gift-{which}")) else {
            continue;
        };
        let target = btn.clone();
        app.on(&target, "pointerdown", move |s, ev: PointerEvent| {
            ev.prevent_default();
            let _ = btn.blur();
            if ev.button() == 0 {
                s.choose_gift(which);
            }
        })?;
    }
    for (i, kind) in Kind::BUILDABLE.into_iter().enumerate() {
        let Some(btn) = app.page.el(&format!("tn-tool-{i}")) else {
            continue;
        };
        let target = btn.clone();
        app.on(&target, "pointerdown", move |s, ev: PointerEvent| {
            ev.prevent_default();
            let _ = btn.blur();
            if ev.button() == 0 && s.active_pointer.is_none() {
                s.active_pointer = Some(ev.pointer_id());
                s.bar_pointer_down(kind, client_pos(&ev), is_touch(&ev));
            }
        })?;
    }

    app.run(AppState::frame)
}
