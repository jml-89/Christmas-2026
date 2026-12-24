use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::mesh::{MeshBuilder, MeshData};
use engine::sim::Rng;
use glam::{Mat4, Quat, Vec3};

use crate::cargo::{CargoKind, GIFT_STYLES};
use crate::sim::{SLEIGH_BED_WIDTH, SLEIGH_BED_Y, SLEIGH_PIVOT_Y};

const GIFT_PALETTES: [([f32; 3], [f32; 3]); GIFT_STYLES as usize] = [
    ([0.84, 0.16, 0.22], [0.98, 0.80, 0.24]), // Classic Crimson + Gold
    ([0.14, 0.62, 0.40], [0.98, 0.94, 0.82]), // Pine Emerald + Cream
    ([0.20, 0.56, 0.86], [0.92, 0.96, 1.00]), // Frosted Sapphire + Silver
    ([0.62, 0.24, 0.66], [0.98, 0.78, 0.30]), // Sugarplum + Gold
];

/// Build Santa's iconic sleigh + seated Santa, centered at the runner pivot `(0, SLEIGH_PIVOT_Y, 0)`
/// so rotating by `-sleigh_lean` around Z rocks naturally on the snow.
pub fn build_sleigh() -> MeshData {
    let mut mb = MeshBuilder::new();
    let py = SLEIGH_PIVOT_Y;
    let bed_y = SLEIGH_BED_Y - py; // local Y of cargo bed top

    let crimson = [0.80, 0.13, 0.19];
    let crimson_dark = [0.58, 0.08, 0.14];
    let gold = [0.96, 0.78, 0.28];
    let wood = [0.46, 0.28, 0.16];
    let wood_plank = [0.56, 0.36, 0.20];
    let velvet = [0.44, 0.09, 0.14];
    let fur = [0.96, 0.97, 0.99];
    let skin = [0.97, 0.76, 0.64];
    let belt = [0.14, 0.14, 0.16];

    // Twin curved golden runners
    for &z in &[-0.78_f32, 0.78] {
        // Main flat runner blade
        mb.add_box(Vec3::new(0.45, -py + 0.07, z), Vec3::new(4.9, 0.12, 0.12), gold);
        // Front upturned runner curl
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(3.08, -py + 0.34, z)) * Mat4::from_rotation_z(0.68),
            Vec3::new(0.88, 0.12, 0.12),
            gold,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(3.38, -py + 0.78, z)) * Mat4::from_rotation_z(1.45),
            Vec3::new(0.46, 0.11, 0.12),
            gold,
        );
        mb.add_icosphere(Vec3::new(3.26, -py + 1.02, z), 0.11, 0, gold);
        // Rear curl
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(-2.08, -py + 0.22, z)) * Mat4::from_rotation_z(-0.55),
            Vec3::new(0.55, 0.11, 0.12),
            gold,
        );

        // Support struts
        for &sx in &[-1.35_f32, 0.0, 1.35, 2.35] {
            mb.add_box(Vec3::new(sx, (-py + bed_y) * 0.45, z), Vec3::new(0.11, bed_y + py - 0.18, 0.11), gold);
        }
    }

    // Cargo bed deck (spacious flat platform from -1.62 to +1.62, top flush at `bed_y`)
    mb.add_box(
        Vec3::new(0.0, bed_y - 0.16, 0.0),
        Vec3::new(SLEIGH_BED_WIDTH + 0.12, 0.32, 1.66),
        crimson,
    );
    // Warm oak cargo planks flush with top of bed
    for i in 0..5 {
        let z = -0.58 + i as f32 * 0.29;
        mb.add_box(
            Vec3::new(0.0, bed_y - 0.02, z),
            Vec3::new(SLEIGH_BED_WIDTH - 0.04, 0.04, 0.24),
            if i % 2 == 0 { wood_plank } else { wood },
        );
    }
    // Gold trim rails along front/back Z edges of cargo bed
    for &z in &[-0.84_f32, 0.84] {
        mb.add_box(
            Vec3::new(0.0, bed_y - 0.06, z),
            Vec3::new(SLEIGH_BED_WIDTH + 0.16, 0.12, 0.08),
            gold,
        );
        // Subtle cargo side-lip (low enough not to obscure bottom gift)
        mb.add_box(
            Vec3::new(0.0, bed_y + 0.07, z * 0.96),
            Vec3::new(SLEIGH_BED_WIDTH, 0.14, 0.08),
            crimson_dark,
        );
    }
    // Backrest curl behind cargo bay (-X)
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-1.74, bed_y + 0.28, 0.0)) * Mat4::from_rotation_z(0.28),
        Vec3::new(0.22, 0.78, 1.66),
        crimson,
    );
    mb.add_box(
        Vec3::new(-1.86, bed_y + 0.64, 0.0),
        Vec3::new(0.18, 0.12, 1.72),
        gold,
    );

    // Front Cockpit for Santa (+X side: x in [1.65, 2.85])
    mb.add_box(Vec3::new(2.22, bed_y - 0.14, 0.0), Vec3::new(1.24, 0.38, 1.56), crimson);
    // Side cockpit panels
    for &z in &[-0.74_f32, 0.74] {
        mb.add_box(Vec3::new(2.22, bed_y + 0.26, z), Vec3::new(1.18, 0.50, 0.12), crimson);
        mb.add_box(Vec3::new(2.22, bed_y + 0.52, z), Vec3::new(1.22, 0.09, 0.14), gold);
    }
    // Front curved nose dashboard
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(2.82, bed_y + 0.34, 0.0)) * Mat4::from_rotation_z(-0.26),
        Vec3::new(0.22, 0.84, 1.56),
        crimson,
    );
    mb.add_box(Vec3::new(2.92, bed_y + 0.72, 0.0), Vec3::new(0.16, 0.11, 1.62), gold);
    // Velvet seat bench + backrest separating Santa from cargo bay
    mb.add_box(Vec3::new(2.00, bed_y + 0.16, 0.0), Vec3::new(0.62, 0.24, 1.32), velvet);
    mb.add_box(Vec3::new(1.70, bed_y + 0.44, 0.0), Vec3::new(0.16, 0.62, 1.46), crimson_dark);
    mb.add_box(Vec3::new(1.70, bed_y + 0.74, 0.0), Vec3::new(0.18, 0.09, 1.52), gold);

    // Brass lantern housing on the bow
    mb.add_box(Vec3::new(3.04, bed_y + 0.62, 0.0), Vec3::new(0.18, 0.08, 0.14), gold);
    mb.add_cylinder(Vec3::new(3.08, bed_y + 0.76, 0.0), 0.14, 0.06, 0.12, 6, gold);

    // --- Seated Santa Claus (facing +X, craning slightly!) ---
    let sx = 2.08_f32;
    let sy = bed_y + 0.28;
    // Plump red coat torso
    mb.add_icosphere(Vec3::new(sx, sy + 0.34, 0.0), 0.34, 1, crimson);
    // Black belt + gold buckle
    mb.add_cylinder(Vec3::new(sx, sy + 0.24, 0.0), 0.34, 0.34, 0.11, 10, belt);
    mb.add_box(Vec3::new(sx + 0.33, sy + 0.295, 0.0), Vec3::new(0.08, 0.13, 0.16), gold);
    // White fur collar trim
    mb.add_cylinder(Vec3::new(sx, sy + 0.60, 0.0), 0.27, 0.24, 0.11, 10, fur);
    // Head
    mb.add_icosphere(Vec3::new(sx + 0.03, sy + 0.82, 0.0), 0.22, 1, skin);
    // Rosy nose
    mb.add_icosphere(Vec3::new(sx + 0.23, sy + 0.81, 0.0), 0.055, 0, [0.95, 0.44, 0.44]);
    // Fluffy beard
    mb.add_icosphere(Vec3::new(sx + 0.16, sy + 0.69, 0.0), 0.18, 1, fur);
    mb.add_icosphere(Vec3::new(sx + 0.20, sy + 0.59, 0.0), 0.13, 0, fur);
    // Arms holding reins
    for &z in &[-0.28_f32, 0.28] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(sx + 0.24, sy + 0.44, z)) * Mat4::from_rotation_z(-0.35),
            Vec3::new(0.42, 0.16, 0.16),
            crimson,
        );
        mb.add_icosphere(Vec3::new(sx + 0.45, sy + 0.37, z), 0.09, 0, belt);
    }
    // Santa Hat (brim + drooping cone + white pom)
    mb.add_cylinder(Vec3::new(sx + 0.02, sy + 0.94, 0.0), 0.24, 0.23, 0.10, 10, fur);
    mb.add_cylinder_transformed(
        Mat4::from_translation(Vec3::new(sx + 0.01, sy + 1.02, 0.0)) * Mat4::from_rotation_z(0.28),
        0.21,
        0.04,
        0.44,
        8,
        crimson,
    );
    mb.add_icosphere(Vec3::new(sx - 0.13, sy + 1.44, 0.0), 0.09, 0, fur);

    mb.build()
}

