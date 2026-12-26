use bytemuck::cast_slice;
use glam::{Mat4, Vec3};
use glow::HasContext;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};

use crate::mesh::MeshData;

const VERT_SRC: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;

uniform mat4 u_view_proj;
uniform mat4 u_model;
uniform mat3 u_normal_mat;

out vec3 v_world_pos;
out vec3 v_normal;
out vec3 v_color;

void main() {
    vec4 world = u_model * vec4(a_pos, 1.0);
    v_world_pos = world.xyz;
    v_normal = normalize(u_normal_mat * a_normal);
    v_color = a_color;
    gl_Position = u_view_proj * world;
}
"#;

const FRAG_SRC: &str = r#"#version 300 es
precision highp float;

in vec3 v_world_pos;
in vec3 v_normal;
in vec3 v_color;

uniform vec3 u_camera_pos;
uniform vec3 u_light_dir;
uniform vec3 u_key_color;
uniform vec3 u_sky_color;
uniform vec3 u_ground_color;
uniform vec3 u_fog_color;
uniform vec3 u_tint;
uniform float u_specular;
uniform float u_emissive;
uniform float u_shadow_pass;
uniform float u_alpha;

uniform vec3 u_point_pos[4];
uniform vec3 u_point_col[4];

out vec4 out_color;

void main() {
    if (u_shadow_pass > 0.5) {
        out_color = vec4(0.03, 0.06, 0.14, 0.36);
        return;
    }

    vec3 n = normalize(v_normal);
    vec3 l = normalize(u_light_dir);
    vec3 v = normalize(u_camera_pos - v_world_pos);
    vec3 h = normalize(l + v);

    // Key directional light + rich hemisphere twilight/hearth bounce
    float ndotl = max(dot(n, l), 0.0);
    float hemi = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    vec3 hemi_fill = mix(u_ground_color, u_sky_color, hemi);
    vec3 key_light = u_key_color * ndotl;

    // 4 dynamic colored point lights (warm pin-deck spotlight + alley lantern pools)
    vec3 point_accum = vec3(0.0);
    vec3 point_spec = vec3(0.0);
    for (int i = 0; i < 4; i++) {
        vec3 to_light = u_point_pos[i] - v_world_pos;
        float d2 = dot(to_light, to_light);
        float atten = 1.0 / (1.0 + 0.095 * d2);
        vec3 pl = to_light * inversesqrt(max(d2, 0.0001));
        float pndotl = max(dot(n, pl), 0.0);
        point_accum += u_point_col[i] * (pndotl * atten);
        vec3 ph = normalize(pl + v);
        float pspec = pow(max(dot(n, ph), 0.0), 32.0) * u_specular * atten * 0.65;
        point_spec += u_point_col[i] * pspec;
    }

    // Subtle height-based grounding ambient occlusion near floor contact
    float ground_ao = mix(0.84, 1.0, smoothstep(-0.08, 0.42, v_world_pos.y));

    // Stylized rim highlight for crisp low-poly figurine silhouettes
    float rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.24;
    vec3 rim_color = mix(u_sky_color, vec3(0.75, 0.90, 1.0), 0.5) * rim;

    // Crisp key specular sheen (waxed maple / frosted ice / glossy ball)
    float spec = pow(max(dot(n, h), 0.0), 42.0) * u_specular;

    vec3 base = v_color * u_tint;
    vec3 diffuse = (hemi_fill * 0.62 + key_light * 0.84 + point_accum * 0.95) * ground_ao;
    vec3 lit = base * diffuse + u_key_color * spec + point_spec + rim_color;
    lit = mix(lit, base * 1.28, clamp(u_emissive, 0.0, 1.0));

    // Atmospheric winter depth fog
    float dist = length(u_camera_pos - v_world_pos);
    float fog = clamp((dist - 20.0) / 38.0, 0.0, 0.82);
    vec3 final_rgb = mix(lit, u_fog_color, fog * (1.0 - u_emissive * 0.65));

    // Gentle warm filmic polish
    final_rgb = pow(max(final_rgb, 0.0), vec3(1.0 / 1.12));
    out_color = vec4(final_rgb, u_alpha);
}
"#;

