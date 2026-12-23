# Phase 7 · Build from instructions

## Edit a library mesh

Phase 7.4 adds subdivision and face tools. Phase 7.5 combines these with connected patch rebuilding, fit checks and solid integration. All run on CPU. The original GLB stays in the library.

1. Select a model. Open **Model with Skeuos → Edit source mesh**. For a simple example, save the **Box** preset first and select that copy.
2. Choose **Check fit**, set the sphere diameter in millimeters and click a visible surface. The teal tool is a read-only overlay. Check the shared volume and percentage of tool volume inside the model.
3. Choose **Attach** to preview a union at that placement. To remove material instead, change `"op": "fit"` to `"op": "cut"` in the recipe and build the preview. Replace the sphere steps with a custom solid to use your own shape.
4. Compare **Before** and **After**. Use **Undo step** or **Reset mesh edits** as needed. **Save as new model** is available for a checked edit. An inspection or fit overlay has no savable GLB.

### Mesh recipe reference

A `mesh.v1` recipe contains the original GLB's `source` fingerprint and an ordered `edits` array with 1–8 operations. Start with the read-only Studio picker or ask [MCP](ASSISTANTS.md#edit-the-selected-glb) for a recipe with the correct fingerprint. Each pick uses the preceding result's 384 × 384 view, with integer `x` and `y` from the top left. Choose `front`, `positiveX`, `rear` or `negativeX` for `camera`. A brush adds `radius` from 1 to 40 percent of the model span. Each preview replays the full list from the original.

| Operation | Fields and behavior |
| --- | --- |
| `subdivide` | `levels` 1 or 2. Split each triangle into four with shared edge midpoints. Preserve the silhouette and separate UV charts. |
| `extrudeFace` | `pick`, positive `distanceMm`. Raise a single visible triangle along its normal and join six side triangles. Check for crossing other surfaces. |
| `bevelFace` | As above with `inset` from 0.01 to 0.9. Taper the raised cap toward its centroid. This is a face bevel only. |
| `rebuild` | `brush`, `strength` 0.01–1. Refit a connected patch over ten passes and replace affected triangle interiors with centroid fans. The outer rim stays fixed. |
| `brush` | `brush`, `strength` 0.01–1 and `operation` from smooth, hair, sculpt, define or inflate. |
| `fit`, `attach`, `cut` | Supply assembly `steps` and `output` for one solid. Optional `pick` translates the tool origin to the hit point, retaining world axes. Without a pick the coordinates are absolute. Fit is terminal and read-only. |
| `inspect` | Read-only view for picking. Must come last. |

To replay a saved recipe with the CLI, use `skeuos build edit.json new.glb original.glb`. The CLI refuses to overwrite a file. For fit and inspection it reports checks and writes nothing.

**Limits.** Use a supported single-primitive Studio or Skeuos GLB. The editor caps meshes at one million vertices and two million triangles. Solid integration requires a closed, outward-facing source up to 250,000 triangles and a single tool up to 12,000 triangles. Attach and cut require partial volume overlap. Touching, detached or contained tools are rejected. A change in component count, unexpected boundaries, degenerate faces, winding defects or non-manifold edges blocks the result. These checks cannot certify printability or exclude every self-intersection.

Source images remain embedded. New corners on existing faces use interpolated UVs. Normals are recomputed. A straight extrusion can stretch the texture along the walls. Fresh tool faces sample a single color at the anchor or near the tool center. Review seams and materials before use. Rebuilding a patch cannot infer missing character anatomy.

### Acceptance checks

- The Rust tests exercise invalid picks and recipes, collision, overlap, cuts, chart seams and multi-step replay. MCP images and checksums match recipe replay. Studio tests compare the same rendered views and saved bytes, reject stale or read-only previews, save only once and verify the original.
- The local Ultra benchmark started at 143,208 triangles and four components. A rear pick at (192, 65) with a 5% radius and strength 0.25 replaced 1,512 triangles with 4,536. One full subdivision produced 572,832 triangles in a separate test.
- At that same pick the [48 mm lock](examples/lock.json) placed at [0, −48, 0] mm with rotation [−30, 0, 0] degrees had 54.2587 mm³ overlap (3.44% of the lock). Attaching it produced 144,538 triangles with the original four components. Independent CLI and MCP previews matched. Embedded image bytes and the benchmark file were unchanged. This is a placement test. No artistic improvement is claimed.