/// Emissive warm lantern glass for Santa's sleigh bow (drawn in sleigh local space).
pub fn build_sleigh_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    let bed_y = SLEIGH_BED_Y - SLEIGH_PIVOT_Y;
    mb.add_icosphere(Vec3::new(3.08, bed_y + 0.68, 0.0), 0.12, 0, [1.0, 0.90, 0.52]);
    mb.build()
}

/// Build a charming low-poly reindeer facing `+X` with base at `y = 0`.
pub fn build_reindeer(is_rudolph: bool) -> MeshData {
    let mut mb = MeshBuilder::new();
    let coat = if is_rudolph { [0.54, 0.34, 0.20] } else { [0.46, 0.29, 0.17] };
    let belly = [0.76, 0.64, 0.50];
    let hoof = [0.16, 0.13, 0.12];
    let harness = [0.84, 0.14, 0.20];
    let gold = [0.98, 0.82, 0.28];
    let antler = [0.78, 0.68, 0.52];
    let eye = [0.08, 0.08, 0.10];

    // Four legs
    for &(lx, lz) in &[(-0.34_f32, -0.17_f32), (-0.34, 0.17), (0.34, -0.17), (0.34, 0.17)] {
        mb.add_box(Vec3::new(lx, 0.34, lz), Vec3::new(0.13, 0.56, 0.13), coat);
        mb.add_box(Vec3::new(lx, 0.06, lz), Vec3::new(0.15, 0.12, 0.15), hoof);
    }

    // Body + chest fluff + stubby tail
    mb.add_box(Vec3::new(0.0, 0.76, 0.0), Vec3::new(0.98, 0.44, 0.46), coat);
    mb.add_icosphere(Vec3::new(0.36, 0.78, 0.0), 0.24, 0, belly);
    mb.add_icosphere(Vec3::new(-0.54, 0.92, 0.0), 0.11, 0, belly);

    // Festive crimson harness + jingle bells
    mb.add_box(Vec3::new(0.18, 0.77, 0.0), Vec3::new(0.16, 0.48, 0.50), harness);
    for &z in &[-0.26_f32, 0.26] {
        mb.add_icosphere(Vec3::new(0.20, 0.76, z), 0.07, 0, gold);
    }

    // Proud neck + head + snout
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.46, 1.06, 0.0)) * Mat4::from_rotation_z(-0.28),
        Vec3::new(0.26, 0.52, 0.26),
        coat,
    );
    mb.add_box(Vec3::new(0.64, 1.32, 0.0), Vec3::new(0.44, 0.28, 0.28), coat);
    // Ears
    for &z in &[-0.17_f32, 0.17] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.50, 1.46, z)) * Mat4::from_rotation_z(0.45),
            Vec3::new(0.10, 0.18, 0.07),
            coat,
        );
        // Eyes
        mb.add_icosphere(Vec3::new(0.70, 1.37, z * 0.85), 0.042, 0, eye);
    }

    // Nose (dark for Dasher; bright crimson for Rudolph!)
    let nose_col = if is_rudolph { [1.0, 0.18, 0.20] } else { [0.16, 0.12, 0.12] };
    mb.add_icosphere(Vec3::new(0.89, 1.31, 0.0), if is_rudolph { 0.088 } else { 0.068 }, 0, nose_col);

    // Branching antlers
    for &z in &[-0.12_f32, 0.12] {
        let sgn = z.signum();
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.54, 1.62, z * 1.35))
                * Mat4::from_rotation_x(sgn * 0.34)
                * Mat4::from_rotation_z(0.18),
            Vec3::new(0.06, 0.42, 0.06),
            antler,
        );
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(0.62, 1.72, z * 2.1))
                * Mat4::from_rotation_x(sgn * 0.55)
                * Mat4::from_rotation_z(-0.42),
            Vec3::new(0.05, 0.24, 0.05),
            antler,
        );
    }

    mb.build()
}