#[derive(Clone, Copy, Debug)]
pub struct LightingEnv {
    pub clear_color: [f32; 3],
    pub fog_color: [f32; 3],
    pub light_dir: Vec3,
    pub key_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub point_pos: [Vec3; 4],
    pub point_col: [[f32; 3]; 4],
}

impl Default for LightingEnv {
    fn default() -> Self {
        Self {
            clear_color: [0.05, 0.09, 0.19],
            fog_color: [0.06, 0.11, 0.21],
            light_dir: Vec3::new(0.42, 0.88, 0.35).normalize(),
            key_color: [1.05, 0.96, 0.84],
            sky_color: [0.42, 0.58, 0.82],
            ground_color: [0.16, 0.22, 0.36],
            point_pos: [
                Vec3::new(0.0, 2.2, -12.6),
                Vec3::new(-1.8, 1.8, -5.5),
                Vec3::new(1.8, 1.8, -5.5),
                Vec3::new(0.0, 1.5, 0.5),
            ],
            point_col: [
                [0.85, 0.65, 0.35],
                [0.45, 0.32, 0.18],
                [0.45, 0.32, 0.18],
                [0.25, 0.32, 0.45],
            ],
        }
    }
}

pub struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    vertex_count: i32,
}

pub struct Renderer {
    gl: glow::Context,
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
    u_model: Option<glow::UniformLocation>,
    u_normal_mat: Option<glow::UniformLocation>,
    u_camera_pos: Option<glow::UniformLocation>,
    u_light_dir: Option<glow::UniformLocation>,
    u_key_color: Option<glow::UniformLocation>,
    u_sky_color: Option<glow::UniformLocation>,
    u_ground_color: Option<glow::UniformLocation>,
    u_fog_color: Option<glow::UniformLocation>,
    u_tint: Option<glow::UniformLocation>,
    u_specular: Option<glow::UniformLocation>,
    u_emissive: Option<glow::UniformLocation>,
    u_shadow_pass: Option<glow::UniformLocation>,
    u_alpha: Option<glow::UniformLocation>,
    u_point_pos: [Option<glow::UniformLocation>; 4],
    u_point_col: [Option<glow::UniformLocation>; 4],
    light_dir: Vec3,
}

impl Renderer {
    pub fn from_canvas(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let context_obj = canvas
            .get_context("webgl2")
            .map_err(|e| format!("failed to query webgl2 context: {e:?}"))?
            .ok_or_else(|| "WebGL2 is not supported in this browser".to_string())?;
        let webgl2 = context_obj
            .dyn_into::<WebGl2RenderingContext>()
            .map_err(|_| "failed to cast context to WebGl2RenderingContext".to_string())?;

        let gl = glow::Context::from_webgl2_context(webgl2);

        unsafe {
            let program = compile_program(&gl, VERT_SRC, FRAG_SRC)?;
            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::CULL_FACE);
            gl.cull_face(glow::BACK);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);

