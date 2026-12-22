use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
}

impl MeshData {
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct MeshBuilder {
    vertices: Vec<Vertex>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self {
            vertices: Vec::new(),
        }
    }

    pub fn build(self) -> MeshData {
        MeshData {
            vertices: self.vertices,
        }
    }

    /// Push a counter-clockwise triangle with an automatic flat-shaded face normal.
    pub fn push_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 3]) {
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let n = normal.to_array();
        self.vertices.push(Vertex {
            pos: a.to_array(),
            normal: n,
            color,
        });
        self.vertices.push(Vertex {
            pos: b.to_array(),
            normal: n,
            color,
        });
        self.vertices.push(Vertex {
            pos: c.to_array(),
            normal: n,
            color,
        });
    }

    /// Push a counter-clockwise quad (a, b, c, d) as two flat-shaded triangles.
    pub fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: [f32; 3]) {
        self.push_triangle(a, b, c, color);
        self.push_triangle(a, c, d, color);
    }

    /// Add an axis-aligned box centered at `center` with full dimensions `size`.
    pub fn add_box(&mut self, center: Vec3, size: Vec3, color: [f32; 3]) {
        self.add_box_transformed(Mat4::from_translation(center), size, color);
    }

    /// Add a box transformed by `transform`, centered at local origin with dimensions `size`.
    pub fn add_box_transformed(&mut self, transform: Mat4, size: Vec3, color: [f32; 3]) {
        let h = size * 0.5;
        let corners = [
            Vec3::new(-h.x, -h.y, -h.z), // 0
            Vec3::new(h.x, -h.y, -h.z),  // 1
            Vec3::new(h.x, h.y, -h.z),   // 2
            Vec3::new(-h.x, h.y, -h.z),  // 3
            Vec3::new(-h.x, -h.y, h.z),  // 4
            Vec3::new(h.x, -h.y, h.z),   // 5
            Vec3::new(h.x, h.y, h.z),    // 6
            Vec3::new(-h.x, h.y, h.z),   // 7
        ]
        .map(|p| transform.transform_point3(p));

        // Outward-facing CCW quads
        let faces = [
            (4, 5, 6, 7), // +Z
            (1, 0, 3, 2), // -Z
            (5, 1, 2, 6), // +X
            (0, 4, 7, 3), // -X
            (7, 6, 2, 3), // +Y
            (0, 1, 5, 4), // -Y
        ];

        for (i0, i1, i2, i3) in faces {
            self.push_quad(corners[i0], corners[i1], corners[i2], corners[i3], color);
        }
    }

    /// Add a vertical cylinder or frustum/cone starting at `base_center` extending +Y by `height`.
    pub fn add_cylinder(
        &mut self,
        base_center: Vec3,
        radius_bottom: f32,
        radius_top: f32,
        height: f32,
        segments: u32,
        color: [f32; 3],
    ) {
        self.add_cylinder_transformed(
            Mat4::from_translation(base_center),
            radius_bottom,
            radius_top,
            height,
            segments,
            color,
        );
    }

    /// Add a transformed cylinder/cone along local +Y from y=0 to y=height.
    pub fn add_cylinder_transformed(
        &mut self,
        transform: Mat4,
        radius_bottom: f32,
        radius_top: f32,
        height: f32,
        segments: u32,
        color: [f32; 3],
    ) {
        let segs = segments.max(3);
        let bottom_center = transform.transform_point3(Vec3::ZERO);
        let top_center = transform.transform_point3(Vec3::new(0.0, height, 0.0));

        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();

            // Using (cos, sin) in XZ gives clockwise around +Y, so swap order for outward CCW
            let b0 = transform.transform_point3(Vec3::new(c0 * radius_bottom, 0.0, s0 * radius_bottom));
            let b1 = transform.transform_point3(Vec3::new(c1 * radius_bottom, 0.0, s1 * radius_bottom));
            let t0 = transform.transform_point3(Vec3::new(c0 * radius_top, height, s0 * radius_top));
            let t1 = transform.transform_point3(Vec3::new(c1 * radius_top, height, s1 * radius_top));

            if radius_top <= 1e-5 {
                // Cone side
                self.push_triangle(b1, b0, top_center, color);
            } else if radius_bottom <= 1e-5 {
                // Inverted cone
                self.push_triangle(bottom_center, t0, t1, color);
            } else {
                self.push_quad(b1, b0, t0, t1, color);
            }

            if radius_bottom > 1e-5 {
                self.push_triangle(bottom_center, b0, b1, color);
            }
            if radius_top > 1e-5 {
                self.push_triangle(top_center, t1, t0, color);
            }
        }
    }

    /// Add a faceted low-poly icosphere (subdivisions 0 = 20 tris, 1 = 80 tris, 2 = 320 tris).
    pub fn add_icosphere(
        &mut self,
        center: Vec3,
        radius: f32,
        subdivisions: u32,
        color: [f32; 3],
    ) {
        self.add_icosphere_colored(center, radius, subdivisions, |_| color);
    }

    /// Add a faceted low-poly icosphere with a per-triangle color function (based on face centroid direction).
    pub fn add_icosphere_colored<F>(
        &mut self,
        center: Vec3,
        radius: f32,
        subdivisions: u32,
        mut color_fn: F,
    ) where
        F: FnMut(Vec3) -> [f32; 3],
    {
        let phi = (1.0 + 5.0_f32.sqrt()) * 0.5;
        let base_verts: [Vec3; 12] = [
            Vec3::new(-1.0, phi, 0.0),
            Vec3::new(1.0, phi, 0.0),
            Vec3::new(-1.0, -phi, 0.0),
            Vec3::new(1.0, -phi, 0.0),
            Vec3::new(0.0, -1.0, phi),
            Vec3::new(0.0, 1.0, phi),
            Vec3::new(0.0, -1.0, -phi),
            Vec3::new(0.0, 1.0, -phi),
            Vec3::new(phi, 0.0, -1.0),
            Vec3::new(phi, 0.0, 1.0),
            Vec3::new(-phi, 0.0, -1.0),
            Vec3::new(-phi, 0.0, 1.0),
        ]
        .map(Vec3::normalize);

        let base_faces: [(usize, usize, usize); 20] = [
            (0, 11, 5),
            (0, 5, 1),
            (0, 1, 7),
            (0, 7, 10),
            (0, 10, 11),
            (1, 5, 9),
            (5, 11, 4),
            (11, 10, 2),
            (10, 7, 6),
            (7, 1, 8),
            (3, 9, 4),
            (3, 4, 2),
            (3, 2, 6),
            (3, 6, 8),
            (3, 8, 9),
            (4, 9, 5),
            (2, 4, 11),
            (6, 2, 10),
            (8, 6, 7),
            (9, 8, 1),
        ];

        let mut tris: Vec<(Vec3, Vec3, Vec3)> = base_faces
            .into_iter()
            .map(|(a, b, c)| (base_verts[a], base_verts[b], base_verts[c]))
            .collect();

        for _ in 0..subdivisions.min(3) {
            let mut next = Vec::with_capacity(tris.len() * 4);
            for (a, b, c) in tris {
                let ab = (a + b).normalize();
                let bc = (b + c).normalize();
                let ca = (c + a).normalize();
                next.push((a, ab, ca));
                next.push((b, bc, ab));
                next.push((c, ca, bc));
                next.push((ab, bc, ca));
            }
            tris = next;
        }

        for (a, b, c) in tris {
            let dir = (a + b + c).normalize_or_zero();
            let col = color_fn(dir);
            self.push_triangle(
                center + a * radius,
                center + b * radius,
                center + c * radius,
                col,
            );
        }
    }

    /// Merge another mesh with an affine transform, recomputing flat normals.
    pub fn add_mesh(&mut self, mesh: &MeshData, transform: Mat4) {
        for tri in mesh.vertices.chunks_exact(3) {
            let a = transform.transform_point3(Vec3::from_array(tri[0].pos));
            let b = transform.transform_point3(Vec3::from_array(tri[1].pos));
            let c = transform.transform_point3(Vec3::from_array(tri[2].pos));
            self.push_triangle(a, b, c, tri[0].color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_has_outward_unit_normals() {
        let mut mb = MeshBuilder::new();
        mb.add_box(Vec3::ZERO, Vec3::splat(2.0), [1.0, 0.5, 0.2]);
        let mesh = mb.build();

        assert_eq!(mesh.vertex_count(), 36);
        for tri in mesh.vertices.chunks_exact(3) {
            let n = Vec3::from_array(tri[0].normal);
            assert!((n.length() - 1.0).abs() < 1e-4, "normal not unit: {n:?}");
            let centroid = (Vec3::from_array(tri[0].pos)
                + Vec3::from_array(tri[1].pos)
                + Vec3::from_array(tri[2].pos))
                / 3.0;
            assert!(
                centroid.dot(n) > 0.0,
                "face normal should point outward from origin: centroid={centroid:?}, n={n:?}"
            );
        }
    }

    #[test]
    fn icosphere_subdivision_counts_and_winding() {
        let mut mb = MeshBuilder::new();
        mb.add_icosphere(Vec3::ZERO, 1.0, 1, [0.9, 0.1, 0.1]);
        let mesh = mb.build();
        assert_eq!(mesh.vertex_count(), 80 * 3);

        for tri in mesh.vertices.chunks_exact(3) {
            let n = Vec3::from_array(tri[0].normal);
            let centroid = (Vec3::from_array(tri[0].pos)
                + Vec3::from_array(tri[1].pos)
                + Vec3::from_array(tri[2].pos))
                / 3.0;
            assert!(centroid.dot(n) > 0.0);
        }
    }
}