/// Glowing Rudolph nose overlay mesh.
pub fn build_rudolph_nose() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::new(0.89, 1.31, 0.0), 0.105, 1, [1.0, 0.22, 0.24]);
    mb.build()
}

/// Candy-cane striped workshop crane overhead jib beam (centered at crane_anchor.y).
pub fn build_crane_jib() -> MeshData {
    let mut mb = MeshBuilder::new();
    let red = [0.88, 0.16, 0.22];
    let white = [0.97, 0.98, 1.0];
    let gold = [0.96, 0.78, 0.28];
    let steel = [0.22, 0.30, 0.42];

    // Horizontal candy-cane jib beam spanning x in [-8.2, +6.5]
    let segs = 18;
    let seg_w = 14.7 / segs as f32;
    for i in 0..segs {
        let x = -8.2 + (i as f32 + 0.5) * seg_w;
        let col = if i % 2 == 0 { red } else { white };
        mb.add_box(Vec3::new(x, 0.26, 0.0), Vec3::new(seg_w, 0.30, 0.32), col);
    }
    // Sliding gold collar hugging the candy-cane mast at x = -7.8
    mb.add_box(Vec3::new(-7.8, 0.26, 0.0), Vec3::new(0.76, 0.44, 0.76), gold);
    mb.add_box(Vec3::new(-7.8, -1.48, 0.0), Vec3::new(0.68, 0.24, 0.68), gold);
    // Steel track rail underneath for pulley trolley
    mb.add_box(Vec3::new(-0.85, 0.06, 0.0), Vec3::new(14.5, 0.10, 0.20), steel);
    // Decorative gold cap on the right tip of the crane arm
    mb.add_icosphere(Vec3::new(6.6, 0.26, 0.0), 0.24, 0, gold);
    // Diagonal truss brace joining flush from mast collar (-7.8, -1.48) to jib underside (-5.55, 0.06)
    let dx = -5.55 - (-7.8_f32);
    let dy = 0.06 - (-1.48_f32);
    let len = dx.hypot(dy);
    let ang = dy.atan2(dx);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(-7.8 + dx * 0.5, -1.48 + dy * 0.5, 0.0))
            * Mat4::from_rotation_z(ang),
        Vec3::new(len + 0.08, 0.16, 0.16),
        gold,
    );

    mb.build()
}

/// Tall vertical candy-cane crane mast standing on the left side (`x = -7.8`).
pub fn build_crane_mast() -> MeshData {
    let mut mb = MeshBuilder::new();
    let red = [0.86, 0.16, 0.22];
    let white = [0.96, 0.97, 1.0];
    let gold = [0.95, 0.76, 0.26];

    // 55m tall striped mast so it reaches past the Aurora Borealis!
    let segs = 44;
    let seg_h = 1.25;
    for i in 0..segs {
        let y = (i as f32 + 0.5) * seg_h;
        let col = if i % 2 == 0 { white } else { red };
        mb.add_box(Vec3::new(0.0, y, 0.0), Vec3::new(0.54, seg_h, 0.54), col);
    }
    // Concrete/gold base pedestal
    mb.add_box(Vec3::new(0.0, 0.35, 0.0), Vec3::new(1.45, 0.70, 1.45), [0.34, 0.38, 0.46]);
    mb.add_box(Vec3::new(0.0, 0.76, 0.0), Vec3::new(1.15, 0.14, 1.15), gold);
    mb.build()
}

/// Golden crane pulley trolley riding along the overhead jib.
pub fn build_crane_trolley() -> MeshData {
    let mut mb = MeshBuilder::new();
    let gold = [0.97, 0.80, 0.30];
    let dark = [0.18, 0.24, 0.34];
    mb.add_box(Vec3::new(0.0, 0.04, 0.0), Vec3::new(0.76, 0.26, 0.44), dark);
    mb.add_box(Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.36, 0.14, 0.34), gold);
    mb.add_icosphere(Vec3::new(0.0, -0.18, 0.0), 0.12, 0, gold);
    mb.build()
}

