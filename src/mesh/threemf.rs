//! Leitor mínimo de 3MF: malhas, componentes (inclusive em outros arquivos .model,
//! como no Bambu/Prusa) e transformações do <build>.

use super::Mesh;
use glam::{Mat4, Vec3};
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::Path;

#[derive(Default)]
struct Object {
    mesh: Mesh,
    components: Vec<(String, String, Mat4)>, // (arquivo, id, transform)
}

type Key = (String, String); // (arquivo .model, id do objeto)

pub fn load(path: &Path) -> Result<Mesh, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    load_from(std::io::BufReader::new(file))
}

pub fn load_from<R: Read + Seek>(reader: R) -> Result<Mesh, String> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| format!("3MF inválido: {e}"))?;
    let names: Vec<String> = zip.file_names().filter_map(|r| r.ok().map(|s| s.into_owned())).collect();

    let root = root_model_path(&mut zip).unwrap_or_else(|| "/3D/3dmodel.model".to_string());

    let mut objects: HashMap<Key, Object> = HashMap::new();
    let mut build: Vec<(String, Mat4)> = Vec::new();
    for name in names.iter().filter(|n| n.to_lowercase().ends_with(".model")) {
        let file = normalize(name);
        let xml = read_text(&mut zip, name)?;
        let is_root = file == root;
        parse_model(&xml, &file, &mut objects, if is_root { Some(&mut build) } else { None })?;
    }

    let mut out = Mesh::default();
    if build.is_empty() {
        // Sem <build>: mostra todos os objetos com malha do arquivo raiz.
        for ((f, id), _) in objects.iter().filter(|(k, _)| k.0 == root) {
            flatten(&objects, f, id, Mat4::IDENTITY, 0, &mut out);
        }
    } else {
        for (id, m) in &build {
            flatten(&objects, &root, id, *m, 0, &mut out);
        }
    }
    super::weld(&mut out);
    Ok(out)
}

fn flatten(objects: &HashMap<Key, Object>, file: &str, id: &str, m: Mat4, depth: u32, out: &mut Mesh) {
    if depth > 16 {
        return;
    }
    let Some(obj) = objects.get(&(file.to_string(), id.to_string())) else { return };
    if !obj.mesh.indices.is_empty() {
        let part = Mesh {
            positions: obj.mesh.positions.iter().map(|p| m.transform_point3(Vec3::from(*p)).to_array()).collect(),
            indices: obj.mesh.indices.clone(),
        };
        out.append(&part);
    }
    for (cfile, cid, cm) in &obj.components {
        flatten(objects, cfile, cid, m * *cm, depth + 1, out);
    }
}

fn normalize(name: &str) -> String {
    format!("/{}", name.trim_start_matches('/'))
}

fn read_text<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Result<String, String> {
    let mut s = String::new();
    zip.by_name(name)
        .map_err(|e| e.to_string())?
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s)
}

