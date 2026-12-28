//! The toys' shared UI kit.
//!
//! This file is the pure half (formatting, URL parsing, screen projection, floating popups): it
//! builds and tests natively. [`dom`] is the browser half (page shell, cached DOM nodes, event
//! wiring, storage, the frame loop) and only exists on `wasm32`; its items are re-exported here.

use glam::{Mat4, Vec2, Vec3, Vec4};

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
pub use dom::*;

/// Minimal HTML escaping for text placed inside markup or a quoted attribute.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// `1234567` → `1,234,567`.
pub fn fmt_num(n: impl Into<u64>) -> String {
    let digits = n.into().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `earned` filled stars out of `total`: `★★☆`.
pub fn stars(earned: usize, total: usize) -> String {
    (0..total).map(|i| if i < earned { '★' } else { '☆' }).collect()
}

/// The value of `key` in a URL's query string (`""` for a bare `?key`).
pub fn url_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == key).then(|| v.to_string())
    })
}

/// A camera plus the CSS size of the canvas: turns world points into CSS pixels.
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    pub view_proj: Mat4,
    pub size: Vec2,
}

impl Projector {
    pub fn new(view_proj: Mat4, width: f32, height: f32) -> Self {
        Self {
            view_proj,
            size: Vec2::new(width, height),
        }
    }

    /// Normalised device coordinates of a world point, or `None` when it is behind the camera.
    pub fn ndc(&self, world: Vec3) -> Option<Vec3> {
        let clip = self.view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
        (clip.w > 0.1).then(|| clip.truncate() / clip.w)
    }

    /// CSS pixel position (origin top-left) of a world point, unclamped.
    pub fn screen(&self, world: Vec3) -> Option<Vec2> {
        let ndc = self.ndc(world)?;
        Some(Vec2::new(
            (ndc.x * 0.5 + 0.5) * self.size.x,
            (1.0 - (ndc.y * 0.5 + 0.5)) * self.size.y,
        ))
    }
}

/// Clamp to `[lo, hi]`, preferring `lo` when the range is inverted (a screen too small for both
/// margins).
pub fn clamp_span(v: f32, lo: f32, hi: f32) -> f32 {
    v.clamp(lo, hi.max(lo))
}

/// A world-anchored label that rises, pops in and fades out.
#[derive(Clone, Debug)]
pub struct Popup<K = ()> {
    pub pos: Vec3,
    pub html: String,
    pub class: &'static str,
    pub kind: K,
    pub ttl: f32,
    pub max_ttl: f32,
}

impl<K> Popup<K> {
    pub fn age(&self) -> f32 {
        self.max_ttl - self.ttl
    }
}

/// How popups move: world units risen per second, extra scale at birth, and fade-out seconds.
#[derive(Clone, Copy, Debug)]
pub struct PopupLook {
    pub rise: f32,
    pub pop: f32,
    pub fade: f32,
}

impl PopupLook {
    pub const fn rise(rise: f32) -> Self {
        Self {
            rise,
            pop: 0.5,
            fade: 0.35,
        }
    }
}

/// One popup resolved for this frame: its anchor in CSS pixels plus its animation state. `place`
/// callbacks adjust `x`/`y` (clamping to the toy's safe area, staggering) before it is written.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a, K> {
    pub popup: &'a Popup<K>,
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
    pub scale: f32,
}

impl<K> Placed<'_, K> {
    pub fn write(&self, out: &mut String) {
        use std::fmt::Write;
        let _ = write!(
            out,
            r#"<div class="{}" style="left:{:.1}px;top:{:.1}px;opacity:{:.2};transform:translate(-50%,-100%) scale({:.2});">{}</div>"#,
            self.popup.class, self.x, self.y, self.opacity, self.scale, self.popup.html
        );
    }
}

/// A capped queue of [`Popup`]s; the oldest is dropped when a new one would exceed the cap.
#[derive(Clone, Debug)]
pub struct Popups<K = ()> {
    pub items: Vec<Popup<K>>,
    cap: usize,
}

impl<K> Popups<K> {
    pub fn new(cap: usize) -> Self {
        Self {
            items: Vec::with_capacity(cap),
            cap,
        }
    }

    pub fn push_kind(&mut self, pos: Vec3, html: impl Into<String>, class: &'static str, kind: K, ttl: f32) {
        if self.items.len() >= self.cap {
            self.items.remove(0);
        }
        self.items.push(Popup {
            pos,
            html: html.into(),
            class,
            kind,
            ttl,
            max_ttl: ttl,
        });
    }