/// Unit-length cylinder along +Y (scaled dynamically to draw ropes and reins).
pub fn build_unit_rope() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_cylinder(Vec3::ZERO, 0.045, 0.045, 1.0, 6, [0.95, 0.82, 0.44]);
    mb.build()
}

/// Festive golden crane claw/hook at the bottom of the pendulum rope.
pub fn build_hook() -> MeshData {
    let mut mb = MeshBuilder::new();
    let gold = [0.98, 0.82, 0.30];
    let red = [0.88, 0.16, 0.22];
    mb.add_box(Vec3::new(0.0, 0.14, 0.0), Vec3::new(0.42, 0.16, 0.34), red);
    mb.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.22, 0.18, 0.22), gold);
    // Clamping prongs hugging cargo top
    for &s in &[-1.0_f32, 1.0] {
        mb.add_box_transformed(
            Mat4::from_translation(Vec3::new(s * 0.20, -0.06, 0.0)) * Mat4::from_rotation_z(-s * 0.45),
            Vec3::new(0.24, 0.09, 0.16),
            gold,
        );
    }
    mb.build()
}

/// Build any of the 7 holiday cargo meshes centered at `(0, 0, 0)` matching `CargoKind::spec()`.
pub fn build_cargo_mesh(kind: CargoKind, style: u8) -> MeshData {
    let spec = kind.spec();
    let (w, h, d) = (spec.width, spec.height, spec.depth);
    let mut mb = MeshBuilder::new();

    match kind {
        CargoKind::GiftBox => {
            let (wrap, ribbon) = GIFT_PALETTES[(style as usize) % GIFT_PALETTES.len()];
            // Main gift box
            mb.add_box(Vec3::ZERO, Vec3::new(w, h, d), wrap);
            // Slightly wider lid rim
            mb.add_box(
                Vec3::new(0.0, h * 0.38, 0.0),
                Vec3::new(w + 0.06, h * 0.22, d + 0.06),
                wrap,
            );
            // Crossing satin ribbons
            mb.add_box(Vec3::ZERO, Vec3::new(0.22, h + 0.04, d + 0.08), ribbon);
            mb.add_box(Vec3::ZERO, Vec3::new(w + 0.08, h + 0.04, 0.22), ribbon);
            // Sculpted top bow loops
            for &ang in &[-0.45_f32, 0.45] {
                mb.add_box_transformed(
                    Mat4::from_translation(Vec3::new(ang * 0.38, h * 0.5 + 0.10, 0.0))
                        * Mat4::from_rotation_z(-ang),
                    Vec3::new(0.32, 0.16, 0.22),
                    ribbon,
                );
            }
            mb.add_icosphere(Vec3::new(0.0, h * 0.5 + 0.08, 0.0), 0.10, 0, ribbon);
        }

        CargoKind::LongParcel => {
            let (wrap, ribbon) = GIFT_PALETTES[((style as usize) + 1) % GIFT_PALETTES.len()];
            mb.add_box(Vec3::ZERO, Vec3::new(w, h, d), wrap);
            // Twin vertical ribbon bands + lengthwise stripe
            for &rx in &[-w * 0.28, w * 0.28] {
                mb.add_box(Vec3::new(rx, 0.0, 0.0), Vec3::new(0.20, h + 0.04, d + 0.06), ribbon);
                mb.add_icosphere(Vec3::new(rx, h * 0.5 + 0.08, 0.0), 0.10, 0, ribbon);
            }
            mb.add_box(Vec3::ZERO, Vec3::new(w + 0.05, h + 0.03, 0.18), ribbon);
            // Brass corner guards for sturdy "bridge" feel
            let brass = [0.95, 0.80, 0.34];
            for &sx in &[-1.0_f32, 1.0] {
                mb.add_box(Vec3::new(sx * (w * 0.5 - 0.05), 0.0, 0.0), Vec3::new(0.12, h + 0.02, d + 0.02), brass);
            }
        }

        CargoKind::Fruitcake => {
            // Heavy brass tray + dense spiced fruitcake brick + glistening candied jewels!
            let brass = [0.88, 0.72, 0.30];
            let cake = [0.36, 0.20, 0.11];
            let icing = [0.96, 0.94, 0.88];
            let cherry = [0.96, 0.14, 0.22];
            let citron = [0.22, 0.84, 0.36];
            let amber = [0.98, 0.68, 0.16];

            // Heavy riveted metal platter
            mb.add_box(Vec3::new(0.0, -h * 0.42, 0.0), Vec3::new(w + 0.08, h * 0.16, d + 0.08), brass);
            // Dense dark fruitcake body
            mb.add_box(Vec3::new(0.0, 0.02, 0.0), Vec3::new(w * 0.94, h * 0.78, d * 0.92), cake);
            // Thick white glaze top cap
            mb.add_box(Vec3::new(0.0, h * 0.38, 0.0), Vec3::new(w * 0.90, h * 0.18, d * 0.88), icing);
            // Studded candied fruits on top and front face
            let gems = [
                (Vec3::new(-0.34, h * 0.48, 0.18), cherry),
                (Vec3::new(0.0, h * 0.50, -0.10), citron),
                (Vec3::new(0.32, h * 0.48, 0.16), cherry),
                (Vec3::new(-0.18, h * 0.48, -0.22), amber),
                (Vec3::new(0.20, h * 0.48, -0.22), citron),
                (Vec3::new(-0.32, 0.04, d * 0.47), cherry),
                (Vec3::new(0.05, -0.05, d * 0.47), amber),
                (Vec3::new(0.34, 0.06, d * 0.47), citron),
            ];
            for (pos, col) in gems {
                mb.add_icosphere(pos, 0.095, 0, col);
            }
            // Heavy iron "3X" weight band
            mb.add_box(Vec3::new(0.0, -0.06, 0.0), Vec3::new(w + 0.02, 0.12, d + 0.02), [0.24, 0.24, 0.28]);
        }

        CargoKind::Snowman => {
            let snow = [0.94, 0.97, 1.0];
            let coal = [0.10, 0.11, 0.14];
            let carrot = [0.98, 0.48, 0.12];
            let scarf = [0.88, 0.16, 0.22];
            let hat = [0.14, 0.15, 0.20];
            let hat_band = [0.18, 0.72, 0.40];
            let wood = [0.44, 0.26, 0.14];

            // Flat snowbase coaster so he sits cleanly on stacked gifts
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5, 0.0), w * 0.48, w * 0.44, 0.12, 10, [0.82, 0.90, 0.98]);
            // Bottom snowball
            mb.add_icosphere(Vec3::new(0.0, -h * 0.5 + 0.40, 0.0), 0.40, 1, snow);
            // Middle snowball
            mb.add_icosphere(Vec3::new(0.0, -h * 0.5 + 0.86, 0.0), 0.30, 1, snow);
            // Scarf
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5 + 1.06, 0.0), 0.27, 0.25, 0.10, 10, scarf);
            mb.add_box_transformed(
                Mat4::from_translation(Vec3::new(0.24, -h * 0.5 + 0.98, 0.16)) * Mat4::from_rotation_z(-0.45),
                Vec3::new(0.11, 0.30, 0.09),
                scarf,
            );
            // Head
            mb.add_icosphere(Vec3::new(0.0, -h * 0.5 + 1.24, 0.0), 0.22, 1, snow);
            // Carrot nose pointing forward (+Z)
            mb.add_cylinder_transformed(
                Mat4::from_translation(Vec3::new(0.0, -h * 0.5 + 1.24, 0.20)) * Mat4::from_rotation_x(FRAC_PI_2),
                0.055,
                0.005,
                0.24,
                6,
                carrot,
            );
            // Coal eyes & buttons
            mb.add_icosphere(Vec3::new(-0.08, -h * 0.5 + 1.30, 0.18), 0.032, 0, coal);
            mb.add_icosphere(Vec3::new(0.08, -h * 0.5 + 1.30, 0.18), 0.032, 0, coal);
            mb.add_icosphere(Vec3::new(0.0, -h * 0.5 + 0.92, 0.28), 0.04, 0, coal);
            mb.add_icosphere(Vec3::new(0.0, -h * 0.5 + 0.78, 0.29), 0.04, 0, coal);
            // Cheerful stick arms
            for &s in &[-1.0_f32, 1.0] {
                mb.add_box_transformed(
                    Mat4::from_translation(Vec3::new(s * 0.38, -h * 0.5 + 0.94, 0.0)) * Mat4::from_rotation_z(s * 0.55),
                    Vec3::new(0.40, 0.05, 0.05),
                    wood,
                );
            }
            // Top hat (flat top at +h*0.5 so another gift can stack right on his hat!)
            mb.add_cylinder(Vec3::new(0.0, h * 0.5 - 0.14, 0.0), 0.28, 0.28, 0.05, 10, hat);
            mb.add_cylinder(Vec3::new(0.0, h * 0.5 - 0.10, 0.0), 0.20, 0.22, 0.10, 10, hat_band);
            mb.add_cylinder(Vec3::new(0.0, h * 0.5 - 0.06, 0.0), 0.20, 0.21, 0.06, 10, hat);
        }

        CargoKind::PineTree => {
            let pot = [0.74, 0.30, 0.20];
            let pot_rim = [0.86, 0.38, 0.24];
            let trunk = [0.38, 0.22, 0.12];
            let pine_lo = [0.10, 0.44, 0.26];
            let pine_mid = [0.14, 0.54, 0.32];
            let pine_hi = [0.18, 0.62, 0.36];
            let gold = [1.0, 0.86, 0.26];
            let baubles = [[0.96, 0.20, 0.26], [1.0, 0.84, 0.24], [0.34, 0.84, 1.0]];

            // Terracotta pot base
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5, 0.0), 0.34, 0.44, 0.34, 8, pot);
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5 + 0.30, 0.0), 0.47, 0.47, 0.08, 8, pot_rim);
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5 + 0.34, 0.0), 0.12, 0.10, 0.22, 6, trunk);

            // Three lush spruce tiers
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5 + 0.46, 0.0), 0.64, 0.20, 0.48, 7, pine_lo);
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5 + 0.82, 0.0), 0.52, 0.14, 0.44, 7, pine_mid);
            mb.add_cylinder(Vec3::new(0.0, -h * 0.5 + 1.14, 0.0), 0.38, 0.05, 0.40, 7, pine_hi);

            // Colorful baubles
            for i in 0..6 {
                let a = (i as f32 / 6.0) * TAU + 0.3;
                let r = if i % 2 == 0 { 0.52 } else { 0.38 };
                let y = if i % 2 == 0 { -h * 0.5 + 0.60 } else { -h * 0.5 + 0.96 };
                mb.add_icosphere(Vec3::new(a.cos() * r, y, a.sin() * r), 0.075, 0, baubles[i % 3]);
            }

            // Golden star topper
            mb.add_icosphere(Vec3::new(0.0, h * 0.5 - 0.08, 0.0), 0.15, 0, gold);
        }

        CargoKind::GingerbreadHouse => {
            let cookie = [0.68, 0.40, 0.20];
            let cookie_dark = [0.54, 0.30, 0.14];
            let icing = [0.97, 0.97, 0.99];
            let window_glow = [1.0, 0.88, 0.46];
            let candy_red = [0.92, 0.18, 0.24];
            let candy_green = [0.22, 0.80, 0.44];

            // Cookie walls
            mb.add_box(Vec3::new(0.0, -h * 0.12, 0.0), Vec3::new(w * 0.90, h * 0.72, d * 0.88), cookie);
            // Icing snow foundation
            mb.add_box(Vec3::new(0.0, -h * 0.46, 0.0), Vec3::new(w, h * 0.08, d), icing);
            // Pitched snowy roof (flat-topped enough for clean stacking!)
            mb.add_box(Vec3::new(0.0, h * 0.34, 0.0), Vec3::new(w * 0.98, h * 0.26, d * 0.96), icing);
            mb.add_box(Vec3::new(0.0, h * 0.45, 0.0), Vec3::new(w * 0.82, h * 0.10, d * 0.82), cookie_dark);
            // Gumdrop studs along roof ridge
            for i in 0..4 {
                let gx = -w * 0.30 + i as f32 * (w * 0.20);
                let col = if i % 2 == 0 { candy_red } else { candy_green };
                mb.add_icosphere(Vec3::new(gx, h * 0.48, d * 0.38), 0.08, 0, col);
            }
            // Front door & glowing cozy windows
            mb.add_box(Vec3::new(0.0, -h * 0.20, d * 0.45), Vec3::new(0.32, 0.44, 0.06), cookie_dark);
            mb.add_icosphere(Vec3::new(0.0, 0.02, d * 0.48), 0.07, 0, candy_red);
            for &wx in &[-0.48_f32, 0.48] {
                mb.add_box(Vec3::new(wx, -h * 0.08, d * 0.45), Vec3::new(0.28, 0.28, 0.06), icing);
                mb.add_box(Vec3::new(wx, -h * 0.08, d * 0.47), Vec3::new(0.20, 0.20, 0.04), window_glow);
            }
            // Candy-cane corner pillars
            for &cx in &[-w * 0.44, w * 0.44] {
                mb.add_cylinder(Vec3::new(cx, -h * 0.44, d * 0.42), 0.07, 0.07, h * 0.72, 6, candy_red);
            }
        }

        CargoKind::OrnamentCrate => {
            // Slotted gold showcase frame cradling a glistening festive snowglobe / giant bauble!
            let gold = [0.98, 0.82, 0.28];
            let frame = [0.76, 0.56, 0.22];
            let globe_ice = [0.58, 0.88, 1.0];
            let mini_tree = [0.16, 0.64, 0.36];
            let ruby = [0.94, 0.16, 0.26];

            // Top and bottom golden plates
            mb.add_box(Vec3::new(0.0, -h * 0.45, 0.0), Vec3::new(w, h * 0.10, d), frame);
            mb.add_box(Vec3::new(0.0, h * 0.45, 0.0), Vec3::new(w, h * 0.10, d), gold);
            // 4 corner golden pillars
            for &sx in &[-1.0_f32, 1.0] {
                for &sz in &[-1.0_f32, 1.0] {
                    mb.add_box(
                        Vec3::new(sx * (w * 0.44), 0.0, sz * (d * 0.44)),
                        Vec3::new(0.11, h * 0.90, 0.11),
                        gold,
                    );
                }
            }
            // Glossy ruby-and-ice faceted giant bauble inside
            mb.add_icosphere_colored(Vec3::ZERO, w * 0.38, 1, |dir| {
                if dir.y.abs() < 0.25 {
                    gold
                } else if dir.y > 0.0 {
                    ruby
                } else {
                    globe_ice
                }
            });
            // Mini ornament crown + tiny pine inside accent
            mb.add_cylinder(Vec3::new(0.0, -0.18, 0.0), 0.14, 0.04, 0.24, 5, mini_tree);
        }
    }

    mb.build()
}

