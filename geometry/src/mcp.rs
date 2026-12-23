//! Opt-in stdio adapter. The host chooses one immutable input at launch.
//! Tool arguments never name files, execute scripts or commit a Studio edit.
use serde::Deserialize;
use serde_json::{Value, json};
use skeuos::{Part, RepairOptions, inspect_glb, repair_glb};
use std::io::{self, BufRead, Read, Write};

mod draft;
fn tools(standalone: bool, shared: bool) -> Value {
    let flags = json!({"readOnlyHint":true,"openWorldHint":false});
    let mm = json!({"type":"number","minimum":0.02,"maximum":10000});
    let brush = json!({"type":"object","additionalProperties":false,"required":["camera","x","y","radius"],
        "properties":{"camera":{"enum":["front","positiveX","rear","negativeX"],"type":"string"},
        "x":{"type":"integer","minimum":0,"maximum":383},"y":{"type":"integer","minimum":0,"maximum":383},
        "radius":{"type":"number","minimum":1,"maximum":40,"description":"Surface distance as percent of model span"}}});
    let at = json!({"type":"number","minimum":-10000,"maximum":10000});
    let size = json!({"type":"number","minimum":0.1,"maximum":10000});
    let name = json!({"type":"string","pattern":"^[a-zA-Z0-9_-]{1,40}$"});
    let vector = |items: Value| json!({"type":"array","minItems":3,"maxItems":3,"items":items});
    let step = json!({"type":"object","required":["id","op"],"additionalProperties":false,"properties":{
        "id":name,"op":{"type":"string","enum":["box","cylinder","sphere","extrude","place","union","subtract","intersect","group"]},
        "size":vector(size.clone()),"diameter":size,"height":size,"segments":{"type":"integer","minimum":4,"maximum":128},
        "part":name,"at":vector(at.clone()),"rotate":vector(json!({"type":"number","minimum":-360,"maximum":360})),
        "parts":{"type":"array","items":name,"minItems":2,"maxItems":64,"uniqueItems":true},"a":name,"b":name,
        "profile":{"type":"string","enum":["rectangle","ellipse"]},"subdivisions":{"type":"integer","minimum":0,"maximum":3},
        "sections":{"type":"array","minItems":2,"maxItems":32,"items":{"type":"object","additionalProperties":false,
          "required":["x","y","z","width","depth"],"properties":{"x":at,"y":at,"z":at,"width":size,"depth":size}}}
    }});
    let mut list = json!({"tools":[
        {"name":"revise_assembly","description":"Revise the current in-memory assembly using the returned revision number. Replace complete steps by existing id, append new steps in order or select a named output. Returns a new revision, views and full recipe. Failed edits keep the previous draft.",
        "annotations":flags,"inputSchema":{"type":"object","additionalProperties":false,"required":["revision"],"properties":{
            "revision":{"type":"integer","minimum":1},"replace":{"type":"array","items":step,"maxItems":96},"append":{"type":"array","items":step,"maxItems":96},"output":name}}},
        {"name":"design_assembly","description":"Build from scratch in mm. Each step has a unique id and op. Use earlier ids only. Centered box needs size [X,Y,Z]. Cylinder needs diameter,height (Y),segments. Sphere needs diameter,segments. Round segments 8–96 by 4. Extrude needs profile,segments,subdivisions,sections like design_extrusion. Place needs part,at [x,y,z],optional rotate [X,Y,Z] degrees before translation. Union, subtract (a minus b), intersect take solids a,b. Group takes parts (ids), preserves instances. Output names the result. Returns four renders, dimensions, volume per part and a replayable recipe. Groups report volume overlaps and unresolved pairs.",
        "annotations":flags,"inputSchema":{"type":"object","required":["kind","steps","output"],"additionalProperties":false,"properties":{
        "kind":{"type":"string","enum":["assembly.v1"]},"steps":{"type":"array","minItems":1,"maxItems":96,"items":step},"output":name}}},
        {"name":"design_extrusion","description":"Preview a standalone solid with four views. Supply sections in mm from bottom to top, y increasing by at least 0.1. Each section has center x,z and full width,depth. Use 4 segments for a rectangle, multiples of 4 from 8 to 128 for an ellipse. Subdivisions round the path between sections. Return the recipe to replay in Studio.",
         "annotations":flags,"inputSchema":{"type":"object","additionalProperties":false,"required":["kind","profile","segments","subdivisions","sections"],
          "properties":{"kind":{"type":"string","enum":["extrude.v1"]},"profile":{"type":"string","enum":["rectangle","ellipse"]},
          "segments":{"type":"integer","minimum":4,"maximum":128},"subdivisions":{"type":"integer","minimum":0,"maximum":3},
          "sections":{"type":"array","minItems":2,"maxItems":32,"items":{"type":"object","additionalProperties":false,
          "required":["x","y","z","width","depth"],"properties":{"x":at,"y":at,"z":at,"width":size,"depth":size}}}}}},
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
    ]});
    let mut pick = brush.clone();
    pick["required"] = json!(["camera", "x", "y"]);
    pick["properties"].as_object_mut().unwrap().remove("radius");
    let edit = json!({"type":"object","required":["op"],"additionalProperties":false,"properties":{
        "op":{"type":"string","enum":["subdivide","extrudeFace","bevelFace","rebuild","brush","fit","attach","cut"]},
        "pick":pick,"brush":brush,"distanceMm":{"type":"number","minimum":0.001,"maximum":10000},
        "inset":{"type":"number","minimum":0.01,"maximum":0.9},"levels":{"type":"integer","minimum":1,"maximum":2},
        "operation":{"type":"string","enum":["smooth","hair","define","inflate","sculpt"]},"strength":{"type":"number","minimum":0.01,"maximum":1},
        "steps":{"type":"array","minItems":1,"maxItems":96,"items":step},"output":name
    }});
    list["tools"].as_array_mut().unwrap().push(json!({
        "name":"preview_mesh","annotations":flags,
        "description":"Replay edits on the supplied original. Use review_views pixels on each preceding result. subdivide needs levels, extrudeFace needs pick + distanceMm, bevelFace also inset. rebuild uses brush + strength, brush also operation. fit (last only), attach and cut take assembly steps and output, optionally anchored at pick in world axes. Fit shows teal tool and overlap. Returns recipe, checks and clay views. Never saves.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["edits"],"properties":{
            "edits":{"type":"array","minItems":1,"maxItems":8,"items":edit}
        }}
    }));
    if standalone {
        list["tools"]
            .as_array_mut()
            .unwrap()
            .retain(|tool| standalone_tool(tool["name"].as_str().unwrap()));
    }
    if shared {
        list["tools"].as_array_mut().unwrap().extend([
            json!({"name":"start_iteration","annotations":flags,"description":"Begin one bounded run per process using all shared views. Give a measurable goal, a plan and a step budget. Use the current design revision or 0 for the supplied GLB. Returns baseline scores, renders and overlays. Only iteration_step can revise this run.",
            "inputSchema":{"type":"object","additionalProperties":false,"required":["revision","goal","plan","budget","target"],"properties":{
                "revision":{"type":"integer","minimum":0},"goal":{"type":"string","maxLength":400},
                "plan":{"type":"array","minItems":1,"maxItems":8,"items":{"type":"string","maxLength":400}},
                "budget":{"type":"integer","minimum":1,"maximum":8},"target":{"type":"number","minimum":0.01,"maximum":1,"description":"Minimum silhouette IoU for each camera"}
            }}}),
            json!({"name":"iteration_step","annotations":flags,"description":"Use nextStep from the latest report. Supply a complete replacement recipe based on the retained recipe, or omit it to fit a box, cylinder or extrusion automatically. Source edits must reuse the original fingerprint. Stops on regression, plateau, target or budget. Only the best verified recipe is returned.",
            "inputSchema":{"type":"object","additionalProperties":false,"required":["step"],"properties":{
                "step":{"type":"integer","minimum":1,"maximum":8},"recipe":{"type":"object","description":"Optional full assembly.v1, extrude.v1, mesh.v1 or region.v1 recipe."}
            }}}),
            json!({"name":"iteration_status","annotations":flags,"description":"Return the retained recipe, checksum, history, overlays and next step without consuming budget. Set finish to true to stop early. Return the recipe and checksum to Studio for human approval. Never saves.",
            "inputSchema":{"type":"object","additionalProperties":false,"properties":{"finish":{"type":"boolean"}}}})
        ]);
        let camera = &brush["properties"]["camera"];
        list["tools"].as_array_mut().unwrap().extend([
        json!({"name":"view_references","description":"See the host-shared art before modeling. Omit camera for all available views. A cloud client may send these images to its provider. No paths accepted.",
            "annotations":flags,"inputSchema":{"type":"object","additionalProperties":false,"properties":{"camera":camera}}}),
        json!({"name":"compare_reference","description":"Compare a shared reference to the latest assembly or extrusion revision, or use revision 0 for a supplied GLB. Inspect the reference, matched orthographic render and optional normalized silhouette overlay before revising.",
            "annotations":flags,"inputSchema":{"type":"object","additionalProperties":false,"required":["camera","revision"],"properties":{"camera":camera,"revision":{"type":"integer","minimum":0}}}})
        ]);
    }
    list
}

