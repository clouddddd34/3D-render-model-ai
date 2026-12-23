//! Read-only geometry checks for Studio and Skeuos single-primitive GLBs.
use crate::topology::{Topology, analyze};
use serde::{Deserialize, Serialize};
use serde_json::Value;
mod cleanup;
mod refine;
pub use refine::face;
pub(crate) use refine::{assembly_views, construct};
mod repair;
mod rig;
pub use cleanup::keep_largest;
pub use refine::{
    Brush, Camera, Operation, RefineOptions, Review, SharedReference, ViewAngle, refine_glb,
    refine_with_view, refine_with_views, review,
};
pub use repair::{RepairOptions, repair_glb};
pub use rig::Rig;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Generation {
    pub grid: u32,
    pub seed: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshReport {
    pub vertices: usize,
    pub triangles: usize,
    pub degenerate_triangles: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<Generation>,
    // Assets saved before the topology pass can still be opened.
    #[serde(default)]
    pub quality: Option<Quality>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quality {
    #[serde(default)]
    pub defects: Option<Defects>,
    pub components: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub winding_conflicts: usize,
    pub texture_issue: Option<String>,
    pub texture_present: bool,
    #[serde(default)]
    pub refined_texture: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additional_view: Option<ViewAngle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_views: Vec<ViewAngle>,
    pub cleanup_blocked: Option<String>,
    pub removable_triangles: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Defects {
    pub open: Vec<[u32; 2]>,
    pub multiple: Vec<[u32; 2]>,
    pub winding: Vec<[u32; 2]>,
    pub truncated: bool,
}

type Check<T> = Result<T, &'static str>;

fn word(data: &[u8], at: usize) -> Check<usize> {
    let bytes = data
        .get(at..)
        .and_then(|b| b.get(..4))
        .ok_or("Truncated GLB")?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
}

fn size(v: &Value) -> Check<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("Invalid GLB integer")
}

fn field(v: &Value, key: &str, default: usize) -> Check<usize> {
    v.get(key).map(size).unwrap_or(Ok(default))
}

fn chunk<'a>(data: &mut &'a [u8], kind: &[u8; 4]) -> Check<&'a [u8]> {
    let n = word(data, 0)?;
    if n % 4 != 0 || data.get(4..8) != Some(kind) || n > data.len() - 8 {
        return Err("Invalid GLB chunk");
    }
    let (part, rest) = data[8..].split_at(n);
    *data = rest;
    Ok(part)
}

struct Stream<'a> {
    data: &'a [u8],
    stride: usize,
    count: usize,
    width: usize,
}

fn view<'a>(v: &Value, bin: &'a [u8]) -> Check<&'a [u8]> {
    if v["buffer"] != 0 {
        return Err("Expected embedded buffer");
    }
    let start = field(v, "byteOffset", 0)?;
    let len = size(&v["byteLength"])?;
    bin.get(start..)
        .and_then(|b| b.get(..len))
        .ok_or("Invalid geometry range")
}

fn stream<'a>(doc: &Value, bin: &'a [u8], id: &Value, kind: &str) -> Check<Stream<'a>> {
    let a = &doc["accessors"][size(id)?];
    let width = match (kind, size(&a["componentType"])?) {
        ("VEC3", 5126) => 12,
        ("VEC2", 5126) => 8,
        ("SCALAR", 5121) => 1,
        ("SCALAR", 5123) => 2,
        ("SCALAR", 5125) => 4,
        _ => return Err("Unsupported geometry accessor"),
    };
    if a["type"] != kind || a.get("sparse").is_some() || a["normalized"] == true {
        return Err("Unsupported geometry accessor");
    }
    let v = &doc["bufferViews"][size(&a["bufferView"])?];
    let offset = field(a, "byteOffset", 0)?;
    let data = view(v, bin)?
        .get(offset..)
        .ok_or("Invalid accessor offset")?;
    let stride = field(v, "byteStride", width)?;
    let count = size(&a["count"])?;
    if count == 0
        || !(width..=252).contains(&stride)
        || (v.get("byteStride").is_some() && (kind == "SCALAR" || stride % 4 != 0))
        || data.len() < width
        || count - 1 > (data.len() - width) / stride
    {
        return Err("Invalid geometry count or stride");
    }
    Ok(Stream {
        data,
        stride,
        count,
        width,
    })
}

struct Analysis<'a> {
    doc: Value,
    bin: &'a [u8],
    faces: Vec<[u32; 3]>,
    points: Vec<[f32; 3]>,
    topology: Topology,
    report: MeshReport,
    blocked: Option<&'static str>,
}