/// Snowy courtyard ground, workshop cabin, pine trees, candy-cane lampposts, and alpine mountains.
pub fn build_world() -> MeshData {
    let mut mb = MeshBuilder::new();
    let snow = [0.90, 0.94, 0.99];
    let snow_bright = [0.95, 0.98, 1.0];
    let snow_track = [0.80, 0.87, 0.96];
    let wood = [0.46, 0.28, 0.16];
    let wood_dark = [0.34, 0.20, 0.12];
    let roof_red = [0.76, 0.18, 0.22];
    let brick = [0.64, 0.26, 0.22];
    let pine = [0.12, 0.40, 0.25];
    let pine_hi = [0.16, 0.50, 0.30];
    let candy_red = [0.88, 0.16, 0.22];
    let gold = [0.96, 0.78, 0.28];

    // Broad snowy ground blanket
    mb.add_box(Vec3::new(0.0, -0.45, -4.0), Vec3::new(110.0, 0.90, 56.0), snow);
    // Subtle compacted sleigh runway track
    mb.add_box(Vec3::new(4.0, 0.008, 0.0), Vec3::new(36.0, 0.016, 2.5), snow_track);

    // Gentle snowbanks along foreground/background edges
    for &(x, z, r) in &[
        (-11.0_f32, -5.0_f32, 3.2_f32),
        (12.5, -5.5, 3.6),
        (-16.0, -9.0, 4.4),
        (18.0, -10.0, 4.8),
        (0.0, -13.0, 5.2),
    ] {
        mb.add_cylinder(Vec3::new(x, -0.2, z), r, r * 0.4, 1.15, 8, snow_bright);
    }

    // Santa's Cozy Workshop Cabin (background left, z = -9.5)
    let wx = -8.5_f32;
    let wz = -9.5_f32;
    mb.add_box(Vec3::new(wx, 2.0, wz), Vec3::new(7.4, 4.0, 4.8), wood);
    // Corner log trim
    for &dx in &[-3.7_f32, 3.7] {
        mb.add_box(Vec3::new(wx + dx, 2.0, wz + 2.4), Vec3::new(0.32, 4.1, 0.32), wood_dark);
    }
    // Pitched snowy roof
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(wx, 4.95, wz + 1.4)) * Mat4::from_rotation_x(0.48),
        Vec3::new(8.4, 0.34, 3.6),
        roof_red,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(wx, 5.12, wz + 1.4)) * Mat4::from_rotation_x(0.48),
        Vec3::new(8.2, 0.22, 3.5),
        snow_bright,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(wx, 4.95, wz - 1.4)) * Mat4::from_rotation_x(-0.48),
        Vec3::new(8.4, 0.34, 3.6),
        roof_red,
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(wx, 5.12, wz - 1.4)) * Mat4::from_rotation_x(-0.48),
        Vec3::new(8.2, 0.22, 3.5),
        snow_bright,
    );
    // Brick chimney
    mb.add_box(Vec3::new(wx + 2.2, 5.8, wz - 0.3), Vec3::new(1.05, 2.4, 1.05), brick);
    mb.add_box(Vec3::new(wx + 2.2, 7.0, wz - 0.3), Vec3::new(1.25, 0.24, 1.25), snow_bright);

    // Candy-cane courtyard lampposts
    for &(lx, lz) in &[(-4.4_f32, -4.6_f32), (8.6, -4.6)] {
        for s in 0..5 {
            let col = if s % 2 == 0 { candy_red } else { snow_bright };
            mb.add_cylinder(Vec3::new(lx, s as f32 * 0.72, lz), 0.11, 0.11, 0.72, 6, col);
        }
        mb.add_box(Vec3::new(lx, 3.68, lz), Vec3::new(0.44, 0.12, 0.44), gold);
        mb.add_cylinder(Vec3::new(lx, 4.10, lz), 0.32, 0.05, 0.28, 6, gold);
    }

    // Snow-dusted pine forest framing the courtyard
    let trees: [(f32, f32, f32); 12] = [
        (-14.5, -6.5, 1.35),
        (-12.2, -12.0, 1.65),
        (-3.2, -10.5, 1.20),
        (2.4, -11.5, 1.50),
        (6.4, -9.2, 1.25),
        (11.4, -7.8, 1.45),
        (14.8, -11.2, 1.75),
        (18.2, -7.0, 1.30),
        (-18.0, -11.0, 1.85),
        (-1.0, -15.0, 1.90),
        (9.2, -14.5, 1.80),
        (22.0, -13.0, 1.95),
    ];
    for (tx, tz, sc) in trees {
        mb.add_cylinder(Vec3::new(tx, 0.0, tz), 0.24 * sc, 0.18 * sc, 0.9 * sc, 6, wood_dark);
        mb.add_cylinder(Vec3::new(tx, 0.75 * sc, tz), 1.45 * sc, 0.35 * sc, 1.9 * sc, 7, pine);
        mb.add_cylinder(Vec3::new(tx, 2.25 * sc, tz), 1.12 * sc, 0.22 * sc, 1.65 * sc, 7, pine_hi);
        mb.add_cylinder(Vec3::new(tx, 3.55 * sc, tz), 0.78 * sc, 0.06 * sc, 1.35 * sc, 7, snow_bright);
    }

    // Distant jagged alpine mountains (z = -28)
    let peaks: [(f32, f32, f32, f32); 7] = [
        (-34.0, -29.0, 14.0, 16.5),
        (-19.0, -27.0, 12.0, 14.0),
        (-5.0, -31.0, 15.0, 18.5),
        (10.0, -28.0, 13.0, 15.5),
        (24.0, -30.0, 15.0, 19.0),
        (38.0, -28.0, 13.5, 15.0),
        (-46.0, -30.0, 14.0, 15.0),
    ];
    for (px, pz, rad, height) in peaks {
        mb.add_cylinder(Vec3::new(px, -0.5, pz), rad, rad * 0.28, height * 0.68, 6, [0.16, 0.24, 0.40]);
        mb.add_cylinder(
            Vec3::new(px, height * 0.68 - 0.5, pz),
            rad * 0.28,
            0.08,
            height * 0.34,
            6,
            [0.74, 0.84, 0.96],
        );
    }

    mb.build()
}