fn standalone_tool(name: &str) -> bool {
    matches!(
        name,
        "design_ring" | "design_extrusion" | "design_assembly" | "revise_assembly"
    )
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
    if name == "preview_mesh" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            edits: Vec<skeuos::MeshEdit>,
        }
        let input: Input = serde_json::from_value(args)
            .map_err(|_| "Invalid edits. Supply the fields for each requested operation.")?;
        let recipe = skeuos::Recipe::Mesh {
            source: skeuos::checksum(mesh),
            edits: input.edits,
        };
        if serde_json::to_vec(&recipe)
            .map_err(|_| "Invalid recipe.")?
            .len()
            > 60000
        {
            return Err("Reduce the mesh recipe to fit Studio replay.");
        }
        let preview = recipe.preview(Some(mesh))?;
        return Ok(image_result(
            json!({"recipe":recipe,"checksum":preview.checksum,"inspection":preview.inspection,
            "checks":preview.checks,"readOnly":preview.read_only}),
            preview.images,
            false,
        ));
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
    if let Some(recipe) = brush.and_then(|b| skeuos::Recipe::region(mesh, b, op, strength)) {
        data["recipe"] = json!(recipe);
        data["checksum"] = json!(skeuos::checksum(
            report.candidate.as_ref().ok_or("Missing candidate.")?
        ));
    }
    Ok(image_result(data, frames, detail))
}