## Phase 7.3 · Visual guidance for assistants

Use [AI tools](ASSISTANTS.md#model-from-visual-references) to prepare an MCP server with selected image references. The assistant can inspect a turnaround, build a draft without a GLB, request a matched camera comparison and revise named steps. Studio previews the returned script and lets the creator decide what to keep.

A local exercise used the existing 48 mm hair lock's front and side renders as targets. The assistant examined the masks and adjusted the profile over two revisions. These numbers measure normalized silhouette overlap on a known example.

| Draft | Front | Side +X |
| --- | ---: | ---: |
| First outline | 82.0% | 79.4% |
| Revised bend | 91.9% | 90.5% |
| Revised upper sections | 95.8% | 94.9% |

This is a standalone lock. The test does not establish general reconstruction accuracy, automatic hair attachment or provider compatibility.

## Phase 7.2 · Booleans and assemblies

Ask an MCP assistant to design an object. It translates the request into a versioned JSON recipe. Skeuos builds the parts locally, checks the geometry and returns rendered views, part names, world-axis dimensions and per-part volume. The assistant can change its instructions and preview again. Studio accepts either a recipe or the text result from the tool. Saving remains a separate creator action. This preview has no built-in chat or automatic connection to a provider.

### Try the 24-step mounting bracket

Open **Model with Skeuos → Bracket**. Use **Output** to inspect step 4 (joined angle), step 11 (three holes), step 17 (clipped pin head), step 21 (pin and washer), and step 24 (complete assembly). The selected output is what you save. The full script is checked on every build, including steps after the selected result. Change the drill diameter from 9 to 10 and click **Build preview**. All three holes and the washer bores use this one definition. Restore step 24 for the complete model.

**Save as new model** keeps the script, an inspection mesh and a named scene in the local library. **Revise recipe** opens the saved script. **Export assembly GLB** keeps the named groups, part transforms and preview colors. **Export flat GLB** produces a single mesh compatible with the current Skeuos inspector. The main viewport and mesh editor use that flat version. Region edits on it create a separate flat revision. Neither GLB contains the editable program. Keep the recipe to revise the design later.

### Script reference

The [example](examples/bracket.json) is a data-only program with `kind` set to `assembly.v1`, an ordered `steps` array and an `output` ID. Use short unique names with ASCII letters, digits, hyphens or underscores. References must point to earlier IDs. Lengths are mm, Y points up, and angles are degrees. Boxes, cylinders and spheres are centered at the origin.

| op | Other step fields besides id and op | Effect |
| --- | --- | --- |
| box | size [X,Y,Z] | Full dimensions |
| cylinder | diameter, height, segments | Axis along Y |
| sphere | diameter, segments | Latitude rings with closed poles |
| extrude | profile, segments, subdivisions, sections | Reuse the section path described below |
| place | part, at [x,y,z], optional rotate [x,y,z] | Copy a part or group. Rotate around the origin in X, Y, Z order, then translate. |
| union | a, b | Combine two solids |
| subtract | a, b | Remove b from a |
| intersect | a, b | Keep the shared volume |
| group | parts [id, id, …] | Keep separate children in a named group. Use place to reuse the group. |

For example, this script builds a plate with a centered through-hole.

~~~json
{
  "kind": "assembly.v1",
  "steps": [
    {"id":"plate","op":"box","size":[60,6,30]},
    {"id":"tool","op":"cylinder","diameter":8,"height":10,"segments":48},
    {"id":"drilled","op":"subtract","a":"plate","b":"tool"}
  ],
  "output": "drilled"
}
~~~

### Verification and limits

From the project root, with frontend dependencies installed and new GLB filenames, run the following commands.

~~~sh
cargo run --release --locked --manifest-path geometry/Cargo.toml -- scene geometry/examples/bracket.json named.glb
cargo run --release --locked --manifest-path geometry/Cargo.toml -- build geometry/examples/bracket.json flat.glb
node geometry/examples/verify-assembly.mjs named.glb flat.glb
~~~

The fixture measures 80 × 40 × 42 mm at the bracket. Its two nested fasteners bring the total to five separate parts and 1,788 triangles. The local test found no boundary, non-manifold or winding defects. Three.js loaded both exports and measured a maximum world-space vertex difference below 0.000003 mm. Tests also compare the cut volume against three 48-sided bores and check all three Boolean operations on overlapping boxes.

Skeuos uses [Boolmesh 0.2.3](https://crates.io/crates/boolmesh/0.2.3) for triangle-mesh Booleans on recipe solids. Cylinders and spheres use 8–96 segments in multiples of four. The engine limits a program to 96 steps, 64 output instances, 12 hierarchy levels, 12,000 input triangles per Boolean, 100,000 triangles per result and 250,000 cumulatively. A cut that removes no measurable material or returns an empty mesh fails. Coincident edges or small features can fail the topology checks.

Grouping preserves placement. For overlapping bounding boxes the engine estimates shared volume from the union. A group preview reports overlaps and unresolved pairs, listing the first six collisions. The pair budget is 12,000 input triangles per pair and 100,000 in total. A failed or over-budget pair counts as unresolved. Zero shared volume does not imply mechanical clearance. Volumes are for individual parts. Overlapping groups can double-count material. Current operations do not include constraints, joints, arbitrary imported GLB Booleans, analytic CAD surfaces or STEP export.

## Phase 7.1 · Replay a modeling recipe

**Model with Skeuos** opens a CPU modeling tool in the Studio toolbar. It works with an empty library. The box, cylinder and hair lock presets all use the same Rust extrusion code. An assistant can supply the same dimensions through [MCP](ASSISTANTS.md). No generated mesh or reference image is needed for a standalone part.

## Make a part

1. Choose **Hair lock**. Compare the four clay views and switch to a side view to see the bend in depth.
2. In the row at Y = 21 mm, change X from 3 to 6 mm. Click **Build preview**. Check the front and side again.
3. Choose **Save as new model**. Open **Revise recipe** on the saved library entry to change another dimension. Each save creates a separate asset. The recipe stays in the local library metadata. A GLB export contains the mesh alone.
4. To use assistant output, choose **Recipe JSON**, replace the text with the recipe object or the MCP text result, and build the preview. Check the preview checksum with the assistant's result. Return to **Dimensions** to adjust an accepted extrusion.

[The hair lock recipe](examples/lock.json) gives a tapered, curved solid with 768 vertices and 1,532 triangles. It is an example part. It does not use character references or attach itself to a head. Use a new destination to reproduce the mesh from the project root.

~~~sh
cargo run --release --locked --manifest-path geometry/Cargo.toml -- build geometry/examples/lock.json lock.glb
~~~

### How the extrusion works

Each section defines a center (X, Y, Z), full width on X and full depth on Z in millimeters. Y must increase by at least 0.1 mm. Use 2–32 rows, dimensions from 0.1 to 10,000 mm, and center coordinates within ±10,000 mm. A rectangle uses four corners. An ellipse uses 8–128 segments in multiples of four. Changing offsets bends the shape. Changing widths and depths tapers it.

Zero to three corner-cutting passes subdivide the section path while keeping the first and last profiles fixed. Intermediate sections influence the curve and may no longer lie on it. The builder joins matching profile points, caps both ends, converts mm to meters and checks the GLB. It rejects detached parts, open or non-manifold edges, winding conflicts and degenerate triangles on these solids. It has no general intersection test, UV unwrapping or texture creation.

## Replay an assistant's region edit

Start the local MCP process with the same GLB exported from Studio. Ask for a `preview_region` with `smooth`, `hair`, `define`, `inflate` or `sculpt`. Select the original in Studio. Paste the returned recipe into **Model with Skeuos → Recipe JSON**. Build and compare **Before** and **After**. The close-up uses the brush camera. The other thumbnails show the full model. To try another strength, change the number from 0.01 to 1 in the JSON and rebuild.

The source identifier combines CRC32 and byte length. It helps catch accidental mismatches. It does not authenticate files. Revisions replay against the original library entry, which must remain available. Each recipe describes one operation. Reference-dependent fits, including guided hair, still use the region editor with their source images.

~~~sh
skeuos build edit.json revised.glb original.glb
~~~

On the local Ultra benchmark, a rear pick at (192, 65) with 12% radius and hair strength 1 produced the same GLB checksum in MCP, CLI and Studio. The edit kept 143,208 triangles and reduced local surface variation from 18.39° to 13.28°. This replays Phase 6.5 cleanup. It does not remove the three detached pieces or rebuild missing anatomy.

## Next phase

[Phase 8](PHASE8.md) evaluates assistant-led modeling over multiple revisions with a step budget and explicit stopping rules. The creator retains approval over every library save.