/// Emissive warm windows & lamppost globes for the courtyard.
pub fn build_world_glow() -> MeshData {
    let mut mb = MeshBuilder::new();
    let warm = [1.0, 0.86, 0.46];
    let wx = -8.5_f32;
    let wz = -9.5_f32;
    for &dx in &[-2.1_f32, 0.0, 2.1] {
        mb.add_box(Vec3::new(wx + dx, 2.15, wz + 2.42), Vec3::new(1.15, 1.15, 0.08), warm);
    }
    for &(lx, lz) in &[(-4.4_f32, -4.6_f32), (8.6, -4.6)] {
        mb.add_icosphere(Vec3::new(lx, 3.92, lz), 0.22, 0, warm);
    }
    mb.build()
}

/// Fluffy low-poly clouds floating around the Cloud Deck altitude (`y = 14..27`).
pub fn build_clouds() -> MeshData {
    let mut mb = MeshBuilder::new();
    let cloud = [0.92, 0.95, 1.0];
    let mut rng = Rng::new(2026_551);
    for i in 0..16 {
        let cx = -28.0 + (i as f32) * 3.8 + rng.range_f32(-1.0, 1.0);
        let cy = 14.5 + rng.range_f32(0.0, 12.5);
        let cz = rng.range_f32(-16.0, -9.0);
        let s = rng.range_f32(1.1, 2.2);
        mb.add_icosphere(Vec3::new(cx, cy, cz), 1.15 * s, 1, cloud);
        mb.add_icosphere(Vec3::new(cx - 1.0 * s, cy - 0.15 * s, cz + 0.1), 0.82 * s, 1, cloud);
        mb.add_icosphere(Vec3::new(cx + 1.05 * s, cy - 0.18 * s, cz - 0.1), 0.88 * s, 1, cloud);
    }
    mb.build()
}

