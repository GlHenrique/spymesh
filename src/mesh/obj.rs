use super::Mesh;
use std::path::Path;

const OPTIONS: tobj::LoadOptions = tobj::LoadOptions {
    single_index: true,
    triangulate: true,
    ignore_points: true,
    ignore_lines: true,
};

pub fn load(path: &Path) -> Result<Mesh, String> {
    let (models, _materials) = tobj::load_obj(path, &OPTIONS).map_err(|e| format!("OBJ inválido: {e}"))?;
    Ok(convert(&models))
}

pub fn load_from_bytes(src: &[u8]) -> Result<Mesh, String> {
    let (models, _) = tobj::load_obj_buf(&mut std::io::BufReader::new(src), &OPTIONS, |_| Err(tobj::LoadError::OpenFileFailed))
        .map_err(|e| format!("OBJ inválido: {e}"))?;
    Ok(convert(&models))
}

/// OBJ costuma ser Y-up: converte para Z-up.
fn convert(models: &[tobj::Model]) -> Mesh {
    let mut out = Mesh::default();
    for m in models {
        let part = Mesh {
            positions: m.mesh.positions.chunks_exact(3).map(|p| [p[0], -p[2], p[1]]).collect(),
            indices: m.mesh.indices.clone(),
        };
        out.append(&part);
    }
    super::weld(&mut out);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_quad_as_two_triangles() {
        let src = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
        let mesh = super::load_from_bytes(src.as_bytes()).unwrap();
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.positions.len(), 4);
        // y=1 vira z=1 (Y-up -> Z-up)
        assert_eq!(mesh.positions[2], [1.0, -0.0, 1.0]);
    }
}