            let u_view_proj = gl.get_uniform_location(program, "u_view_proj");
            let u_model = gl.get_uniform_location(program, "u_model");
            let u_normal_mat = gl.get_uniform_location(program, "u_normal_mat");
            let u_camera_pos = gl.get_uniform_location(program, "u_camera_pos");
            let u_light_dir = gl.get_uniform_location(program, "u_light_dir");
            let u_key_color = gl.get_uniform_location(program, "u_key_color");
            let u_sky_color = gl.get_uniform_location(program, "u_sky_color");
            let u_ground_color = gl.get_uniform_location(program, "u_ground_color");
            let u_fog_color = gl.get_uniform_location(program, "u_fog_color");
            let u_tint = gl.get_uniform_location(program, "u_tint");
            let u_specular = gl.get_uniform_location(program, "u_specular");
            let u_emissive = gl.get_uniform_location(program, "u_emissive");
            let u_shadow_pass = gl.get_uniform_location(program, "u_shadow_pass");
            let u_alpha = gl.get_uniform_location(program, "u_alpha");
            let u_point_pos = [
                gl.get_uniform_location(program, "u_point_pos[0]"),
                gl.get_uniform_location(program, "u_point_pos[1]"),
                gl.get_uniform_location(program, "u_point_pos[2]"),
                gl.get_uniform_location(program, "u_point_pos[3]"),
            ];
            let u_point_col = [
                gl.get_uniform_location(program, "u_point_col[0]"),
                gl.get_uniform_location(program, "u_point_col[1]"),
                gl.get_uniform_location(program, "u_point_col[2]"),
                gl.get_uniform_location(program, "u_point_col[3]"),
            ];