/// Shimmering wavy Aurora Borealis curtain ribbon for the high-altitude sky (`y = 22..44`).
pub fn build_aurora() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 28;
    let width = 56.0_f32;
    let base_y = 25.0_f32;
    let height = 14.5_f32;
    let z_base = -21.0_f32;

    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let x = -width * 0.5 + u * width;
        let z = z_base + (u * TAU * 1.5).sin() * 3.2;
        let y_off = (u * PI * 3.0).cos() * 1.8;
        pts.push((x, base_y + y_off, z, u));
    }

    for i in 0..segs {
        let (x0, y0, z0, u0) = pts[i];
        let (x1, y1, z1, _) = pts[i + 1];
        let col = if u0 < 0.35 {
            [0.24, 0.98, 0.72]
        } else if u0 < 0.7 {
            [0.30, 0.84, 1.0]
        } else {
            [0.64, 0.44, 1.0]
        };
        mb.push_quad(
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1 + height, z1),
            Vec3::new(x0, y0 + height, z0),
            col,
        );
    }
    mb.build()
}

/// Twinkling stars & radiant North Star high overhead.
pub fn build_starfield() -> MeshData {
    let mut mb = MeshBuilder::new();
    let mut rng = Rng::new(2026_999);
    for _ in 0..95 {
        let x = rng.range_f32(-42.0, 42.0);
        let y = rng.range_f32(8.0, 52.0);
        let z = rng.range_f32(-34.0, -24.0);
        let r = rng.range_f32(0.08, 0.22);
        let tint = if rng.next_f32() < 0.3 {
            [1.0, 0.94, 0.66]
        } else {
            [0.86, 0.94, 1.0]
        };
        mb.add_icosphere(Vec3::new(x, y, z), r, 0, tint);
    }
    // Radiant North Star at summit height!
    let ns = Vec3::new(0.0, 38.0, -20.0);
    mb.add_icosphere(ns, 0.85, 1, [1.0, 0.96, 0.68]);
    mb.add_box(ns, Vec3::new(3.8, 0.28, 0.28), [1.0, 0.94, 0.62]);
    mb.add_box(ns, Vec3::new(0.28, 3.8, 0.28), [1.0, 0.94, 0.62]);
    mb.build()
}

