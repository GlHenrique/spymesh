//! Renderização OpenGL (via glow do eframe) e câmera orbital.

use eframe::glow::{self, HasContext};
use glam::{Mat3, Mat4, Vec3};

use crate::mesh::{self, Mesh, Vertex};

/// Câmera orbital em torno de `target`, com Z para cima.
#[derive(Clone, Copy)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,   // radianos, em torno de Z
    pub pitch: f32, // radianos, acima do plano XY
    pub distance: f32,
    pub radius: f32, // raio da esfera envolvente do modelo
}

const FOV_Y: f32 = 30.0;

impl Camera {
    pub fn framing(center: Vec3, radius: f32) -> Self {
        let radius = radius.max(1e-4);
        Self {
            target: center,
            yaw: (-60f32).to_radians(),
            pitch: 25f32.to_radians(),
            distance: radius / (FOV_Y.to_radians() / 2.0).sin() * 1.1,
            radius,
        }
    }

    fn eye(&self) -> Vec3 {
        let dir = Vec3::new(
            self.pitch.cos() * self.yaw.cos(),
            self.pitch.cos() * self.yaw.sin(),
            self.pitch.sin(),
        );
        self.target + dir * self.distance
    }

    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Z)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let near = (self.distance - self.radius * 2.0).max(self.distance * 0.01);
        let far = self.distance + self.radius * 2.0;
        glam::camera::rh::proj::opengl::perspective(FOV_Y.to_radians(), aspect, near, far)
    }

    pub fn rotate(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.01;
        self.pitch = (self.pitch + dy * 0.01).clamp(-1.55, 1.55);
    }

    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(self.radius * 0.05, self.radius * 50.0);
    }

    /// Move o alvo no plano da tela; `dx`/`dy` em pixels, `height` = altura da vista em pixels.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32) {
        let units_per_px = 2.0 * self.distance * (FOV_Y.to_radians() / 2.0).tan() / height.max(1.0);
        let view = self.view();
        let right = Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x);
        let up = Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y);
        self.target += (-right * dx + up * dy) * units_per_px;
    }
}

pub struct Renderer {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    vertex_count: i32,
}

const VS: &str = r#"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;
uniform mat4 u_mvp;
uniform mat4 u_view;
out vec3 v_normal;
out vec4 v_color;
void main() {
    v_normal = mat3(u_view) * a_normal;
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

// Luzes fixas em relação à câmera (como no Quick Look): o modelo fica sempre bem iluminado.
const FS: &str = r#"
in vec3 v_normal;
in vec4 v_color;
uniform float u_base;
out vec4 out_color;
void main() {
    vec3 n = normalize(v_normal);
    if (!gl_FrontFacing) n = -n;
    vec3 key  = normalize(vec3(-0.4, 0.6, 0.7));
    vec3 fill = normalize(vec3(0.6, -0.2, 0.5));
    vec3 view = vec3(0.0, 0.0, 1.0);
    float hemi = 0.5 + 0.5 * n.y;
    float light = 0.22 + 0.12 * hemi
        + 0.55 * max(dot(n, key), 0.0)
        + 0.22 * max(dot(n, fill), 0.0);
    float spec = pow(max(dot(n, normalize(key + view)), 0.0), 40.0) * 0.12;
    // Alfa 0 = sem cor.
    vec3 base = v_color.a < 0.5 ? vec3(u_base) : v_color.rgb;
    vec3 c = base * light + vec3(spec);
    out_color = vec4(pow(c, vec3(1.0 / 1.1)), 1.0);
}
"#;

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let header = if cfg!(target_os = "macos") { "#version 330 core\n" } else { shader_header(gl) };
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
                let s = gl.create_shader(kind)?;
                gl.shader_source(s, &format!("{header}{src}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    return Err(gl.get_shader_info_log(s));
                }
                gl.attach_shader(program, s);
                shaders.push(s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            for s in shaders {
                gl.detach_shader(program, s);
                gl.delete_shader(s);
            }

            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = std::mem::size_of::<Vertex>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, true, stride, 24);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);

            Ok(Self { program, vao, vbo, vertex_count: 0 })
        }
    }

    pub fn set_mesh(&mut self, gl: &glow::Context, mesh: &Mesh) {
        let verts = mesh::shade_vertices(mesh, 35.0);
        let bytes: &[u8] = unsafe {
            std::slice::from_raw_parts(verts.as_ptr().cast(), std::mem::size_of_val(verts.as_slice()))
        };
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
        self.vertex_count = verts.len() as i32;
    }

    pub fn paint(&self, gl: &glow::Context, camera: &Camera, aspect: f32, base_gray: f32) {
        if self.vertex_count == 0 {
            return;
        }
        let view = camera.view();
        let mvp = camera.projection(aspect) * view;
        // A normal só usa a parte de rotação da view (sem escala no modelo).
        let view3 = Mat4::from_mat3(Mat3::from_mat4(view));
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);

            gl.use_program(Some(self.program));
            let loc = gl.get_uniform_location(self.program, "u_mvp");
            gl.uniform_matrix_4_f32_slice(loc.as_ref(), false, &mvp.to_cols_array());
            let loc = gl.get_uniform_location(self.program, "u_base");
            gl.uniform_1_f32(loc.as_ref(), base_gray);
            let loc = gl.get_uniform_location(self.program, "u_view");
            gl.uniform_matrix_4_f32_slice(loc.as_ref(), false, &view3.to_cols_array());
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, self.vertex_count);
            gl.bind_vertex_array(None);
            gl.use_program(None);

            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
        }
    }
}

fn shader_header(gl: &glow::Context) -> &'static str {
    let version = unsafe { gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION) };
    if version.contains("ES") {
        "#version 300 es\nprecision highp float;\n"
    } else {
        "#version 330 core\n"
    }
}
