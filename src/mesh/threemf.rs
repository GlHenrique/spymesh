//! Leitor mínimo de 3MF: malhas, componentes (inclusive em outros arquivos .model,
//! como no Bambu/Prusa) e transformações do <build>.
//!
//! Cores: as do padrão 3MF (<basematerials> e <colorgroup>) e as do Bambu Studio /
//! OrcaSlicer (filamento de cada peça e pintura). Texturas não são lidas.

use super::{paint, Color, Mesh, Patch, NO_COLOR};
use glam::{Mat4, Vec3};
use quick_xml::events::{BytesStart, Event};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::path::Path;

#[derive(Default)]
struct Object {
    mesh: Mesh,
    components: Vec<(String, String, Mat4)>, // (arquivo, id, transform)
    paint: Vec<(u32, Box<str>)>,             // (triângulo, `paint_color`)
}

/// Volumes auxiliares do fatiador: recortam outras peças ou mudam configurações de uma
/// região, mas não são impressos.
const HELPER_PARTS: &[&str] = &["negative_part", "modifier_part", "support_blocker", "support_enforcer"];

/// Filamentos e tipos de peça do projeto (Bambu Studio / OrcaSlicer).
#[derive(Default)]
struct Filaments {
    colors: Vec<Color>,
    objects: HashMap<String, usize>,         // objeto do <build> → filamento (a partir de 1)
    parts: HashMap<(String, String), usize>, // (objeto, peça) → filamento
    hidden: HashSet<(String, String)>,       // peças que não são impressas: não são desenhadas
}

impl Filaments {
    fn read<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Self {
        let mut out = Self::default();
        if let Ok(json) = read_text(zip, "Metadata/project_settings.config") {
            let json: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            if let Some(list) = json["filament_colour"].as_array() {
                out.colors = list.iter().map(|c| c.as_str().and_then(parse_color).unwrap_or(NO_COLOR)).collect();
            }
        }
        if let Ok(xml) = read_text(zip, "Metadata/model_settings.config") {
            out.read_parts(&xml);
        }
        out
    }

    fn read_parts(&mut self, xml: &str) {
        let mut reader = quick_xml::Reader::from_str(xml);
        let (mut object, mut part) = (None, None);
        while let Ok(ev) = reader.read_event() {
            match &ev {
                Event::Start(e) if e.local_name().as_ref() == "object" => object = attrs(e).remove("id"),
                Event::Start(e) if e.local_name().as_ref() == "part" => {
                    let mut a = attrs(e);
                    part = a.remove("id");
                    if a.get("subtype").is_some_and(|t| HELPER_PARTS.contains(&t.as_str()))
                        && let (Some(object), Some(part)) = (&object, &part)
                    {
                        self.hidden.insert((object.clone(), part.clone()));
                    }
                }
                Event::End(e) if e.local_name().as_ref() == "object" => object = None,
                Event::End(e) if e.local_name().as_ref() == "part" => part = None,
                Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "metadata" => {
                    let a = attrs(e);
                    if a.get("key").map(String::as_str) != Some("extruder") {
                        continue;
                    }
                    // 0 = herda (a peça do objeto, o objeto do primeiro filamento).
                    let n = a.get("value").and_then(|v| v.parse().ok()).filter(|&n| n > 0);
                    if let (Some(object), Some(n)) = (&object, n) {
                        match &part {
                            Some(part) => self.parts.insert((object.clone(), part.clone()), n),
                            None => self.objects.insert(object.clone(), n),
                        };
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
    }

    fn color(&self, filament: usize) -> Color {
        filament.checked_sub(1).and_then(|i| self.colors.get(i)).copied().unwrap_or(NO_COLOR)
    }

    /// Aplica a cor da peça e, por cima, a pintura.
    fn apply(&self, object: &str, part: &str, paint: &[(u32, Box<str>)], mesh: &mut Mesh) {
        if self.colors.is_empty() {
            return;
        }
        let key = (object.to_string(), part.to_string());
        let own = self.parts.get(&key).or_else(|| self.objects.get(object)).copied().unwrap_or(1);
        let base = self.color(own);
        mesh.colors = vec![[base; 3]; mesh.triangle_count()];
        for (tri, text) in paint {
            let Some(leaves) = paint::decode(text) else { continue };
            let mut patches = leaves.into_iter().map(|(corners, filament)| Patch {
                corners,
                color: if filament == 0 { base } else { self.color(filament as usize) },
            });
            if patches.len() == 1 {
                mesh.colors[*tri as usize] = [patches.next().unwrap().color; 3];
            } else {
                mesh.patches.insert(*tri, patches.collect());
            }
        }
    }
}

/// "#RRGGBB" ou "#RRGGBBAA". A transparência é ignorada: tudo é desenhado opaco.
fn parse_color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?, 255])
}

type Key = (String, String); // (arquivo .model, id do objeto)

pub fn load(path: &Path) -> Result<Mesh, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    load_from(std::io::BufReader::new(file))
}

