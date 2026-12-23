use super::{Check, read, view};
use serde_json::{Value, json};

// Restrict rewriting to the two layouts we produce. Inspection is more general.
pub(super) fn supported(doc: &Value, bin: &[u8], vertices: usize, indices: usize) -> bool {
    let textured = match doc["asset"]["generator"].as_str() {
        Some("Creator3D") => true,
        Some("Skeuos" | "Creator3D Geometry") => false,
        _ => return false,
    };
    let views = &doc["bufferViews"];
    let a = &doc["accessors"];
    let p = &doc["meshes"][0]["primitives"][0];
    let stride = if textured { 32 } else { 12 };
    let ix = if textured { 3 } else { 1 };
    let layout = if textured {
        p["attributes"] == json!({"POSITION":0,"NORMAL":1,"TEXCOORD_0":2})
            && p["material"] == 0
            && doc["images"][0]["bufferView"] == 2
            && doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"] == 0
            && doc["textures"][0]["source"] == 0
            && a[1]["byteOffset"] == 12
            && a[1]["type"] == "VEC3"
            && a[2]["byteOffset"] == 24
            && a[2]["type"] == "VEC2"
    } else {
        p["attributes"] == json!({"POSITION":0}) && p.get("material").is_none()
    };
    layout
        && doc["nodes"] == json!([{"mesh":0}])
        && doc["scenes"] == json!([{"nodes":[0]}])
        && doc.get("extensionsUsed").is_none()
        && doc.get("animations").is_none()
        && p.get("targets").is_none()
        && p.get("extensions").is_none()
        && doc["buffers"].as_array().map(Vec::len) == Some(1)
        && views.as_array().map(Vec::len) == Some(if textured { 3 } else { 2 })
        && a.as_array().map(Vec::len) == Some(ix + 1)
        && a[0].get("byteOffset").is_none_or(|v| v == 0)
        && (0..ix).all(|i| {
            a[i]["count"] == vertices
                && a[i]["componentType"] == 5126
                && a[i]["bufferView"] == 0
                && a[i].get("sparse").is_none()
        })
        && a[ix]["bufferView"] == 1
        && a[ix]["componentType"] == 5125
        && p["indices"] == ix
        && a[ix].get("byteOffset").is_none_or(|v| v == 0)
        && views[0]
            .get("byteStride")
            .map_or(12, |v| v.as_u64().unwrap_or(0))
            == stride
        && view(&views[0], bin).is_ok_and(|v| v.len() == vertices * stride as usize)
        && view(&views[1], bin).is_ok_and(|v| v.len() == indices * 4)
}

pub fn keep_largest(bytes: &[u8]) -> Check<(Vec<u8>, usize)> {
    let analysis = read(bytes)?;
    if let Some(reason) = analysis.blocked {
        return Err(reason);
    }
    let doc = analysis.doc;
    let views = &doc["bufferViews"];
    let vertices = view(&views[0], analysis.bin)?;
    let stride = vertices.len() / analysis.report.vertices;
    let image = if stride == 32 {
        Some(view(&views[2], analysis.bin)?)
    } else {
        None
    };
    let mut packed = Vec::new();
    let mut indices = Vec::new();
    let mut remap = vec![u32::MAX; analysis.report.vertices];
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for (face, label) in analysis.faces.into_iter().zip(analysis.topology.labels) {
        if label != analysis.topology.largest {
            continue;
        }
        for original in face {
            let i = original as usize;
            if remap[i] == u32::MAX {
                remap[i] = (packed.len() / stride) as u32;
                let v = &vertices[i * stride..(i + 1) * stride];
                for (axis, b) in v[..12].chunks_exact(4).enumerate() {
                    let x = f32::from_le_bytes(b.try_into().unwrap());
                    min[axis] = min[axis].min(x);
                    max[axis] = max[axis].max(x);
                }
                packed.extend(v);
            }
            indices.extend(remap[i].to_le_bytes());
        }
    }
    let output = pack(doc, packed, indices, image, min, max)?;
    Ok((output, analysis.topology.removed))
}

pub(super) fn pack(
    mut doc: Value,
    mut packed: Vec<u8>,
    indices: Vec<u8>,
    image: Option<&[u8]>,
    min: [f32; 3],
    max: [f32; 3],
) -> Check<Vec<u8>> {
    let stride = if image.is_some() { 32 } else { 12 };
    let ix = if image.is_some() { 3 } else { 1 };
    for i in 0..ix {
        doc["accessors"][i]["count"] = json!(packed.len() / stride);
    }
    doc["accessors"][0]["min"] = json!(min);
    doc["accessors"][0]["max"] = json!(max);
    doc["accessors"][ix]["count"] = json!(indices.len() / 4);
    doc["bufferViews"][0]["byteOffset"] = json!(0);
    doc["bufferViews"][0]["byteLength"] = json!(packed.len());
    doc["bufferViews"][1]["byteOffset"] = json!(packed.len());
    doc["bufferViews"][1]["byteLength"] = json!(indices.len());
    packed.extend(indices);
    if let Some(img) = image {
        doc["bufferViews"][2]["byteOffset"] = json!(packed.len());
        doc["bufferViews"][2]["byteLength"] = json!(img.len());
        packed.extend(img);
    }
    encode(doc, packed)
}

pub(super) fn encode(mut doc: Value, mut packed: Vec<u8>) -> Check<Vec<u8>> {
    doc["buffers"][0]["byteLength"] = json!(packed.len());
    let mut metadata = serde_json::to_vec(&doc).map_err(|_| "Invalid output metadata")?;
    metadata.resize(metadata.len().next_multiple_of(4), b' ');
    packed.resize(packed.len().next_multiple_of(4), 0);
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(
        u32::try_from(28 + metadata.len() + packed.len())
            .map_err(|_| "GLB too large")?
            .to_le_bytes(),
    );
    for (kind, data) in [(b"JSON", metadata), (b"BIN\0", packed)] {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(kind);
        out.extend(data);
    }
    Ok(out)
}