/// Translucent landing halo ring drawn flat on top of the current target block.
pub fn build_target_ring() -> MeshData {
    let mut mb = MeshBuilder::new();
    let segs = 16;
    let r_in = 0.42_f32;
    let r_out = 0.50_f32;
    let white = [1.0, 1.0, 1.0];
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        mb.push_quad(
            Vec3::new(c0 * r_in, 0.0, s0 * r_in),
            Vec3::new(c0 * r_out, 0.0, s0 * r_out),
            Vec3::new(c1 * r_out, 0.0, s1 * r_out),
            Vec3::new(c1 * r_in, 0.0, s1 * r_in),
            white,
        );
    }
    mb.build()
}

/// Small faceted orb used for drop guide trajectory dots.
pub fn build_drop_dot() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.11, 0, [1.0, 1.0, 1.0]);
    mb.build()
}

/// Tiny festive spark/confetti diamond.
pub fn build_spark() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_icosphere(Vec3::ZERO, 0.14, 0, [1.0, 1.0, 1.0]);
    mb.build()
}

/// Crisp snowflake diamond.
pub fn build_snowflake() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box_transformed(
        Mat4::from_rotation_z(PI * 0.25),
        Vec3::new(0.11, 0.11, 0.05),
        [1.0, 1.0, 1.0],
    );
    mb.build()
}

/// Helper to build a unit 3D wind arrow indicator for in-world gust telegraphing.
pub fn build_wind_ribbon() -> MeshData {
    let mut mb = MeshBuilder::new();
    mb.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.6, 0.07, 0.05), [0.82, 0.96, 1.0]);
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.76, 0.09, 0.0)) * Mat4::from_rotation_z(-0.55),
        Vec3::new(0.32, 0.07, 0.05),
        [0.82, 0.96, 1.0],
    );
    mb.add_box_transformed(
        Mat4::from_translation(Vec3::new(0.76, -0.09, 0.0)) * Mat4::from_rotation_z(0.55),
        Vec3::new(0.32, 0.07, 0.05),
        [0.82, 0.96, 1.0],
    );
    mb.build()
}

/// Helper to build a rotation + scale + translation matrix for a cargo item in our lean convention
/// (`angle > 0` leans right / `+X`, which is `-angle` around +Z).
pub fn cargo_transform(pos: Vec3, lean_angle: f32, squish: f32) -> Mat4 {
    let sy = (1.0 + squish * 0.35).clamp(0.72, 1.24);
    let sxz = 1.0 / sy.sqrt();
    Mat4::from_scale_rotation_translation(
        Vec3::new(sxz, sy, sxz),
        Quat::from_rotation_z(-lean_angle),
        pos,
    )
}