    pub fn tick(&mut self, dt: f32) {
        for p in &mut self.items {
            p.ttl -= dt;
        }
        self.items.retain(|p| p.ttl > 0.0);
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Resolve every on-screen popup for this frame, oldest first. `origin` is subtracted from
    /// each world position (for toys that render relative to a moving origin).
    pub fn placed(&self, cam: &Projector, look: PopupLook, origin: Vec3) -> Vec<Placed<'_, K>> {
        self.items
            .iter()
            .filter_map(|p| {
                let age = p.age();
                let at = cam.screen(p.pos + Vec3::Y * (age * look.rise) - origin)?;
                Some(Placed {
                    popup: p,
                    x: at.x,
                    y: at.y,
                    opacity: (p.ttl / look.fade).clamp(0.0, 1.0),
                    scale: 1.0 + look.pop * (1.0 - (age / 0.16).clamp(0.0, 1.0)),
                })
            })
            .collect()
    }

    /// Append the markup for every popup to `out`, after `place` has had its say on each anchor.
    pub fn write(&self, out: &mut String, cam: &Projector, look: PopupLook, mut place: impl FnMut(&mut Placed<'_, K>)) {
        for mut p in self.placed(cam, look, Vec3::ZERO) {
            place(&mut p);
            p.write(out);
        }
    }

    /// [`Popups::write`] with the usual placement: keep the anchor `margin_x` from the sides and
    /// between `top` and `bottom` pixels from the top and bottom edges.
    pub fn write_within(
        &self,
        out: &mut String,
        cam: &Projector,
        look: PopupLook,
        margin_x: f32,
        top: f32,
        bottom: f32,
    ) {
        let size = cam.size;
        self.write(out, cam, look, |p| {
            p.x = clamp_span(p.x, margin_x, size.x - margin_x);
            p.y = clamp_span(p.y, top, size.y - bottom);
        });
    }
}

impl<K: Default> Popups<K> {
    pub fn push(&mut self, pos: Vec3, html: impl Into<String>, class: &'static str, ttl: f32) {
        self.push_kind(pos, html, class, K::default(), ttl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_helpers() {
        assert_eq!(
            esc(r#"<a href="x">&</a>"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;"
        );
        assert_eq!(fmt_num(0u32), "0");
        assert_eq!(fmt_num(999u32), "999");
        assert_eq!(fmt_num(1000u32), "1,000");
        assert_eq!(fmt_num(1_234_567u64), "1,234,567");
        assert_eq!(stars(2, 3), "★★☆");
    }

    #[test]
    fn url_params() {
        let url = "https://x.test/toy/?demo&seed=42&name=a=b#frag";
        assert_eq!(url_param(url, "demo").as_deref(), Some(""));
        assert_eq!(url_param(url, "seed").as_deref(), Some("42"));
        assert_eq!(url_param(url, "name").as_deref(), Some("a=b"));
        assert_eq!(url_param(url, "frag"), None);
        assert_eq!(url_param("https://x.test/", "seed"), None);
    }

    #[test]
    fn projector_maps_the_view_centre_to_the_canvas_centre() {
        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::opengl::perspective(1.0, 2.0, 0.1, 100.0);
        let cam = Projector::new(proj * view, 800.0, 400.0);
        let centre = cam.screen(Vec3::ZERO).unwrap();
        assert!((centre - Vec2::new(400.0, 200.0)).length() < 0.01);
        // Up in the world is up on screen (smaller y); behind the camera is nowhere.
        assert!(cam.screen(Vec3::Y).unwrap().y < 200.0);
        assert!(cam.screen(Vec3::new(0.0, 0.0, 20.0)).is_none());
    }

    #[test]
    fn popups_cap_expire_and_stay_inside_their_margins() {
        let mut pops: Popups = Popups::new(2);
        pops.push(Vec3::new(-100.0, 0.0, 0.0), "a", "pop", 1.0);
        pops.push(Vec3::ZERO, "b", "pop", 2.0);
        pops.push(Vec3::ZERO, "c", "pop", 2.0);
        assert_eq!(
            pops.items.iter().map(|p| p.html.as_str()).collect::<Vec<_>>(),
            ["b", "c"]
        );

        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
        let cam = Projector::new(
            glam::camera::rh::proj::opengl::perspective(1.0, 2.0, 0.1, 100.0) * view,
            800.0,
            400.0,
        );
        pops.push(Vec3::new(-100.0, 0.0, 0.0), "far left", "pop", 2.0);
        let mut html = String::new();
        pops.write_within(&mut html, &cam, PopupLook::rise(1.5), 60.0, 70.0, 90.0);
        assert!(html.contains(r#"<div class="pop" style="left:60.0px;"#), "{html}");
        assert!(html.contains("scale(1.50)"), "{html}");

        pops.tick(1.0);
        assert_eq!(pops.items.len(), 2);
        pops.tick(1.5);
        assert!(pops.is_empty());
    }
}
