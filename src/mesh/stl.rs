use super::Mesh;
use std::io::{Read, Seek};
use std::path::Path;

pub fn load(path: &Path) -> Result<Mesh, String> {
    let mut file = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    load_from(&mut file)
}

pub fn load_from<R: Read + Seek>(reader: &mut R) -> Result<Mesh, String> {
    let stl = stl_io::read_stl(reader).map_err(super::invalid)?;
    Ok(Mesh {
        positions: stl.vertices.iter().map(|v| v.0).collect(),
        indices: stl
            .faces
            .iter()
            .flat_map(|f| f.vertices.map(|i| i as u32))
            .collect(),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_binary_cube() {
        let cube = super::super::tests::cube();
        let tris: Vec<stl_io::Triangle> = cube
            .indices
            .chunks_exact(3)
            .map(|t| stl_io::Triangle {
                normal: stl_io::Normal::new([0.0; 3]),
                vertices: [0, 1, 2].map(|k| stl_io::Vertex::new(cube.positions[t[k] as usize])),
            })
            .collect();
        let mut buf = Vec::new();
        stl_io::write_stl(&mut buf, tris.iter()).unwrap();
        let mesh = load_from(&mut std::io::Cursor::new(buf)).unwrap();
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.positions.len(), 8);
    }

    #[test]
    fn reads_ascii() {
        let src = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
        let mesh = load_from(&mut std::io::Cursor::new(src.as_bytes())).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
    }
}
