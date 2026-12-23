# Skeuos — Rust geometry engine for Creator3D

Skeuos is the shared Rust geometry engine in Creator3D Studio. The crate and executable are named `skeuos`. The source stays in `geometry/`.

## Phase 9 character tools

[Build or revise a hairstyle](PHASE9.md#phase-93i--editable-hair) on a saved expression rig. The `hair-style` command and Studio share the scalp fit, swept locks, editable bangs and texture settings.

[Relight an expression rig](PHASE9.md#phase-93h--cel-lighting-and-outlines) with the Cel controls in Studio or the `cel-style` CLI command. The preset travels with the GLB. The standard textured material remains available to other viewers.

[Review face proportions and eyelid closure from five angles](ANIME_FACE.md) with the offline comparison included in the CPU gallery.

[Align and sculpt a face, preview expressions and export a body rig](PHASE9.md) from an unrigged A-pose character in Studio or the CLI.

[Add illustrated eyes](PHASE9.md#phase-93g--illustrated-eyes) with adjustable iris color, size, highlights, lash strength and brow relief. [Download the settings](examples/illustrated-eyes.json) or compare the two styles on Ember.

![Ember with source eyes, illustrated eyes and a sideways glance](../docs/characters/ember-eyes.png)

![Tide at rest, winking and forming a rounded vowel](../docs/characters/tide.png)

**Try the CPU demo.** [Build the character gallery](PHASE9.md#run-the-character-gallery) to produce two models, their source textures and guides, rigged GLBs and comparison renders. [Edit the timed mouth poses](PHASE9.md#write-a-speech-clip) to change the exported animation.

## Phase 8 iterative creation

[Run a bounded comparison](PHASE8.md) through MCP or fit a profile locally in Studio. Each attempt is evaluated against every shared view. Stop on regression and replay the retained recipe before saving.

## Phase 7 modeling

[Build from instructions](PHASE7.md) using dimensions, profile extrusions, Boolean solids and named assemblies. [Edit a library mesh](PHASE7.md#edit-a-library-mesh) by replaying a source-bound proposal from Studio or an MCP assistant. From this directory, try `cargo run --release --locked -- build examples/bracket.json mount.glb` with a new destination.

## Phase 6 region editing

[Inspect four angles, select a connected region and preview a local edit](PHASE6.md). The Studio dialog and [MCP tools](ASSISTANTS.md) share the Rust `review` function. For a self-contained demonstration, run `cargo run --release --locked --example region_demo -- target/region-demo` with a new output directory.

## Phase 4.1 four-view texturing

From this directory, supply up to three additional angles after the optional front image. Substitute your own files. Use `texture` for unchanged geometry or `refine` to include smoothing.

~~~sh
cargo run --locked -- texture model.glb combined.glb front.png --rear back.png --positive-x facing-left.png --negative-x facing-right.png
cargo run --locked -- texture phase3.glb new-profile.glb --positive-x facing-left.png
cargo run --locked -- texture phase3.glb other-profile.glb --negative-x facing-right.png
~~~

The original Phase 3 atlas can supply the base texture without a new front image. To replace or add to an already saved multi-view result, supply the original front image as well. [Phase 4.1 verification](PHASE4.md) explains camera directions, supported inputs, and limitations.

For optional stdio access from a compatible AI client, see the [assistant guide](ASSISTANTS.md).

## Phase 3 visual refinement

See [Phase 3 research and verification](PHASE3.md). The examples below use local sample paths. Substitute your own Studio exports and matching source images. For a self-contained example, see [the collar quick start](../README.md#try-skeuos-without-a-gpu). In the CLI, `texture` preserves triangle positions and rebuilds the atlas. `refine` additionally applies constrained smoothing. Both accept an optional matching source image after the new output path. Without one, only the front half of an original 1024 × 512 Studio atlas can be used.

~~~powershell
cargo +stable-gnu run --locked --offline -- texture ../output/character-clean-background.glb textured.glb ../output/character-front-reference.png
cargo +stable-gnu run --locked --offline -- refine ../output/Skeuos-Phase2/character-repaired.glb refined.glb ../output/character-front-reference.png
~~~

## Phase 2 repair

In **Skeuos mesh checks**, enable **Highlight edges through mesh** to see boundaries in amber, non-manifold edges in pink and winding conflicts in blue. Inside **Preview repair**, use **Mark edges** for the same overlay. Counts cover all edges. The viewport overlays up to 4,096 edges. Compare the shape, material and part counts before saving a new revision. The original remains available.

- **Fill small holes** checks simple loops with 3 to 64 edges. The maximum distance from the center must be at most 3% of the connected component's bounding-box diagonal. It skips split UV seams, branching rims and loops that fail local planarity and orientation checks. A new center vertex uses averaged UVs.
- **Separate pinched surfaces** pairs adjacent, oppositely directed faces around edges shared by four triangles. It separates closed fans by moving each split vertex toward its neighbors by 1.5% of that fan's shortest incident edge. This can split a single connected part into several. Original per-corner UVs and normals are copied. The method assumes outward winding.

Run both operations on a supported file from this directory with `cargo +stable-gnu run --locked --offline -- repair ../output/character-clean-background.glb repaired.glb`. The destination must be new. The tool rejects invalid texture references, unsupported layouts, flipped existing faces, increased edge or degenerate counts, and candidates without a measured edge improvement. It skips meshes containing zero-area faces. It does not infer intended openings, detect all self-intersections, fix general winding errors or reproject the texture.

## Check a model or save a cleaned copy

In the model panel, scroll to **Skeuos mesh checks**. Open **Preview cleanup** on a supported disconnected mesh to inspect the result in 3D. Cancel writes nothing. **Save copy** adds a separate library entry. A small disconnected detail can be intentional, so check the preview before saving.

From this directory, use the following commands with the GNU toolchain configured below. The second command requires a new destination path.

~~~powershell
cargo +stable-gnu run --locked --offline -- inspect ../output/cottage.glb
cargo +stable-gnu run --locked --offline -- keep-largest ../output/cottage.glb cottage-clean.glb
~~~

The inspector supports single-primitive triangle meshes with float positions and unsigned 8-, 16- or 32-bit indices. Cleanup only rewrites the two known packed Studio and Skeuos layouts. Old assets without reports are checked on selection without rewriting their metadata.

| Check | Interpretation |
|---|---|
| Connected parts | Triangles sharing even one exactly matching position are connected. UV and normal splits stay separate in the output. Equal-sized parts keep the first in triangle order. |
| Open and non-manifold edges | One adjacent triangle indicates a boundary. More than two indicates a non-manifold edge. Open surfaces can be intentional. |
| Winding conflicts | Two incident triangles traverse an edge in the same direction. |
| Zero-area faces | Collinear and collapsed triangles still count toward component membership but are excluded from edge counts. |
| Base color texture | Checks float UV counts and finiteness, embedded image references, ranges and PNG/JPEG signatures. It does not decode pixels or judge visual quality. |

All checks operate on mesh-local positions. Coincident separate surfaces can be counted together. A clean report does not prove a printable solid. Cleanup removes disconnected parts only and leaves open edges and other defects in the retained part unchanged.

## Design research

Our review on 23 December 2026 informed the decision to separate precise, repeatable modeling operations from prompt interpretation. The assistant proposes editable recipes. Skeuos constructs the geometry and checks the result on CPU.

### What we verified

[Sculta v0.4.7 release](https://github.com/wrong-nebula/sculta/releases/tag/v0.4.7) and [source snapshot](https://github.com/wrong-nebula/sculta/tree/72f85d57e766fcaab7cf7d23e638c77cd653566a/crates). This is an architecture survey of all eight crates and selected internals. Counts include Rust tests under each crate. No upstream executable was run or benchmarked.

| Crate | Rust files | Evidence in src and what it does |
|---|---:|---|
| core | 60 | mesh.rs defines polygon meshes with vertices, faces and materials. scene.rs tracks edits and history. Other modules handle primitives, selections, UVs, spatial queries, rendering, import and export. |
| lang | 33 | pipeline.rs parses named modeling expressions. The evaluator connects operations to scene state. A client still needs to translate natural language. |
| cli | 12 | main.rs accepts scripts and exposes evaluation, inspection and output through a process. |
| mcp | 2 | main.rs registers eval, inspect, tx and export. These allow an agent to check and revise a model. |
| server | 1 | main.rs offers an HTTP interface. The desktop app can avoid a network service. |
| wasm | 1 | lib.rs bridges the engine to WebAssembly hosts. Native Rust is sufficient for Tauri. |
| print | 12 | Optional orientation, thickness and manufacturing checks, heatmaps and 3MF output. |
| cad | 10 | Optional STEP import, NURBS, fit calculations and CNC checks. |

The largest technical risk is cutting arbitrary imported meshes. In core/src/boolean.rs the design normalizes scale, uses spatial trees to find potential intersections, splits intersecting triangles, classifies fragments and attempts repairs. A generated mesh may contain open edges, overlapping surfaces and UV seams. A successful GLB load alone proves none of those issues are resolved. [Upstream format notes](https://github.com/wrong-nebula/sculta/blob/v0.4.7/docs/reference/language-and-formats.md) describe conditional image retention. Test textured fixtures before claiming reliable edits.

### Scope of the release review

- The Windows x64 ZIP SHA-256 digest `e3219806d314595138a8cba5ab9cbee6c8dc3f2d212ceaa5bbff75808eb30eea` matched GitHub release metadata. The archive contained sculta.exe and sculta-mcp.exe.
- REA identified a Windows x64 CLI. Binary dependencies and source equivalence remain unverified. The review only confirmed the presence of the MCP executable.
- Unresolved questions include robustness on legacy Studio assets, speed relative to Blender, and feature parity. No line-by-line audit, security assessment or full upstream test run.

[Upstream manifest](https://github.com/wrong-nebula/sculta/blob/v0.4.7/Cargo.toml) declares GPL-3.0-or-later. Redistributing a modified version requires addressing attribution, licensing and corresponding source under the [GPL](https://www.gnu.org/licenses/gpl-3.0.en.html#section5). This project uses a separately written algorithm and JSON format. No Sculta implementation, assets or binaries are included. This was source-informed research, not a formal clean-room process.

## Run the independent prototype

The commands below assume a Windows GNU Rust toolchain with MSYS2 GCC and previously fetched dependencies. The [root quick start](../README.md#try-skeuos-without-a-gpu) works with a standard Rust toolchain.

~~~powershell
$env:Path="$HOME\.cargo\bin;C:\msys64\ucrt64\bin;$env:Path"
cargo +stable-gnu test --locked --offline
cargo +stable-gnu run --locked --offline -- examples/collar.json new-collar.glb
~~~

Edit examples/collar.json to change the shape. Each level gives height and two radii in millimeters. Two consecutive internal levels at equal height make a shoulder if the bore stays constant. The library revolves the wall profile around Y and closes the ends with rings. A straight bore is polygonal, so segment count affects fit. Output is an untextured indexed triangle mesh in meters. Existing files are protected against overwrites.

The sample produced 1,056 vertices and 2,112 triangles. Three.js GLTFLoader measured 50 x 15 x 50 mm. Tests checked reversed edge pairing, duplicate directed edges, nonzero triangle areas, positive signed volume, repeatable bytes and rejection of selected bad dimensions. These checks do not certify printability.

## Studio milestones

The [build proposal](BUILD_PLAN.md) tracks priorities, evidence, local measurements and release tests. Run its baseline before changing the import or cleanup paths.