pub fn inspect_glb(bytes: &[u8]) -> Check<MeshReport> {
    Ok(read(bytes)?.report)
}

/// Studio copies a single file into its library. Never follow linked resources.
pub fn inspect_embedded_glb(bytes: &[u8]) -> Check<MeshReport> {
    let analysis = read(bytes)?;
    for key in ["buffers", "images"] {
        if let Some(items) = analysis.doc.get(key) {
            let items = items.as_array().ok_or("Invalid GLB resource list")?;
            if items.iter().any(|item| item.get("uri").is_some()) {
                return Err("Embed all buffers and images in the GLB binary chunk");
            }
        }
    }
    Ok(analysis.report)
}

fn read(bytes: &[u8]) -> Check<Analysis<'_>> {
    if !bytes.starts_with(b"glTF") || word(bytes, 4)? != 2 || word(bytes, 8)? != bytes.len() {
        return Err("Invalid GLB header");
    }
    let mut rest = &bytes[12..];
    let doc: Value =
        serde_json::from_slice(chunk(&mut rest, b"JSON")?).map_err(|_| "Invalid GLB JSON")?;
    let bin = chunk(&mut rest, b"BIN\0")?
        .get(..size(&doc["buffers"][0]["byteLength"])?)
        .ok_or("Truncated GLB buffer")?;
    let prim = &doc["meshes"][0]["primitives"];
    if doc["meshes"].as_array().map(Vec::len) != Some(1)
        || prim.as_array().map(Vec::len) != Some(1)
        || field(&prim[0], "mode", 4)? != 4
    {
        return Err("Expected a single triangle mesh");
    }
    let prim = &prim[0];
    let pos = stream(&doc, bin, &prim["attributes"]["POSITION"], "VEC3")?;
    let idx = stream(&doc, bin, &prim["indices"], "SCALAR")?;
    if idx.count % 3 != 0 {
        return Err("Incomplete triangle");
    }
    let mut points = Vec::with_capacity(pos.count);
    for i in 0..pos.count {
        let mut p = [0.; 3];
        for (k, x) in p.iter_mut().enumerate() {
            *x = f32::from_bits(word(pos.data, i * pos.stride + 4 * k)? as u32);
            if !x.is_finite() {
                return Err("Non-finite vertex position");
            }
        }
        points.push(p);
    }
    let mut faces = Vec::with_capacity(idx.count / 3);
    for t in 0..idx.count / 3 {
        let mut face = [0; 3];
        for (k, v) in face.iter_mut().enumerate() {
            let start = (3 * t + k) * idx.stride;
            let mut buf = [0; 4];
            buf[..idx.width].copy_from_slice(&idx.data[start..start + idx.width]);
            *v = u32::from_le_bytes(buf);
            if *v as usize >= pos.count {
                return Err("Mesh index out of range");
            }
        }
        faces.push(face);
    }
    let topology = analyze(&points, &faces);
    let texture = check_texture(&doc, bin, prim, pos.count);
    let blocked = if texture.is_err() {
        Some("Resolve texture issues before cleanup.")
    } else if !cleanup::supported(&doc, bin, pos.count, idx.count) {
        Some("Cleanup requires a supported Studio or Skeuos mesh layout.")
    } else if topology.components == 1 {
        Some("Already one connected part.")
    } else {
        None
    };
    let mut defects = Defects {
        truncated: topology.defects.len() > 4096,
        ..Default::default()
    };
    for &(edge, count) in topology.defects.iter().take(4096) {
        match count {
            1 => defects.open.push(edge),
            2 => defects.winding.push(edge),
            _ => defects.multiple.push(edge),
        }
    }
    let quality = Quality {
        defects: Some(defects),
        components: topology.components,
        boundary_edges: topology.boundary,
        non_manifold_edges: topology.non_manifold,
        winding_conflicts: topology.winding,
        texture_issue: texture.err().map(String::from),
        texture_present: texture.unwrap_or(false),
        refined_texture: doc["asset"]["extras"]["skeuosTexture"] == true,
        additional_views: serde_json::from_value(doc["asset"]["extras"]["skeuosViews"].clone())
            .unwrap_or_default(),
        additional_view: serde_json::from_value(doc["asset"]["extras"]["skeuosView"].clone()).ok(),
        cleanup_blocked: blocked.map(String::from),
        removable_triangles: topology.removed,
    };
    let report = MeshReport {
        generation: serde_json::from_value(doc["asset"]["extras"]["creator3d"].clone()).ok(),
        vertices: pos.count,
        triangles: idx.count / 3,
        degenerate_triangles: topology.degenerate,
        quality: Some(quality),
    };
    Ok(Analysis {
        doc,
        bin,
        faces,
        points,
        topology,
        report,
        blocked,
    })
}