fn image_result(mut data: Value, frames: Vec<String>, detail: bool) -> Value {
    data["saved"] = false.into();
    data["order"] = if data["recipe"]["kind"] == "assembly.v1" {
        json!(["isometric", "front", "positiveX", "top"])
    } else {
        json!(["front", "positiveX", "rear", "negativeX"])
    };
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
    content(data, frames)
}
fn content(data: Value, frames: Vec<String>) -> Value {
    let mut content = vec![json!({"type":"text","text":data.to_string()})];
    for frame in frames {
        content.push(json!({"type":"image","mimeType":"image/png","data":frame}));
    }
    json!({"content":content,"isError":false})
}

#[derive(Default)]
enum Phase {
    #[default]
    New,
    Negotiated,
    Ready,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[derive(Default)]
struct Session {
    phase: Phase,
    workspace: draft::Workspace,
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
            if method == "notifications/initialized" && matches!(self.phase, Phase::Negotiated) {
                self.phase = Phase::Ready;
            }
            return None;
        }
        if !id.is_string() && !id.is_i64() && !id.is_u64() {
            return Some(error(&Value::Null, -32600, "Invalid request id"));
        }
        let params = &request["params"];
        let result = match method {
            "initialize" if matches!(self.phase, Phase::New) => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Missing protocol version"));
                };
                let negotiated = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                    _ => "2025-11-25",
                };
                self.phase = Phase::Negotiated;
                json!({"protocolVersion":negotiated,"capabilities":{"tools":{}},"serverInfo":{"name":"skeuos","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            _ if !matches!(self.phase, Phase::Ready) => {
                return Some(error(id, -32002, "Initialize the session first"));
            }
            "tools/list" => {
                let mut list = tools(mesh.is_empty(), !self.workspace.references.is_empty());
                if let Some(limit) = self.workspace.limit {
                    for tool in list["tools"].as_array_mut().unwrap() {
                        if tool["name"] == "start_iteration" {
                            tool["inputSchema"]["properties"]["budget"]["maximum"] = json!(limit);
                        }
                    }
                }
                list
            }
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let exposed = match name {
                    "view_references" | "compare_reference" | "start_iteration"
                    | "iteration_step" | "iteration_status" => {
                        !self.workspace.references.is_empty()
                    }
                    "inspect_mesh" | "preview_repair" | "review_views" | "preview_region"
                    | "preview_mesh" => !mesh.is_empty(),
                    _ => standalone_tool(name),
                };
                if !exposed {
                    return Some(error(id, -32602, "Unknown tool"));
                }
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if matches!(
                    name,
                    "review_views"
                        | "preview_mesh"
                        | "preview_region"
                        | "design_extrusion"
                        | "design_assembly"
                        | "revise_assembly"
                        | "view_references"
                        | "compare_reference"
                        | "start_iteration"
                        | "iteration_step"
                        | "iteration_status"
                ) {
                    let result =
                        if matches!(name, "review_views" | "preview_region" | "preview_mesh") {
                            visual(name, args, mesh, images)
                        } else {
                            self.workspace.execute(name, args, mesh)
                        }
                        .unwrap_or_else(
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
    path: Option<&std::ffi::OsStr>,
    flags: &[std::ffi::OsString],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut mesh = Vec::new();
    const LIMIT: u64 = 64 * 1024 * 1024;
    if let Some(path) = path {
        std::fs::File::open(path)?
            .take(LIMIT + 1)
            .read_to_end(&mut mesh)?;
        if mesh.len() as u64 > LIMIT {
            return Err("The selected GLB exceeds 64 MiB.".into());
        }
        summary(&mesh)?;
    }
    let mut session = Session::default();
    let mut images = vec![];
    for pair in flags.as_chunks::<2>().0 {
        use skeuos::Camera;
        let flag = pair[0].to_str().ok_or("Invalid flag.")?;
        if flag == "--max-steps" {
            if session.workspace.limit.is_some() {
                return Err("Supply one iteration limit.".into());
            }
            session.workspace.limit = Some(
                pair[1]
                    .to_str()
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (1..=8).contains(n))
                    .ok_or("Use --max-steps 1 to 8.")?,
            );
            continue;
        }
        let shared = flag.starts_with("--share-");
        let camera = match pair[0].to_str() {
            Some("--share-front" | "--share-sheet") => Camera::Front,
            Some("--share-positive-x") => Camera::PositiveX,
            Some("--share-negative-x") => Camera::NegativeX,
            Some("--share-rear") => Camera::Rear,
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
        if data.len() > 16 * 1024 * 1024 {
            return Err("Image exceeds 16 MiB.".into());
        }
        if shared {
            session
                .workspace
                .add_image(&data, camera, flag == "--share-sheet")?;
            continue;
        }
        if mesh.is_empty() {
            return Err("Local fit flags require a GLB. Use --share-front or --share-sheet for assistant-visible images.".into());
        }
        if images.iter().any(|(c, _)| *c == camera) {
            return Err("Use one image per camera, up to 16 MiB each.".into());
        }
        images.push((camera, data));
    }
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
        let mut s = Session::default();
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
            4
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

#[test]
fn recipes_match_the_visual_tools() {
    let shape: Value = serde_json::from_str(include_str!("../examples/lock.json")).unwrap();
    let part: Part = serde_json::from_str(include_str!("../examples/collar.json")).unwrap();
    let bytes = part.build().unwrap().glb();
    let brush = json!({"brush":{"camera":"front","x":192,"y":192,"radius":12},"operation":"sculpt","strength":0.5});
    for (tool, args, src) in [
        ("design_extrusion", shape, None),
        ("preview_region", brush, Some(bytes.as_slice())),
        (
            "preview_mesh",
            json!({"edits":[{"op":"subdivide","levels":1}]}),
            Some(bytes.as_slice()),
        ),
    ] {
        let response = if tool == "design_extrusion" {
            draft::Workspace::default().execute(tool, args, &bytes)
        } else {
            visual(tool, args, &bytes, &[])
        }
        .unwrap();
        let data: Value =
            serde_json::from_str(response["content"][0]["text"].as_str().unwrap()).unwrap();
        let recipe: skeuos::Recipe = serde_json::from_value(data["recipe"].clone()).unwrap();
        let replay = recipe.preview(src).unwrap();
        assert_eq!(data["checksum"], replay.checksum);
        for (i, image) in replay.images.iter().enumerate() {
            assert_eq!(response["content"][i + 1]["data"], *image);
        }
    }
    assert_eq!(tools(false, false)["tools"].as_array().unwrap().len(), 9);
}

#[test]
fn assembly_from_empty_session() {
    let args: Value = serde_json::from_str(include_str!("../examples/bracket.json")).unwrap();
    let session = &mut Session {
        phase: Phase::Ready,
        ..Default::default()
    };
    let response=session.respond(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"design_assembly","arguments":args}}),&[],&[]).unwrap();
    let content = &response["result"]["content"];
    assert_eq!(content.as_array().unwrap().len(), 5);
    let data: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(data["order"][0], "isometric");
    assert_eq!(data["parts"].as_array().unwrap().len(), 5);
    assert_eq!(data["saved"], false);
    assert!(data.get("scene").is_none());
    let r: skeuos::Recipe = serde_json::from_value(data["recipe"].clone()).unwrap();
    assert_eq!(r.preview(None).unwrap().checksum, data["checksum"]);
}
