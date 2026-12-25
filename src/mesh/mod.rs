//! Carregamento de malhas (STL, 3MF, OBJ) para um formato comum, sempre Z para cima.

mod obj;
mod paint;
mod stl;
mod threemf;

use std::collections::HashMap;
use std::path::Path;

use crate::i18n;

/// Cor RGBA (sRGB). Alfa 0 = sem cor definida: usa o cinza padrão.
pub type Color = [u8; 4];
pub const NO_COLOR: Color = [0; 4];

/// Pedaço de um triângulo pintado: cantos em coordenadas baricêntricas e sua cor.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    pub corners: [[f32; 3]; 3],
    pub color: Color,
}

/// Malha triangular indexada. Coordenadas em Z-up.
#[derive(Debug, Default, Clone)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// Cor de cada canto de cada triângulo; vazio se o modelo não tem cores.
    pub colors: Vec<[Color; 3]>,
    /// Triângulos com mais de uma cor (pintados no fatiador), já divididos.
    pub patches: HashMap<u32, Vec<Patch>>,
}

/// Vértice pronto para a GPU.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: Color,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Junta outra malha a esta.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        let first = self.triangle_count();
        if !(self.colors.is_empty() && other.colors.is_empty()) {
            self.colors.resize(first, [NO_COLOR; 3]);
            self.colors.extend_from_slice(&other.colors);
            self.colors.resize(first + other.triangle_count(), [NO_COLOR; 3]);
        }
        self.patches.extend(other.patches.iter().map(|(f, p)| (f + first as u32, p.clone())));
        self.positions.extend_from_slice(&other.positions);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Caixa envolvente (min, max).
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        (min, max)
    }
}

pub const EXTENSIONS: &[&str] = &["stl", "3mf", "obj"];

/// Mensagem de arquivo ilegível, com o detalhe técnico (em inglês, vindo da biblioteca).
fn invalid(detail: impl std::fmt::Display) -> String {
    i18n::fill(i18n::err_invalid(), detail)
}

pub fn is_supported(path: &Path) -> bool {
    extension(path).is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
}

fn extension(path: &Path) -> Option<String> {
    path.extension().map(|e| e.to_string_lossy().to_lowercase())
}

pub fn load(path: &Path) -> Result<Mesh, String> {
    let mesh = match extension(path).as_deref() {
        Some("stl") => stl::load(path),
        Some("3mf") => threemf::load(path),
        Some("obj") => obj::load(path),
        _ => Err(i18n::err_format().to_string()),
    }?;
    check(mesh)
}

/// Lê um modelo já em memória, descobrindo o formato pelo conteúdo
/// (usado pelo handler de miniaturas do Windows, que recebe só os bytes).
pub fn load_bytes(bytes: &[u8]) -> Result<Mesh, String> {
    let mesh = match sniff(bytes) {
        Format::ThreeMf => threemf::load_from(std::io::Cursor::new(bytes)),
        Format::Stl => stl::load_from(&mut std::io::Cursor::new(bytes)),
        Format::Obj => obj::load_from_bytes(bytes),
    }?;
    check(mesh)
}

#[derive(Debug, PartialEq)]
enum Format {
    Stl,
    ThreeMf,
    Obj,
}

fn sniff(bytes: &[u8]) -> Format {
    if bytes.starts_with(b"PK") {
        return Format::ThreeMf; // 3MF é um zip
    }
    if bytes.len() >= 84 {
        let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        if 84 + n * 50 == bytes.len() {
            return Format::Stl; // STL binário
        }
    }
    let head = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    if text.trim_start().starts_with("solid") && text.contains("facet") {
        Format::Stl
    } else {
        Format::Obj
    }
}

fn check(mesh: Mesh) -> Result<Mesh, String> {
    if mesh.indices.is_empty() {
        return Err(i18n::err_empty().to_string());
    }
    Ok(mesh)
}

/// Clareia as cores escuras: uma peça preta sumiria no fundo escuro e perderia o relevo.
/// As demais ficam como estão.
fn visible(c: Color) -> Color {
    let max = c[0].max(c[1]).max(c[2]) as f32;
    let lift = (62.0 + 0.4 * max - max).max(0.0) as u8;
    if c[3] == 0 { c } else { [c[0] + lift, c[1] + lift, c[2] + lift, c[3]] }
}

