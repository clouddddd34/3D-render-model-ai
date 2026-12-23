//! Opt-in stdio adapter. The host chooses one immutable input at launch.
//! Tool arguments never name files, execute scripts or commit a Studio edit.
use serde::Deserialize;
use serde_json::{Value, json};
use skeuos::{Part, RepairOptions, inspect_glb, repair_glb};
use std::io::{self, BufRead, Read, Write};

fn tools() -> Value {
    let flags = json!({"readOnlyHint":true,"openWorldHint":false});
    let mm = json!({"type":"number","minimum":0.02,"maximum":10000});
    let brush = json!({"type":"object","additionalProperties":false,"required":["camera","x","y","radius"],
        "properties":{"camera":{"enum":["front","positiveX","rear","negativeX"],"type":"string"},
        "x":{"type":"integer","minimum":0,"maximum":383},"y":{"type":"integer","minimum":0,"maximum":383},
        "radius":{"type":"number","minimum":1,"maximum":40,"description":"Surface distance as percent of model span"}}});
    json!({"tools":[
        {"name":"review_views","description":"Render four 384px clay views (front, +X, rear, -X). Optional brush highlights the connected region in teal. Use pixels from top left. Coral marks smaller parts. Returns model images.",
         "annotations":flags,"inputSchema":{"type":"object","properties":{"brush":brush},"additionalProperties":false}},
        {"name":"preview_region","description":"Preview a local edit in four images without saving. Fit needs host-provided matching front or rear and side images. fitSheet uses only --front with a front, left-facing profile and rear sheet. guidedHair uses the same sheet. Set detail to true for extra native before, after and displacement images. Strength is a fraction.",
         "annotations":flags,"inputSchema":{"type":"object","properties":{"brush":brush,"detail":{"type":"boolean"},"operation":{"type":"string","enum":["smooth","hair","guidedHair","define","inflate","sculpt","fit","fitSheet"]},"strength":{"type":"number","minimum":0.01,"maximum":1}},"required":["brush","operation","strength"],"additionalProperties":false}},
        {"name":"inspect_mesh","description":"Check the selected GLB. Counts alone cannot certify printability.",
         "annotations":flags,"inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
        {"name":"preview_repair","description":"Compare original and candidate mesh diagnostics in memory. No copy is saved. Openings may be intentional.",
         "annotations":flags,"inputSchema":{"type":"object","additionalProperties":false,
          "properties":{"fillHoles":{"type":"boolean"},"splitEdges":{"type":"boolean"}},"required":["fillHoles","splitEdges"]}},
        {"name":"design_ring","description":"Build and verify a separate hollow cylindrical part in memory. Return its reusable Skeuos recipe in millimeters.",
         "annotations":flags,"inputSchema":{"type":"object","additionalProperties":false,
          "properties":{"outerDiameter":mm,"boreDiameter":mm,"height":mm},"required":["outerDiameter","boreDiameter","height"]}}
    ]})
}

fn summary(bytes: &[u8]) -> Result<Value, &'static str> {
    let mut report = inspect_glb(bytes)?;
    if let Some(q) = report.quality.as_mut() {
        q.defects = None;
    }
    Ok(json!(report))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Ring {
    outer_diameter: f64,
    bore_diameter: f64,
    height: f64,
}

fn call(name: &str, args: Value, mesh: &[u8]) -> Result<Value, &'static str> {
    match name {
        "inspect_mesh" if args == json!({}) => summary(mesh),
        "preview_repair" => {
            if args.as_object().map(|v| v.len()) != Some(2) {
                return Err("Expected only fillHoles and splitEdges.");
            }
            let opts: RepairOptions = serde_json::from_value(args)
                .map_err(|_| "Expected boolean fillHoles and splitEdges.")?;
            let candidate = repair_glb(mesh, opts)?;
            Ok(json!({"before":summary(mesh)?,"after":summary(&candidate)?,"saved":false}))
        }
        "design_ring" => {
            let r: Ring = serde_json::from_value(args)
                .map_err(|_| "Supply exactly three dimensions in millimeters.")?;
            if ![r.outer_diameter, r.bore_diameter, r.height]
                .iter()
                .all(|n| (0.02..=10000.).contains(n))
            {
                return Err("Dimensions must be between 0.02 and 10000 mm.");
            }
            let section = |height: f64| json!({"height":height,"inner_radius":r.bore_diameter/2.,"outer_radius":r.outer_diameter/2.});
            let recipe = json!({"segments":96,"sections_mm":[section(0.),section(r.height)]});
            let part: Part = serde_json::from_value(recipe.clone()).map_err(|_| "Invalid part.")?;
            let result = part.build()?.glb();
            Ok(json!({"recipe":recipe,"inspection":summary(&result)?,"saved":false}))
        }
        _ => Err("Unknown tool or invalid arguments."),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    #[serde(default)]
    detail: bool,
    brush: skeuos::Brush,
    operation: skeuos::Operation,
    strength: f64,
}

fn visual(
    name: &str,
    args: Value,
    mesh: &[u8],
    images: &[(skeuos::Camera, Vec<u8>)],
) -> Result<Value, &'static str> {
    use skeuos::Operation;
    if !args.is_object() {
        return Err("Expected a tool argument object.");
    }
    let mut detail = false;
    let (brush, op, strength) = if name == "review_views" {
        let brush = if args == json!({}) {
            None
        } else if args.as_object().unwrap().len() == 1 && args.get("brush").is_some() {
            Some(serde_json::from_value(args["brush"].clone()).map_err(|_| "Invalid brush.")?)
        } else {
            return Err("Supply only an optional brush.");
        };
        (brush, Operation::Inspect, 1.)
    } else {
        let p: Preview =
            serde_json::from_value(args).map_err(|_| "Supply a brush, operation and strength.")?;
        if p.operation == Operation::Inspect {
            return Err("Choose an edit operation.");
        }
        detail = p.detail;
        (Some(p.brush), p.operation, p.strength)
    };
    let refs: Vec<_> = images.iter().map(|(c, b)| (*c, b.as_slice())).collect();
    let mut report = skeuos::review(mesh, brush, op, strength, &refs)?;
    let mut frames = std::mem::take(&mut report.images);
    let extra = [
        report.original_detail.take(),
        report.detail.take(),
        report.changes.take(),
    ];
    if detail {
        frames.extend(extra.into_iter().flatten());
    }
    let mut data = json!(report);
    data.as_object_mut().unwrap().remove("images");
    data["saved"] = false.into();
    data["order"] = json!(["front", "positiveX", "rear", "negativeX"]);
    if detail {
        data["order"] = json!([
            "front",
            "positiveX",
            "rear",
            "negativeX",
            "beforeDetail",
            "afterDetail",
            "movement"
        ]);
    }
    let mut content = vec![json!({"type":"text","text":data.to_string()})];
    for frame in frames {
        content.push(json!({"type":"image","mimeType":"image/png","data":frame}));
    }
    Ok(json!({"content":content,"isError":false}))
}

