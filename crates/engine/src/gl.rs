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
uniform vec3 u_tint;
uniform float u_specular;
uniform float u_emissive;
uniform float u_shadow_pass;
uniform vec3 u_fog_color;

out vec4 out_color;

void main() {
    if (u_shadow_pass > 0.5) {
        out_color = vec4(0.03, 0.06, 0.13, 0.34);
        return;
    }

    vec3 n = normalize(v_normal);
    vec3 l = normalize(u_light_dir);
    vec3 v = normalize(u_camera_pos - v_world_pos);
    vec3 h = normalize(l + v);

    // Warm key sun/lantern light + cool twilight sky hemisphere fill
    float ndotl = max(dot(n, l), 0.0);
    float hemi = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    vec3 sky_fill = mix(vec3(0.16, 0.22, 0.36), vec3(0.42, 0.56, 0.78), hemi);
    vec3 key_light = vec3(1.05, 0.96, 0.84) * ndotl;

    // Gentle rim highlight for crisp low-poly silhouette separation
    float rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.22;
    vec3 rim_color = vec3(0.55, 0.78, 1.0) * rim;

    // Specular sheen for waxed wood lane & glossy ball
    float spec = pow(max(dot(n, h), 0.0), 36.0) * u_specular;

    vec3 base = v_color * u_tint;
    vec3 lit = base * (sky_fill * 0.62 + key_light * 0.88) + vec3(spec) + rim_color;
    lit = mix(lit, base * 1.25, clamp(u_emissive, 0.0, 1.0));

    // Distance atmospheric winter mist
    float dist = length(u_camera_pos - v_world_pos);
    float fog = clamp((dist - 22.0) / 42.0, 0.0, 0.78);
    vec3 final_rgb = mix(lit, u_fog_color, fog);

    // Subtle gamma polish
    final_rgb = pow(max(final_rgb, 0.0), vec3(1.0 / 1.12));
    out_color = vec4(final_rgb, 1.0);
}
"#;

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
    u_tint: Option<glow::UniformLocation>,
    u_specular: Option<glow::UniformLocation>,
    u_emissive: Option<glow::UniformLocation>,
    u_shadow_pass: Option<glow::UniformLocation>,
    u_fog_color: Option<glow::UniformLocation>,
    light_dir: Vec3,
    fog_color: [f32; 3],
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
            let u_tint = gl.get_uniform_location(program, "u_tint");
            let u_specular = gl.get_uniform_location(program, "u_specular");
            let u_emissive = gl.get_uniform_location(program, "u_emissive");
            let u_shadow_pass = gl.get_uniform_location(program, "u_shadow_pass");
            let u_fog_color = gl.get_uniform_location(program, "u_fog_color");

            Ok(Self {
                gl,
                program,
                u_view_proj,
                u_model,
                u_normal_mat,
                u_camera_pos,
                u_light_dir,
                u_tint,
                u_specular,
                u_emissive,
                u_shadow_pass,
                u_fog_color,
                light_dir: Vec3::new(0.42, 0.88, 0.35).normalize(),
                fog_color: [0.06, 0.11, 0.21],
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
            self.gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                cast_slice(&data.vertices),
                glow::STATIC_DRAW,
            );

            let stride = std::mem::size_of::<crate::mesh::Vertex>() as i32;
            // location 0: position (3 x f32)
            self.gl.enable_vertex_attrib_array(0);
            self.gl
                .vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            // location 1: normal (3 x f32)
            self.gl.enable_vertex_attrib_array(1);
            self.gl
                .vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            // location 2: color (3 x f32)
            self.gl.enable_vertex_attrib_array(2);
            self.gl
                .vertex_attrib_pointer_f32(2, 3, glow::FLOAT, false, stride, 24);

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

    pub fn begin_frame(
        &self,
        width: i32,
        height: i32,
        clear_color: [f32; 3],
        view_proj: Mat4,
        camera_pos: Vec3,
    ) {
        unsafe {
            self.gl.viewport(0, 0, width.max(1), height.max(1));
            self.gl
                .clear_color(clear_color[0], clear_color[1], clear_color[2], 1.0);
            self.gl
                .clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            self.gl.use_program(Some(self.program));
            self.gl.uniform_matrix_4_f32_slice(
                self.u_view_proj.as_ref(),
                false,
                view_proj.as_ref(),
            );
            self.gl.uniform_3_f32(
                self.u_camera_pos.as_ref(),
                camera_pos.x,
                camera_pos.y,
                camera_pos.z,
            );
            self.gl.uniform_3_f32(
                self.u_light_dir.as_ref(),
                self.light_dir.x,
                self.light_dir.y,
                self.light_dir.z,
            );
            self.gl.uniform_3_f32(
                self.u_fog_color.as_ref(),
                self.fog_color[0],
                self.fog_color[1],
                self.fog_color[2],
            );
            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 0.0);
        }
    }

    pub fn draw_mesh(
        &self,
        mesh: &GpuMesh,
        model: Mat4,
        tint: [f32; 3],
        specular: f32,
        emissive: f32,
    ) {
        if mesh.vertex_count == 0 {
            return;
        }
        let normal_mat = glam::Mat3::from_mat4(model).inverse().transpose();
        unsafe {
            self.gl.disable(glow::BLEND);
            self.gl.depth_mask(true);
            self.gl.enable(glow::CULL_FACE);

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 0.0);
            self.gl
                .uniform_matrix_4_f32_slice(self.u_model.as_ref(), false, model.as_ref());
            self.gl.uniform_matrix_3_f32_slice(
                self.u_normal_mat.as_ref(),
                false,
                normal_mat.as_ref(),
            );
            self.gl
                .uniform_3_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2]);
            self.gl.uniform_1_f32(self.u_specular.as_ref(), specular);
            self.gl.uniform_1_f32(self.u_emissive.as_ref(), emissive);

            self.gl.bind_vertex_array(Some(mesh.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertex_count);
            self.gl.bind_vertex_array(None);
        }
    }

    /// Draw a fast planar-projected ground shadow onto `y = ground_y`.
    pub fn draw_shadow(&self, mesh: &GpuMesh, model: Mat4, ground_y: f32) {
        if mesh.vertex_count == 0 {
            return;
        }
        let l = self.light_dir;
        let ly = l.y.max(0.25);
        // Flatten world y onto ground_y + tiny bias along -light_dir
        let sx = -l.x / ly;
        let sz = -l.z / ly;
        let proj = Mat4::from_cols_array(&[
            1.0, 0.0, 0.0, 0.0, // col 0 (x)
            sx, 0.0, sz, 0.0, // col 1 (y -> shifts x,z)
            0.0, 0.0, 1.0, 0.0, // col 2 (z)
            -sx * ground_y, ground_y + 0.006, -sz * ground_y, 1.0, // col 3 (translation)
        ]);
        let shadow_model = proj * model;

        unsafe {
            self.gl.enable(glow::BLEND);
            self.gl.depth_mask(false);
            self.gl.disable(glow::CULL_FACE);

            self.gl.uniform_1_f32(self.u_shadow_pass.as_ref(), 1.0);
            self.gl.uniform_matrix_4_f32_slice(
                self.u_model.as_ref(),
                false,
                shadow_model.as_ref(),
            );

            self.gl.bind_vertex_array(Some(mesh.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertex_count);
            self.gl.bind_vertex_array(None);

            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.enable(glow::CULL_FACE);
        }
    }
}

unsafe fn compile_program(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl
            .create_program()
            .map_err(|e| format!("create_program failed: {e}"))?;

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

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    src: &str,
) -> Result<glow::Shader, String> {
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