/// Vértices prontos para a GPU: posição, normal e cor, 3 por triângulo.
/// Triângulos pintados com várias cores saem divididos, com as normais do original.
/// As normais são suaves entre faces com ângulo menor que `crease_deg`
/// e duras nas quinas (como o Quick Look do macOS).
pub fn shade_vertices(mesh: &Mesh, crease_deg: f32) -> Vec<Vertex> {
    let tri_count = mesh.triangle_count();
    let pos = |i: u32| glam::Vec3::from(mesh.positions[i as usize]);

    // Normal (ponderada pela área) de cada face.
    let face_normals: Vec<glam::Vec3> = mesh
        .indices
        .chunks_exact(3)
        .map(|t| (pos(t[1]) - pos(t[0])).cross(pos(t[2]) - pos(t[0])))
        .collect();

    // Faces que tocam cada vértice.
    let mut start = vec![0u32; mesh.positions.len() + 1];
    for &i in &mesh.indices {
        start[i as usize + 1] += 1;
    }
    for k in 1..start.len() {
        start[k] += start[k - 1];
    }
    let mut fill = start.clone();
    let mut faces_of = vec![0u32; mesh.indices.len()];
    for (f, t) in mesh.indices.chunks_exact(3).enumerate() {
        for &i in t {
            faces_of[fill[i as usize] as usize] = f as u32;
            fill[i as usize] += 1;
        }
    }

    let cos_limit = crease_deg.to_radians().cos();
    let mut out = Vec::with_capacity(tri_count * 3);
    for (f, t) in mesh.indices.chunks_exact(3).enumerate() {
        let nf = face_normals[f].normalize_or_zero();
        let mut corners = [(glam::Vec3::ZERO, glam::Vec3::ZERO); 3];
        for (k, &i) in t.iter().enumerate() {
            let mut n = glam::Vec3::ZERO;
            let range = start[i as usize] as usize..start[i as usize + 1] as usize;
            for &g in &faces_of[range] {
                let ng = face_normals[g as usize];
                if nf.dot(ng.normalize_or_zero()) >= cos_limit {
                    n += ng;
                }
            }
            let n = if n.length_squared() > 0.0 { n.normalize() } else { nf };
            corners[k] = (pos(i), n);
        }
        if let Some(patches) = mesh.patches.get(&(f as u32)) {
            for patch in patches {
                for w in patch.corners {
                    let mix = |v: [glam::Vec3; 3]| v[0] * w[0] + v[1] * w[1] + v[2] * w[2];
                    out.push(Vertex {
                        position: mix(corners.map(|c| c.0)).to_array(),
                        normal: mix(corners.map(|c| c.1)).normalize_or(nf).to_array(),
                        color: visible(patch.color),
                    });
                }
            }
        } else {
            let colors = mesh.colors.get(f).copied().unwrap_or([NO_COLOR; 3]);
            for ((p, n), color) in corners.into_iter().zip(colors) {
                out.push(Vertex { position: p.to_array(), normal: n.to_array(), color: visible(color) });
            }
        }
    }
    out
}

/// Junta vértices com a mesma posição (necessário para normais suaves em OBJ/3MF sem índice compartilhado).
pub fn weld(mesh: &mut Mesh) {
    let mut map: HashMap<[u32; 3], u32> = HashMap::with_capacity(mesh.positions.len());
    let mut new_pos = Vec::with_capacity(mesh.positions.len());
    let remap: Vec<u32> = mesh
        .positions
        .iter()
        .map(|p| {
            let key = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
            *map.entry(key).or_insert_with(|| {
                new_pos.push(*p);
                (new_pos.len() - 1) as u32
            })
        })
        .collect();
    for i in &mut mesh.indices {
        *i = remap[*i as usize];
    }
    mesh.positions = new_pos;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Cubo 10x10x10 com 8 vértices e 12 triângulos.
    pub fn cube() -> Mesh {
        let p = [
            [0., 0., 0.], [10., 0., 0.], [10., 10., 0.], [0., 10., 0.],
            [0., 0., 10.], [10., 0., 10.], [10., 10., 10.], [0., 10., 10.],
        ];
        let idx = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4,
            1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
        ];
        Mesh { positions: p.to_vec(), indices: idx.to_vec(), ..Default::default() }
    }

    #[test]
    fn cube_normals_are_flat() {
        let v = shade_vertices(&cube(), 30.0);
        assert_eq!(v.len(), 36);
        // Primeira face (z=0) deve apontar para -Z.
        assert!((v[0].normal[2] + 1.0).abs() < 1e-5, "{:?}", v[0]);
    }

    #[test]
    fn append_keeps_colors_aligned() {
        let red = [255, 0, 0, 255];
        let mut colored = cube();
        colored.colors = vec![[red; 3]; 12];
        let whole = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        colored.patches.insert(2, vec![Patch { corners: whole, color: red }]);
        let mut m = cube();
        m.append(&colored);
        m.append(&cube());
        assert_eq!(m.colors.len(), 36);
        assert_eq!((m.colors[11][0], m.colors[12][0], m.colors[24][0]), (NO_COLOR, red, NO_COLOR));
        assert!(m.patches.contains_key(&14));
        assert_eq!(shade_vertices(&m, 30.0).len(), 36 * 3);
    }

    #[test]
    fn only_dark_colors_are_lightened() {
        assert_eq!(visible([0, 0, 0, 255]), [62, 62, 62, 255]);
        assert_eq!(visible([247, 0, 7, 255]), [247, 0, 7, 255]);
        assert_eq!(visible(NO_COLOR), NO_COLOR);
    }

    #[test]
    fn sniffs_formats() {
        assert_eq!(sniff(b"PK\x03\x04rest"), Format::ThreeMf);
        assert_eq!(sniff(b"solid x\nfacet normal 0 0 1\n"), Format::Stl);
        assert_eq!(sniff(b"# obj\nv 0 0 0\n"), Format::Obj);
        let mut bin = vec![0u8; 84 + 50];
        bin[80] = 1;
        assert_eq!(sniff(&bin), Format::Stl);
    }

    #[test]
    fn weld_merges_duplicates() {
        let mut m = Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
            indices: vec![0, 1, 2, 3, 5, 4],
            ..Default::default()
        };
        weld(&mut m);
        assert_eq!(m.positions.len(), 4);
        assert_eq!(m.indices, vec![0, 1, 2, 1, 3, 2]);
    }
}