            Ok(Self {
                gl,
                program,
                u_view_proj,
                u_model,
                u_normal_mat,
                u_camera_pos,
                u_light_dir,
                u_key_color,
                u_sky_color,
                u_ground_color,
                u_fog_color,
                u_tint,
                u_specular,
                u_emissive,
                u_shadow_pass,
                u_alpha,
                u_point_pos,
                u_point_col,
                light_dir: Vec3::new(0.42, 0.88, 0.35).normalize(),
            })
        }
    }

    pub fn upload_mesh(&self, data: &MeshData) -> Result<GpuMesh, String> {
        unsafe {
            let vao = self
                .gl
                .create_vertex_array()
                .map_err(|e| format!("create_vertex_array failed: {e}"))?;
            let vbo = self
                .gl
                .create_buffer()
                .map_err(|e| format!("create_buffer failed: {e}"))?;

            self.gl.bind_vertex_array(Some(vao));
            self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            self.gl
                .buffer_data_u8_slice(glow::ARRAY_BUFFER, cast_slice(&data.vertices), glow::STATIC_DRAW);

            let stride = size_of::<crate::mesh::Vertex>() as i32;
            self.gl.enable_vertex_attrib_array(0);
            self.gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            self.gl.enable_vertex_attrib_array(1);
            self.gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            self.gl.enable_vertex_attrib_array(2);
            self.gl.vertex_attrib_pointer_f32(2, 3, glow::FLOAT, false, stride, 24);

            self.gl.bind_vertex_array(None);
            self.gl.bind_buffer(glow::ARRAY_BUFFER, None);

            Ok(GpuMesh {
                vao,
                vbo,
                vertex_count: data.vertices.len() as i32,
            })
        }
    }

    pub fn delete_mesh(&self, mesh: GpuMesh) {
        unsafe {
            self.gl.delete_vertex_array(mesh.vao);
            self.gl.delete_buffer(mesh.vbo);
        }
    }

    pub fn begin_frame_env(&mut self, width: i32, height: i32, env: &LightingEnv, view_proj: Mat4, camera_pos: Vec3) {
        self.light_dir = env.light_dir.normalize_or_zero();
        unsafe {
            self.gl.viewport(0, 0, width.max(1), height.max(1));
            self.gl
                .clear_color(env.clear_color[0], env.clear_color[1], env.clear_color[2], 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            self.gl.use_program(Some(self.program));
            self.gl
                .uniform_matrix_4_f32_slice(self.u_view_proj.as_ref(), false, view_proj.as_ref());
            self.gl
                .uniform_3_f32(self.u_camera_pos.as_ref(), camera_pos.x, camera_pos.y, camera_pos.z);
            self.gl.uniform_3_f32(
                self.u_light_dir.as_ref(),
                self.light_dir.x,
                self.light_dir.y,
                self.light_dir.z,
            );
            self.gl.uniform_3_f32(
                self.u_key_color.as_ref(),
                env.key_color[0],
                env.key_color[1],
                env.key_color[2],
            );
            self.gl.uniform_3_f32(
                self.u_sky_color.as_ref(),
                env.sky_color[0],
                env.sky_color[1],
                env.sky_color[2],
            );
            self.gl.uniform_3_f32(
                self.u_ground_color.as_ref(),
                env.ground_color[0],
                env.ground_color[1],
                env.ground_color[2],
            );
            self.gl.uniform_3_f32(
                self.u_fog_color.as_ref(),
                env.fog_color[0],
                env.fog_color[1],
                env.fog_color[2],
            );

            for i in 0..4 {
                let p = env.point_pos[i];
                let c = env.point_col[i];
                self.gl.uniform_3_f32(self.u_point_pos[i].as_ref(), p.x, p.y, p.z);
                self.gl.uniform_3_f32(self.u_point_col[i].as_ref(), c[0], c[1], c[2]);
            }

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 0.0);
            self.gl.uniform_1_f32(self.u_alpha.as_ref(), 1.0);
        }
    }

    pub fn draw_mesh(&self, mesh: &GpuMesh, model: Mat4, tint: [f32; 3], specular: f32, emissive: f32) {
        if mesh.vertex_count == 0 {
            return;
        }
        let normal_mat = glam::Mat3::from_mat4(model).inverse().transpose();
        unsafe {
            self.gl.disable(glow::BLEND);
            self.gl.depth_mask(true);
            self.gl.enable(glow::CULL_FACE);

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 0.0);
            self.gl.uniform_1_f32(self.u_alpha.as_ref(), 1.0);
            self.gl
                .uniform_matrix_4_f32_slice(self.u_model.as_ref(), false, model.as_ref());
            self.gl
                .uniform_matrix_3_f32_slice(self.u_normal_mat.as_ref(), false, normal_mat.as_ref());
            self.gl.uniform_3_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2]);
            self.gl.uniform_1_f32(self.u_specular.as_ref(), specular);
            self.gl.uniform_1_f32(self.u_emissive.as_ref(), emissive);

            self.gl.bind_vertex_array(Some(mesh.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertex_count);
            self.gl.bind_vertex_array(None);
        }
    }

    /// Draw an always-on-top emissive mesh that ignores scene depth (aim guides & bombsights
    /// that must stay readable even when they pass behind scenery).
    pub fn draw_overlay(&self, mesh: &GpuMesh, model: Mat4, tint: [f32; 3], emissive: f32) {
        unsafe {
            self.gl.disable(glow::DEPTH_TEST);
        }
        self.draw_mesh(mesh, model, tint, 0.0, emissive);
        unsafe {
            self.gl.enable(glow::DEPTH_TEST);
        }
    }

    /// Draw only a mesh's back faces, unlit. An enlarged copy drawn this way before the mesh
    /// itself shows as a silhouette outline around it (the "inverted hull" trick).
    pub fn draw_outline(&self, mesh: &GpuMesh, model: Mat4, tint: [f32; 3]) {
        unsafe {
            self.gl.cull_face(glow::FRONT);
        }
        self.draw_mesh(mesh, model, tint, 0.0, 1.0);
        unsafe {
            self.gl.cull_face(glow::BACK);
        }
    }

    /// Draw a faint emissive ghost of a mesh that ignores scene depth, so whatever stands in
    /// front of it is tinted with its shape (a see-through marker for things that must not be
    /// lost behind scenery). Draws nothing into the depth buffer.
    pub fn draw_xray(&self, mesh: &GpuMesh, model: Mat4, tint: [f32; 3], alpha: f32) {
        if mesh.vertex_count == 0 || alpha <= 0.001 {
            return;
        }
        unsafe {
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.enable(glow::BLEND);
            self.gl.depth_mask(false);
            self.gl.enable(glow::CULL_FACE);

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 0.0);
            self.gl.uniform_1_f32(self.u_alpha.as_ref(), alpha);
            self.gl
                .uniform_matrix_4_f32_slice(self.u_model.as_ref(), false, model.as_ref());
            self.gl.uniform_3_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2]);
            self.gl.uniform_1_f32(self.u_specular.as_ref(), 0.0);
            self.gl.uniform_1_f32(self.u_emissive.as_ref(), 1.0);

            self.gl.bind_vertex_array(Some(mesh.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertex_count);
            self.gl.bind_vertex_array(None);

            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.enable(glow::DEPTH_TEST);
        }
    }

    /// Draw a translucent double-sided emissive mesh (ideal for aurora ribbons & glowing frost trails).
    pub fn draw_translucent(&self, mesh: &GpuMesh, model: Mat4, tint: [f32; 3], emissive: f32, alpha: f32) {
        if mesh.vertex_count == 0 || alpha <= 0.001 {
            return;
        }
        let normal_mat = glam::Mat3::from_mat4(model).inverse().transpose();
        unsafe {
            self.gl.enable(glow::BLEND);
            self.gl.depth_mask(false);
            self.gl.disable(glow::CULL_FACE);

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 0.0);
            self.gl.uniform_1_f32(self.u_alpha.as_ref(), alpha);
            self.gl
                .uniform_matrix_4_f32_slice(self.u_model.as_ref(), false, model.as_ref());
            self.gl
                .uniform_matrix_3_f32_slice(self.u_normal_mat.as_ref(), false, normal_mat.as_ref());
            self.gl.uniform_3_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2]);
            self.gl.uniform_1_f32(self.u_specular.as_ref(), 0.0);
            self.gl.uniform_1_f32(self.u_emissive.as_ref(), emissive);

            self.gl.bind_vertex_array(Some(mesh.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertex_count);
            self.gl.bind_vertex_array(None);

            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.enable(glow::CULL_FACE);
        }
    }

    /// Draw a fast planar-projected ground shadow onto `y = ground_y`.
    pub fn draw_shadow(&self, mesh: &GpuMesh, model: Mat4, ground_y: f32) {
        if mesh.vertex_count == 0 {
            return;
        }
        let l = self.light_dir;
        let ly = l.y.max(0.25);
        let sx = -l.x / ly;
        let sz = -l.z / ly;
        let proj = Mat4::from_cols_array(&[
            1.0,
            0.0,
            0.0,
            0.0,
            sx,
            0.0,
            sz,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            -sx * ground_y,
            ground_y + 0.006,
            -sz * ground_y,
            1.0,
        ]);
        let shadow_model = proj * model;

        unsafe {
            self.gl.enable(glow::BLEND);
            self.gl.depth_mask(false);
            self.gl.disable(glow::CULL_FACE);

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 1.0);
            self.gl
                .uniform_matrix_4_f32_slice(self.u_model.as_ref(), false, shadow_model.as_ref());

            self.gl.bind_vertex_array(Some(mesh.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertex_count);
            self.gl.bind_vertex_array(None);

            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.enable(glow::CULL_FACE);
        }
    }
}

unsafe fn compile_program(gl: &glow::Context, vert_src: &str, frag_src: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program().map_err(|e| format!("create_program failed: {e}"))?;

        let vs = compile_shader(gl, glow::VERTEX_SHADER, vert_src)?;
        let fs = compile_shader(gl, glow::FRAGMENT_SHADER, frag_src)?;

        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);

        let ok = gl.get_program_link_status(program);
        let log = gl.get_program_info_log(program);
        gl.delete_shader(vs);
        gl.delete_shader(fs);

        if !ok {
            return Err(format!("shader link error: {log}"));
        }
        Ok(program)
    }
}

unsafe fn compile_shader(gl: &glow::Context, shader_type: u32, src: &str) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl
            .create_shader(shader_type)
            .map_err(|e| format!("create_shader failed: {e}"))?;
        gl.shader_source(shader, src);
        gl.compile_shader(shader);

        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(format!("shader compile error: {log}"));
        }
        Ok(shader)
    }
}