pub fn load_from<R: Read + Seek>(reader: R) -> Result<Mesh, String> {
    let mut zip = zip::ZipArchive::new(reader).map_err(super::invalid)?;
    let names: Vec<String> = zip.file_names().filter_map(|r| r.ok().map(|s| s.into_owned())).collect();

    let root = root_model_path(&mut zip).unwrap_or_else(|| "/3D/3dmodel.model".to_string());

    let filaments = Filaments::read(&mut zip);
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
            flatten(&objects, &filaments, id, (f, id), Mat4::IDENTITY, 0, &mut out);
        }
    } else {
        for (id, m) in &build {
            flatten(&objects, &filaments, id, (&root, id), *m, 0, &mut out);
        }
    }
    super::weld(&mut out);
    Ok(out)
}

/// `top` é o objeto do <build>, de onde vêm os filamentos das peças.
fn flatten(
    objects: &HashMap<Key, Object>,
    filaments: &Filaments,
    top: &str,
    (file, id): (&str, &str),
    m: Mat4,
    depth: u32,
    out: &mut Mesh,
) {
    if depth > 16 || filaments.hidden.contains(&(top.to_string(), id.to_string())) {
        return;
    }
    let Some(obj) = objects.get(&(file.to_string(), id.to_string())) else { return };
    if !obj.mesh.indices.is_empty() {
        let mut part = Mesh {
            positions: obj.mesh.positions.iter().map(|p| m.transform_point3(Vec3::from(*p)).to_array()).collect(),
            indices: obj.mesh.indices.clone(),
            colors: obj.mesh.colors.clone(),
            ..Default::default()
        };
        filaments.apply(top, id, &obj.paint, &mut part);
        out.append(&part);
    }
    for (cfile, cid, cm) in &obj.components {
        flatten(objects, filaments, top, (cfile, cid), m * *cm, depth + 1, out);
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

fn group_color(groups: &HashMap<String, Vec<Color>>, id: Option<&String>, index: Option<&String>) -> Option<Color> {
    groups.get(id?)?.get(index?.parse::<usize>().ok()?).copied()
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
    // Cores do padrão 3MF: id do grupo → cores. Sempre vêm antes dos objetos que as usam.
    let mut groups: HashMap<String, Vec<Color>> = HashMap::new();
    let mut group = String::new();
    let mut default_color = NO_COLOR; // a do objeto, para triângulos sem cor própria
    loop {
        let ev = reader.read_event().map_err(super::invalid)?;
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
            "basematerials" | "colorgroup" => {
                group = attrs(e).remove("id").unwrap_or_default();
                groups.insert(group.clone(), Vec::new());
            }
            tag @ ("base" | "color") => {
                let a = attrs(e);
                let value = a.get(if tag == "base" { "displaycolor" } else { "color" });
                if let Some(colors) = groups.get_mut(&group) {
                    colors.push(value.and_then(|c| parse_color(c)).unwrap_or(NO_COLOR));
                }
            }
            "object" => {
                let mut a = attrs(e);
                default_color = group_color(&groups, a.get("pid"), a.get("pindex")).unwrap_or(NO_COLOR);
                let id = a.remove("id").unwrap_or_default();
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
                        let index = obj.mesh.triangle_count();
                        obj.mesh.indices.extend(t);
                        if let Some(p) = a.get("paint_color").filter(|p| !p.is_empty()) {
                            obj.paint.push((index as u32, p.as_str().into()));
                        }
                        let first = group_color(&groups, a.get("pid"), a.get("p1"));
                        let colors = match first {
                            Some(c) => [
                                c,
                                group_color(&groups, a.get("pid"), a.get("p2")).unwrap_or(c),
                                group_color(&groups, a.get("pid"), a.get("p3")).unwrap_or(c),
                            ],
                            None => [default_color; 3],
                        };
                        if colors != [NO_COLOR; 3] || !obj.mesh.colors.is_empty() {
                            obj.mesh.colors.resize(index, [NO_COLOR; 3]);
                            obj.mesh.colors.push(colors);
                        }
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

    const RED: Color = [255, 0, 0, 255];
    const GREEN: Color = [0, 255, 0, 255];
    const BLUE: Color = [0, 0, 255, 255];

    #[test]
    fn reads_standard_colors() {
        let model = r##"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02">
 <resources>
  <basematerials id="1"><base name="a" displaycolor="#FF0000"/><base name="b" displaycolor="#00FF00FF"/></basematerials>
  <m:colorgroup id="5"><m:color color="#0000FF"/><m:color color="#FF0000"/></m:colorgroup>
  <object id="2" type="model" pid="1" pindex="1"><mesh>
   <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
   <triangles><triangle v1="0" v2="1" v3="2"/><triangle v1="0" v2="1" v3="2" pid="1" p1="0"/><triangle v1="0" v2="1" v3="2" pid="5" p1="0" p2="1" p3="0"/></triangles>
  </mesh></object></resources>
 <build><item objectid="2"/></build></model>"##;
        let data = make_3mf(&[("_rels/.rels", RELS), ("3D/3dmodel.model", model)]);
        let mesh = load_from(std::io::Cursor::new(data)).unwrap();
        assert_eq!(mesh.colors, [[GREEN; 3], [RED; 3], [BLUE, RED, BLUE]]);
    }

    #[test]
    fn hides_helper_parts() {
        let model = r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>
 <object id="1" type="model"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
  <triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>
 <object id="2" type="model"><mesh><vertices><vertex x="0" y="0" z="9"/><vertex x="1" y="0" z="9"/><vertex x="0" y="1" z="9"/></vertices>
  <triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>
 <object id="3" type="model"><components><component objectid="1"/><component objectid="2"/></components></object>
 </resources><build><item objectid="3"/></build></model>"#;
        for (subtype, triangles) in [
            ("normal_part", 2),
            ("negative_part", 1),
            ("modifier_part", 1),
            ("support_blocker", 1),
            ("support_enforcer", 1),
        ] {
            let settings = format!(
                r#"<config><object id="3"><part id="1" subtype="normal_part"></part><part id="2" subtype="{subtype}"></part></object></config>"#
            );
            let data = make_3mf(&[("_rels/.rels", RELS), ("3D/3dmodel.model", model), ("Metadata/model_settings.config", &settings)]);
            let mesh = load_from(std::io::Cursor::new(data)).unwrap();
            assert_eq!(mesh.triangle_count(), triangles, "{subtype}");
        }
    }

    #[test]
    fn reads_bambu_filaments_and_paint() {
        let model = r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>
 <object id="1" type="model"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
  <triangles><triangle v1="0" v2="1" v3="2"/><triangle v1="0" v2="1" v3="2" paint_color="0C"/><triangle v1="0" v2="1" v3="2" paint_color="401"/></triangles></mesh></object>
 <object id="2" type="model"><components><component objectid="1"/></components></object>
 <object id="3" type="model"><components><component objectid="1"/></components></object>
 </resources><build><item objectid="2"/><item objectid="3"/></build></model>"#;
        let project = r##"{"filament_colour": ["#FF0000", "#00FF00", "#0000FF"]}"##;
        let settings = r#"<config>
 <object id="2"><metadata key="extruder" value="1"/><part id="1" subtype="normal_part"><metadata key="extruder" value="2"/></part></object>
 <object id="3"><metadata key="extruder" value="3"/><part id="1" subtype="normal_part"><metadata key="extruder" value="0"/></part></object>
</config>"#;
        let data = make_3mf(&[
            ("_rels/.rels", RELS),
            ("3D/3dmodel.model", model),
            ("Metadata/project_settings.config", project),
            ("Metadata/model_settings.config", settings),
        ]);
        let mesh = load_from(std::io::Cursor::new(data)).unwrap();
        // A mesma malha em dois objetos, cada um com seu filamento.
        assert_eq!((mesh.colors[0][0], mesh.colors[3][0]), (GREEN, BLUE));
        // Triângulo inteiro pintado com o filamento 3.
        assert_eq!((mesh.colors[1][0], mesh.colors[4][0]), (BLUE, BLUE));
        // Dividido em dois: metade com a cor da peça, metade com o filamento 1.
        let split = |f: u32| mesh.patches[&f].iter().map(|p| p.color).collect::<Vec<_>>();
        assert_eq!((split(2), split(5)), (vec![GREEN, RED], vec![BLUE, RED]));
    }
}
