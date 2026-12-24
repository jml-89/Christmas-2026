use engine::sim::Rng;
use glam::Vec2;

/// Extra roof overhang past each wall (world units).
pub const EAVE: f32 = 0.35;
/// Thickness radius of the brick chimney walls.
pub const CHIMNEY_WALL: f32 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourseId {
    CalmSuburbia = 0,
    AlpineRoofs = 1,
    BlusteryAlley = 2,
    ReindeerBlitz = 3,
}

impl CourseId {
    pub const ALL: [CourseId; 4] = [
        CourseId::CalmSuburbia,
        CourseId::AlpineRoofs,
        CourseId::BlusteryAlley,
        CourseId::ReindeerBlitz,
    ];

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        self.spec().name
    }

    pub fn subtitle(self) -> &'static str {
        self.spec().subtitle
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            CourseId::CalmSuburbia => "chimney-drop.best.calm-suburbia",
            CourseId::AlpineRoofs => "chimney-drop.best.alpine-roofs",
            CourseId::BlusteryAlley => "chimney-drop.best.blustery-alley",
            CourseId::ReindeerBlitz => "chimney-drop.best.reindeer-blitz",
        }
    }

    pub fn spec(self) -> CourseSpec {
        match self {
            CourseId::CalmSuburbia => CourseSpec {
                name: "Calm Suburbia",
                subtitle: "Still air, wide chimneys, cosy bungalows",
                seed: 0x5A27_A001,
                houses: 8,
                spare_gifts: 5,
                sleigh_speed: 5.0,
                wind_base: 0.0,
                wind_gust: 0.0,
                half_w: (2.3, 2.9),
                wall_h: (2.6, 3.6),
                roof_h: (1.5, 2.1),
                chimney_w: 2.1,
                chimney_rise: (1.1, 1.5),
                gap: (2.2, 3.4),
                snowman_chance: 0.45,
                awning_chance: 0.0,
            },
            CourseId::AlpineRoofs => CourseSpec {
                name: "Steep Alpine Roofs",
                subtitle: "Steady breeze and steep chalet roofs for bank shots",
                seed: 0x5A27_A002,
                houses: 9,
                spare_gifts: 5,
                sleigh_speed: 6.0,
                wind_base: 1.6,
                wind_gust: 0.6,
                half_w: (2.2, 2.7),
                wall_h: (2.4, 3.4),
                roof_h: (3.2, 4.3),
                chimney_w: 1.9,
                chimney_rise: (1.3, 1.8),
                gap: (2.0, 3.2),
                snowman_chance: 0.5,
                awning_chance: 0.35,
            },
            CourseId::BlusteryAlley => CourseSpec {
                name: "Blustery Chimney Alley",
                subtitle: "Tall brick stacks and gusts that swing both ways",
                seed: 0x5A27_A003,
                houses: 10,
                spare_gifts: 6,
                sleigh_speed: 6.0,
                wind_base: 0.0,
                wind_gust: 5.2,
                half_w: (2.0, 2.6),
                wall_h: (3.4, 5.2),
                roof_h: (1.3, 2.0),
                chimney_w: 1.9,
                chimney_rise: (1.9, 3.0),
                gap: (1.8, 3.0),
                snowman_chance: 0.4,
                awning_chance: 0.5,
            },
            CourseId::ReindeerBlitz => CourseSpec {
                name: "Supersonic Reindeer Blitz",
                subtitle: "The reindeer found the espresso. Hold on to your hat",
                seed: 0x5A27_A004,
                houses: 12,
                spare_gifts: 8,
                sleigh_speed: 10.5,
                wind_base: -0.8,
                wind_gust: 1.8,
                half_w: (2.3, 2.9),
                wall_h: (2.6, 4.4),
                roof_h: (1.5, 2.6),
                chimney_w: 2.3,
                chimney_rise: (1.2, 1.8),
                gap: (2.2, 3.6),
                snowman_chance: 0.5,
                awning_chance: 0.3,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CourseSpec {
    pub name: &'static str,
    pub subtitle: &'static str,
    pub seed: u64,
    pub houses: usize,
    pub spare_gifts: u32,
    pub sleigh_speed: f32,
    /// Constant horizontal wind acceleration on falling gifts.
    pub wind_base: f32,
    /// Peak amplitude of the shifting gusts layered on top of `wind_base`.
    pub wind_gust: f32,
    pub half_w: (f32, f32),
    pub wall_h: (f32, f32),
    pub roof_h: (f32, f32),
    pub chimney_w: f32,
    pub chimney_rise: (f32, f32),
    pub gap: (f32, f32),
    pub snowman_chance: f32,
    pub awning_chance: f32,
}

#[derive(Clone, Debug)]
pub struct House {
    /// Centre of the house along the street.
    pub x: f32,
    pub half_w: f32,
    pub wall_h: f32,
    pub roof_h: f32,
    /// Chimney centre along the street (absolute).
    pub chimney_x: f32,
    pub chimney_w: f32,
    /// Absolute height of the chimney rim.
    pub chimney_top: f32,
    /// Palette / decoration variant.
    pub style: u8,
    pub has_vane: bool,
}

impl House {
    pub fn roof_half_span(&self) -> f32 {
        self.half_w + EAVE
    }

    pub fn apex(&self) -> Vec2 {
        Vec2::new(self.x, self.wall_h + self.roof_h)
    }

    /// Height of the pitched roof surface at street position `x`.
    pub fn roof_y_at(&self, x: f32) -> f32 {
        let f = (1.0 - (x - self.x).abs() / self.roof_half_span()).clamp(0.0, 1.0);
        self.wall_h + self.roof_h * f
    }

    /// Half width of the open flue a gift can drop through.
    pub fn flue_half(&self) -> f32 {
        self.chimney_w * 0.5 - CHIMNEY_WALL * 2.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Snowman {
    pub x: f32,
}

impl Snowman {
    pub const BODY_R: f32 = 0.78;
    pub const HEAD_R: f32 = 0.48;

    pub fn body(&self) -> Vec2 {
        Vec2::new(self.x, 0.72)
    }

    pub fn head(&self) -> Vec2 {
        Vec2::new(self.x, 1.78)
    }
}

/// Springy striped shop awning jutting out of a house wall into the gap.
#[derive(Clone, Copy, Debug)]
pub struct Awning {
    /// End attached to the wall (higher).
    pub a: Vec2,
    /// Free outer end (lower).
    pub b: Vec2,
}

#[derive(Clone, Debug)]
pub struct Course {
    pub id: CourseId,
    pub spec: CourseSpec,
    pub houses: Vec<House>,
    pub snowmen: Vec<Snowman>,
    pub awnings: Vec<Awning>,
    /// Street spans `0.0..length`.
    pub length: f32,
    /// Elf depot: every chimney stands for a perk rather than a household.
    pub depot: bool,
}

/// Wall palette slots reserved for the candy-striped elf depot huts.
pub const DEPOT_STYLE_BASE: u8 = 5;

impl Course {
    pub fn generate(id: CourseId) -> Self {
        Self::from_spec(id, id.spec())
    }

    /// Three squat workshop huts in still air: one chimney per perk on offer.
    pub fn depot(seed: u64) -> Self {
        let spec = CourseSpec {
            name: "Elf Depot",
            subtitle: "Drop a gift down a chimney to choose a perk",
            seed,
            houses: 3,
            spare_gifts: 0,
            sleigh_speed: 4.4,
            wind_base: 0.0,
            wind_gust: 0.0,
            half_w: (1.75, 1.95),
            wall_h: (2.2, 2.7),
            roof_h: (1.2, 1.6),
            chimney_w: 2.3,
            chimney_rise: (1.2, 1.5),
            gap: (3.4, 4.0),
            snowman_chance: 0.0,
            awning_chance: 0.0,
        };
        let mut course = Self::from_spec(CourseId::CalmSuburbia, spec);
        for (i, h) in course.houses.iter_mut().enumerate() {
            h.style = DEPOT_STYLE_BASE + (i % 2) as u8;
            h.has_vane = false;
        }
        course.depot = true;
        course
    }

    /// Builds a street from an arbitrary spec; `id` names the archetype it is based on.
    pub fn from_spec(id: CourseId, spec: CourseSpec) -> Self {
        let mut rng = Rng::new(spec.seed);
        let mut houses = Vec::with_capacity(spec.houses);
        let mut snowmen = Vec::new();
        let mut awnings = Vec::new();

        let mut cursor = 2.0_f32;
        for i in 0..spec.houses {
            let half_w = rng.range_f32(spec.half_w.0, spec.half_w.1);
            let wall_h = rng.range_f32(spec.wall_h.0, spec.wall_h.1);
            let roof_h = rng.range_f32(spec.roof_h.0, spec.roof_h.1);
            let x = cursor + half_w;

            let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            let max_dx = (half_w - spec.chimney_w * 0.5 - 0.15).max(0.3);
            let dx = side * rng.range_f32(0.3, 0.62) * half_w;
            let chimney_x = x + dx.clamp(-max_dx, max_dx);

            let mut house = House {
                x,
                half_w,
                wall_h,
                roof_h,
                chimney_x,
                chimney_w: spec.chimney_w,
                chimney_top: 0.0,
                style: (rng.next_u64() % 5) as u8,
                has_vane: i % 2 == 0,
            };
            // The rim must clear the roof at the chimney's uphill wall.
            let uphill_x = chimney_x - side * spec.chimney_w * 0.5;
            let rise = rng.range_f32(spec.chimney_rise.0, spec.chimney_rise.1);
            house.chimney_top = (house.roof_y_at(uphill_x) + rise).min(10.6);

            let gap = rng.range_f32(spec.gap.0, spec.gap.1);
            if i + 1 < spec.houses {
                let gap_left = x + half_w;
                let roll = rng.next_f32();
                if roll < spec.awning_chance && gap >= 2.2 {
                    let y = (wall_h * 0.62).clamp(1.7, 2.6);
                    awnings.push(Awning {
                        a: Vec2::new(gap_left, y),
                        b: Vec2::new(gap_left + 1.25, y - 0.42),
                    });
                } else if roll < spec.awning_chance + spec.snowman_chance && gap >= 2.1 {
                    snowmen.push(Snowman {
                        x: gap_left + gap * 0.5,
                    });
                }
            }

            houses.push(house);
            cursor = x + half_w + gap;
        }

        let length = cursor - 0.5;
        Self {
            id,
            spec,
            houses,
            snowmen,
            awnings,
            length,
            depot: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courses_are_deterministic_and_well_formed() {
        for id in CourseId::ALL {
            let a = Course::generate(id);
            let b = Course::generate(id);
            assert_eq!(a.houses.len(), id.spec().houses);
            assert_eq!(a.length, b.length);
            let mut prev_right = 0.0;
            for h in &a.houses {
                assert!(h.x - h.half_w > prev_right, "houses overlap on {id:?}");
                prev_right = h.x + h.half_w;
                // Chimney sits fully on the roof and pokes well above it.
                assert!((h.chimney_x - h.x).abs() + h.chimney_w * 0.5 <= h.half_w + 1e-3);
                let lo = h.chimney_x - h.chimney_w * 0.5;
                let hi = h.chimney_x + h.chimney_w * 0.5;
                assert!(h.chimney_top > h.roof_y_at(lo) + 0.9);
                assert!(h.chimney_top > h.roof_y_at(hi) + 0.9);
                assert!(h.chimney_top <= 10.6);
                assert!(h.flue_half() * 2.0 > 1.2, "flue too narrow for a gift");
            }
        }
    }
}
