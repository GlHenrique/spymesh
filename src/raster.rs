//! Renderizador por software (CPU) para miniaturas: sem GPU, roda em qualquer
//! processo (extensão do Finder, handler do Explorer, thumbnailer do Linux).
//! Usa o mesmo ângulo e a mesma iluminação do visualizador.

use glam::{Mat3, Vec3};

use crate::mesh::{self, Color, Mesh};

/// Imagem RGBA 8 bits, fundo transparente.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

const SUPERSAMPLE: u32 = 2;
const MARGIN: f32 = 0.06; // fração da borda deixada livre

/// Renderiza a malha numa imagem quadrada `size` x `size`.
pub fn render(mesh: &Mesh, size: u32) -> Image {
    let size = size.max(16);
    let s = size * SUPERSAMPLE;
    let verts = mesh::shade_vertices(mesh, 35.0);

    // Mesmo ângulo de câmera do visualizador (Z para cima, vista 3/4).
    let (yaw, pitch) = ((-60f32).to_radians(), 25f32.to_radians());
    let dir = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
    let (min, max) = mesh.bounds();
    let center = (Vec3::from(min) + Vec3::from(max)) / 2.0;
    let radius = ((Vec3::from(max) - Vec3::from(min)).length() / 2.0).max(1e-6);
    let fov = 30f32.to_radians();
    let distance = radius / (fov / 2.0).sin() * 1.1;
    let view = glam::camera::rh::view::look_at_mat4(center + dir * distance, center, Vec3::Z);
    let normal_m = Mat3::from_mat4(view);
    let focal = 1.0 / (fov / 2.0).tan();

    // Projeta tudo e enquadra justo na imagem.
    let projected: Vec<[f32; 3]> = verts
        .iter()
        .map(|v| {
            let p = view.transform_point3(Vec3::from(v.position));
            let w = (-p.z).max(1e-6);
            [p.x * focal / w, p.y * focal / w, w]
        })
        .collect();
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for p in &projected {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
    let scale = s as f32 * (1.0 - 2.0 * MARGIN) / extent;
    let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    let half = s as f32 / 2.0;
    let to_px = |p: &[f32; 3]| [half + (p[0] - cx) * scale, half - (p[1] - cy) * scale, p[2]];

    let n = (s * s) as usize;
    let mut depth = vec![f32::INFINITY; n];
    let mut color = vec![Vec3::ZERO; n];
    let mut covered = vec![false; n];

    for (tri, src) in projected.chunks_exact(3).zip(verts.chunks_exact(3)) {
        let a = to_px(&tri[0]);
        let b = to_px(&tri[1]);
        let c = to_px(&tri[2]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-12 {
            continue;
        }
        let normals = [0, 1, 2].map(|k| normal_m * Vec3::from(src[k].normal));
        let bases = [0, 1, 2].map(|k| base_color(src[k].color));
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as u32;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil() as u32).min(s - 1);
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as u32;
        let y1 = (a[1].max(b[1]).max(c[1]).ceil() as u32).min(s - 1);
        if x0 > x1 || y0 > y1 {
            continue;
        }
        let inv = 1.0 / area;
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) * inv;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) * inv;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let i = (y * s + x) as usize;
                if z >= depth[i] {
                    continue;
                }
                depth[i] = z;
                covered[i] = true;
                let nrm = normals[0] * w0 + normals[1] * w1 + normals[2] * w2;
                color[i] = shade(nrm, bases[0] * w0 + bases[1] * w1 + bases[2] * w2);
            }
        }
    }

    // Reduz o supersampling (média em blocos) → antisserrilhado.
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let ss = SUPERSAMPLE as usize;
    for y in 0..size as usize {
        for x in 0..size as usize {
            let (mut sum, mut cov) = (Vec3::ZERO, 0usize);
            for dy in 0..ss {
                for dx in 0..ss {
                    let i = (y * ss + dy) * s as usize + x * ss + dx;
                    if covered[i] {
                        sum += color[i];
                        cov += 1;
                    }
                }
            }
            if cov > 0 {
                let [r, g, b] = (sum / cov as f32 * 255.0).to_array().map(|c| c.round().clamp(0.0, 255.0) as u8);
                let o = (y * size as usize + x) * 4;
                rgba[o..o + 4].copy_from_slice(&[r, g, b, (cov * 255 / (ss * ss)) as u8]);
            }
        }
    }
    Image { width: size, height: size, rgba }
}

/// Mesma iluminação do shader do visualizador (luzes presas à câmera).
fn shade(n: Vec3, base: Vec3) -> Vec3 {
    let mut n = n.normalize_or_zero();
    if n.z < 0.0 {
        n = -n; // face de trás: ilumina como frente
    }
    let key = Vec3::new(-0.4, 0.6, 0.7).normalize();
    let fill = Vec3::new(0.6, -0.2, 0.5).normalize();
    let hemi = 0.5 + 0.5 * n.y;
    let light = 0.22 + 0.12 * hemi + 0.55 * n.dot(key).max(0.0) + 0.22 * n.dot(fill).max(0.0);
    let spec = n.dot((key + Vec3::Z).normalize()).max(0.0).powf(40.0) * 0.12;
    (base * light + Vec3::splat(spec)).max(Vec3::ZERO).powf(1.0 / 1.1)
}

/// Cor do material antes da luz (igual ao shader do visualizador).
fn base_color(c: Color) -> Vec3 {
    if c[3] == 0 {
        return Vec3::splat(0.86);
    }
    Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0
}

impl Image {
    pub fn to_png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&self.rgba).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }
}

/// Imagem em BGRA pré-multiplicado (formato de bitmap do Windows).
impl Image {
    pub fn to_bgra_premultiplied(&self) -> Vec<u8> {
        self.rgba
            .chunks_exact(4)
            .flat_map(|p| {
                let a = p[3] as u32;
                let m = |c: u8| ((c as u32 * a + 127) / 255) as u8;
                [m(p[2]), m(p[1]), m(p[0]), p[3]]
            })
            .collect()
    }
}

/// Carrega um arquivo e gera o PNG da miniatura.
pub fn thumbnail_png(path: &std::path::Path, size: u32) -> Result<Vec<u8>, String> {
    let mesh = mesh::load(path)?;
    render(&mesh, size).to_png()
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_colors() {
        let mut cube = crate::mesh::tests::cube();
        cube.colors = vec![[[255, 0, 0, 255]; 3]; 12];
        let img = super::render(&cube, 64);
        let c = ((32 * 64 + 32) * 4) as usize;
        assert!(img.rgba[c] > 2 * img.rgba[c + 1], "{:?}", &img.rgba[c..c + 4]);
    }

    #[test]
    fn renders_cube() {
        let img = super::render(&crate::mesh::tests::cube(), 64);
        assert_eq!(img.rgba.len(), 64 * 64 * 4);
        // Centro opaco, canto transparente.
        let c = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(img.rgba[c + 3], 255);
        assert_eq!(img.rgba[3], 0);
        assert!(!img.to_png().unwrap().is_empty());
    }
}