// Studio currently uses one embedded base-color image on TEXCOORD_0.
// A bad texture is diagnostic information, never a reason to lose the model.
fn check_texture(doc: &Value, bin: &[u8], p: &Value, vertices: usize) -> Check<bool> {
    let uv = p["attributes"].get("TEXCOORD_0");
    if let Some(id) = uv {
        let s = stream(doc, bin, id, "VEC2").map_err(|_| "Unsupported or invalid UV data")?;
        if s.count != vertices {
            return Err("UV and vertex counts differ");
        }
        for i in 0..s.count {
            for offset in [0, 4] {
                if !f32::from_bits(word(s.data, i * s.stride + offset)? as u32).is_finite() {
                    return Err("Non-finite UV coordinates");
                }
            }
        }
    }
    let material = match p.get("material") {
        None => &Value::Null,
        Some(id) => doc["materials"].get(size(id)?).ok_or("Missing material")?,
    };
    let Some(binding) = material["pbrMetallicRoughness"].get("baseColorTexture") else {
        return if doc["asset"]["generator"] == "Creator3D" {
            Err("Missing Studio base color texture")
        } else {
            Ok(false)
        };
    };
    if uv.is_none() || field(binding, "texCoord", 0)? != 0 {
        return Err("Missing or unsupported UV set");
    }
    let tex = &doc["textures"][size(&binding["index"])?];
    let img = &doc["images"][size(&tex["source"]).map_err(|_| "Missing texture source")?];
    let data = view(
        &doc["bufferViews"][size(&img["bufferView"]).map_err(|_| "Missing embedded image")?],
        bin,
    )
    .map_err(|_| "Invalid image range")?;
    match img["mimeType"].as_str() {
        Some("image/png") if data.starts_with(b"\x89PNG\r\n\x1a\n") => Ok(true),
        Some("image/jpeg") if data.starts_with(&[255, 216, 255]) => Ok(true),
        _ => Err("Invalid or unsupported image header"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_interleaved_positions_with_separate_indices() {
        let mut bin = vec![0u8; 108];
        bin[32..36].copy_from_slice(&1f32.to_le_bytes());
        bin[68..72].copy_from_slice(&1f32.to_le_bytes());
        bin[100] = 1;
        bin[104] = 2;
        let mut json = serde_json::json!({
            "asset":{"version":"2.0"},
            "buffers":[{"byteLength":108}],
            "bufferViews":[{"buffer":0,"byteLength":96,"byteStride":32},
                           {"buffer":0,"byteOffset":96,"byteLength":12}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},
                         {"bufferView":1,"componentType":5125,"count":3,"type":"SCALAR"}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}]
        })
        .to_string()
        .into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let mut glb = b"glTF".to_vec();
        glb.extend(2u32.to_le_bytes());
        glb.extend(((28 + json.len() + bin.len()) as u32).to_le_bytes());
        for (kind, data) in [(b"JSON", json), (b"BIN\0", bin)] {
            glb.extend((data.len() as u32).to_le_bytes());
            glb.extend(kind);
            glb.extend(data);
        }
        let report = inspect_glb(&glb).unwrap();
        assert_eq!(
            (
                report.vertices,
                report.triangles,
                report.degenerate_triangles
            ),
            (3, 1, 0)
        );
    }
    #[test]
    fn inspect_and_reject_corruption() {
        let p: crate::Part = serde_json::from_str(include_str!("../examples/collar.json")).unwrap();
        let mesh = p.build().unwrap();
        let mut bytes = mesh.glb();
        let r = inspect_glb(&bytes).unwrap();
        assert_eq!((r.triangles, r.degenerate_triangles), (2112, 0));
        for end in 0..bytes.len() {
            assert!(inspect_glb(&bytes[..end]).is_err());
        }
        let start = 28 + word(&bytes, 12).unwrap();
        let ix = start + 12 * mesh.positions.len();
        bytes[ix..ix + 12].fill(0);
        assert_eq!(inspect_glb(&bytes).unwrap().degenerate_triangles, 1);
        bytes[ix..ix + 4].fill(255);
        assert_eq!(inspect_glb(&bytes).unwrap_err(), "Mesh index out of range");
        bytes[start..start + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(
            inspect_glb(&bytes).unwrap_err(),
            "Non-finite vertex position"
        );
    }
}
mod math;