#[derive(Default)]
enum Session {
    #[default]
    New,
    Negotiated,
    Ready,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

impl Session {
    fn respond(
        &mut self,
        request: Value,
        mesh: &[u8],
        images: &[(skeuos::Camera, Vec<u8>)],
    ) -> Option<Value> {
        let id = &request["id"];
        if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
            return Some(error(&Value::Null, -32600, "Invalid request"));
        }
        let method = request["method"].as_str()?;
        if request.get("id").is_none() {
            if method == "notifications/initialized" && matches!(self, Self::Negotiated) {
                *self = Self::Ready;
            }
            return None;
        }
        if !id.is_string() && !id.is_i64() && !id.is_u64() {
            return Some(error(&Value::Null, -32600, "Invalid request id"));
        }
        let params = &request["params"];
        let result = match method {
            "initialize" if matches!(self, Self::New) => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Missing protocol version"));
                };
                let negotiated = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                    _ => "2025-11-25",
                };
                *self = Self::Negotiated;
                json!({"protocolVersion":negotiated,"capabilities":{"tools":{}},"serverInfo":{"name":"skeuos","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            _ if !matches!(self, Self::Ready) => {
                return Some(error(id, -32002, "Initialize the session first"));
            }
            "tools/list" => tools(),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                if !matches!(
                    name,
                    "inspect_mesh"
                        | "preview_repair"
                        | "design_ring"
                        | "review_views"
                        | "preview_region"
                ) {
                    return Some(error(id, -32602, "Unknown tool"));
                }
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if matches!(name, "review_views" | "preview_region") {
                    let result = visual(name, args, mesh, images).unwrap_or_else(
                        |e| json!({"content":[{"type":"text","text":e}],"isError":true}),
                    );
                    return Some(json!({"jsonrpc":"2.0","id":id,"result":result}));
                }
                let (text, failed) = match call(name, args, mesh) {
                    Ok(result) => (result.to_string(), false),
                    Err(reason) => (reason.to_string(), true),
                };
                json!({"content":[{"type":"text","text":text}],"isError":failed})
            }
            _ => return Some(error(id, -32601, "Unknown method")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub fn serve(
    path: &std::ffi::OsStr,
    flags: &[std::ffi::OsString],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut mesh = Vec::new();
    const LIMIT: u64 = 64 * 1024 * 1024;
    std::fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut mesh)?;
    if mesh.len() as u64 > LIMIT {
        return Err("The selected GLB exceeds 64 MiB.".into());
    }
    summary(&mesh)?;
    let mut images = vec![];
    for pair in flags.chunks_exact(2) {
        use skeuos::Camera;
        let camera = match pair[0].to_str() {
            Some("--front") => Camera::Front,
            Some("--rear") => Camera::Rear,
            Some("--positive-x") => Camera::PositiveX,
            Some("--negative-x") => Camera::NegativeX,
            _ => return Err("Unknown view option.".into()),
        };
        let mut data = Vec::new();
        std::fs::File::open(&pair[1])?
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut data)?;
        if data.len() > 16 * 1024 * 1024 || images.iter().any(|(c, _)| *c == camera) {
            return Err("Use one image per camera, up to 16 MiB each.".into());
        }
        images.push((camera, data));
    }
    let mut session = Session::New;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.by_ref().take(65537).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.len() > 65536 {
            return Err("MCP message exceeds 64 KiB.".into());
        }
        let reply = match serde_json::from_slice(&line) {
            Ok(req) => session.respond(req, &mesh, &images),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(msg) = reply {
            writeln!(output, "{msg}")?;
            output.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tool_arguments_cannot_choose_a_file_or_ignore_invalid_dimensions() {
        let mut a = json!({"outerDiameter":40,"boreDiameter":10,"height":6});
        let result = call("design_ring", a.clone(), &[]).unwrap();
        assert_eq!(result["inspection"]["quality"]["boundaryEdges"], 0);
        assert_eq!(result["recipe"]["sections_mm"][0]["outer_radius"], 20.);
        a["boreDiameter"] = json!(41);
        assert!(call("design_ring", a, &[]).is_err());
        assert!(call("inspect_mesh", json!({"path":"other.glb"}), &[]).is_err());
        assert!(
            call(
                "preview_repair",
                json!({"fillHoles":true,"splitEdges":true,"path":"a"}),
                &[]
            )
            .is_err()
        );
    }
    #[test]
    fn requires_handshake_and_ignores_notifications() {
        let mut s = Session::New;
        let list = json!({"jsonrpc":"2.0","id":4,"method":"tools/list"});
        assert!(
            s.respond(list.clone(), &[], &[])
                .unwrap()
                .get("error")
                .is_some()
        );
        let init = json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
        assert_eq!(
            s.respond(init, &[], &[]).unwrap()["result"]["protocolVersion"],
            "2025-06-18"
        );
        assert!(
            s.respond(
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                &[],
                &[]
            )
            .is_none()
        );
        assert_eq!(
            s.respond(list, &[], &[]).unwrap()["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
    }
}

#[test]
fn image_tools_restrict_inputs_and_return_only_previews() {
    let part: Part = serde_json::from_str(include_str!("../examples/collar.json")).unwrap();
    let mesh = part.build().unwrap().glb();
    for name in ["review_views", "preview_region"] {
        assert!(visual(name, json!({"path":"other.glb"}), &mesh, &[]).is_err());
    }
    let reply = visual("review_views", json!({}), &mesh, &[]).unwrap();
    let body = reply["content"].as_array().unwrap();
    assert_eq!(body.len(), 5);
    let summary: Value = serde_json::from_str(body[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(summary["saved"], false);
    assert!(summary.get("candidate").is_none());
    for image in &body[1..] {
        assert_eq!(image["mimeType"], "image/png");
    }
}

#[test]
fn preview_details_are_opt_in() {
    let part: Part = serde_json::from_str(include_str!("../examples/collar.json")).unwrap();
    let mesh = part.build().unwrap().glb();
    let mut args = json!({"brush":{"camera":"front","x":192,"y":192,"radius":12},"operation":"sculpt","strength":0.5});
    for count in [5, 8] {
        let reply = visual("preview_region", args.clone(), &mesh, &[]).unwrap();
        let body = reply["content"].as_array().unwrap();
        assert_eq!(body.len(), count);
        assert!(body[0]["text"].as_str().unwrap().len() < 1024);
        args["detail"] = true.into();
    }
}