fn root_model_path<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Option<String> {
    let xml = read_text(zip, "_rels/.rels").ok()?;
    let mut reader = quick_xml::Reader::from_str(&xml);
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "Relationship" => {
                let attrs = attrs(&e);
                if attrs.get("Type").is_some_and(|t| t.ends_with("/3dmodel")) {
                    return attrs.get("Target").map(|t| normalize(t));
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

fn attrs(e: &BytesStart) -> HashMap<String, String> {
    e.attributes()
        .flatten()
        .map(|a| {
            let key = a.key.local_name().as_ref().to_string();
            let val = a.value.to_string();
            (key, val)
        })
        .collect()
}

fn parse_transform(s: Option<&String>) -> Mat4 {
    let Some(s) = s else { return Mat4::IDENTITY };
    let v: Vec<f32> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() != 12 {
        return Mat4::IDENTITY;
    }
    Mat4::from_cols_array(&[
        v[0], v[1], v[2], 0.0, v[3], v[4], v[5], 0.0, v[6], v[7], v[8], 0.0, v[9], v[10], v[11], 1.0,
    ])
}

fn num(a: &HashMap<String, String>, k: &str) -> f32 {
    a.get(k).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

fn parse_model(
    xml: &str,
    file: &str,
    objects: &mut HashMap<Key, Object>,
    mut build: Option<&mut Vec<(String, Mat4)>>,
) -> Result<(), String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut current: Option<(String, Object)> = None;
    let mut in_build = false;
    loop {
        let ev = reader.read_event().map_err(|e| format!("3MF: XML inválido: {e}"))?;
        let (e, empty) = match &ev {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                match e.local_name().as_ref() {
                    "object" => {
                        if let Some((id, obj)) = current.take() {
                            objects.insert((file.to_string(), id), obj);
                        }
                    }
                    "build" => in_build = false,
                    _ => {}
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        match e.local_name().as_ref() {
            "object" => {
                let id = attrs(e).remove("id").unwrap_or_default();
                if empty {
                    objects.insert((file.to_string(), id), Object::default());
                } else {
                    current = Some((id, Object::default()));
                }
            }
            "vertex" => {
                if let Some((_, obj)) = &mut current {
                    let a = attrs(e);
                    obj.mesh.positions.push([num(&a, "x"), num(&a, "y"), num(&a, "z")]);
                }
            }
            "triangle" => {
                if let Some((_, obj)) = &mut current {
                    let a = attrs(e);
                    let n = obj.mesh.positions.len() as u32;
                    let tri: Option<Vec<u32>> =
                        ["v1", "v2", "v3"].iter().map(|k| a.get(*k).and_then(|v| v.parse().ok())).collect();
                    if let Some(t) = tri.filter(|t| t.iter().all(|&i| i < n)) {
                        obj.mesh.indices.extend(t);
                    }
                }
            }
            "component" => {
                if let Some((_, obj)) = &mut current {
                    let a = attrs(e);
                    let cfile = a.get("path").map(|p| normalize(p)).unwrap_or_else(|| file.to_string());
                    let cid = a.get("objectid").cloned().unwrap_or_default();
                    obj.components.push((cfile, cid, parse_transform(a.get("transform"))));
                }
            }
            "build" => in_build = !empty,
            "item" if in_build => {
                if let Some(b) = build.as_deref_mut() {
                    let a = attrs(e);
                    if a.get("printable").map(String::as_str) != Some("0") {
                        let id = a.get("objectid").cloned().unwrap_or_default();
                        b.push((id, parse_transform(a.get("transform"))));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_3mf(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            for (name, content) in files {
                w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                w.write_all(content.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    const RELS: &str = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#;

    #[test]
    fn reads_mesh_with_build_transform() {
        let model = r#"<?xml version="1.0"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources><object id="1" type="model"><mesh>
  <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
  <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
 </mesh></object></resources>
 <build><item objectid="1" transform="1 0 0 0 1 0 0 0 1 10 20 30"/></build>
</model>"#;
        let data = make_3mf(&[("_rels/.rels", RELS), ("3D/3dmodel.model", model)]);
        let mesh = load_from(std::io::Cursor::new(data)).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.positions[1], [11.0, 20.0, 30.0]);
    }

    #[test]
    fn reads_components_in_other_file() {
        let root = r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/1015/06">
 <resources><object id="2" type="model"><components>
   <component p:path="/3D/Objects/object_1.model" objectid="1" transform="2 0 0 0 2 0 0 0 2 0 0 0"/>
 </components></object></resources>
 <build><item objectid="2"/></build></model>"#;
        let part = r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>
 <object id="1" type="model"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
 <triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources></model>"#;
        let data = make_3mf(&[("_rels/.rels", RELS), ("3D/3dmodel.model", root), ("3D/Objects/object_1.model", part)]);
        let mesh = load_from(std::io::Cursor::new(data)).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.positions[1], [2.0, 0.0, 0.0]);
    }
}
