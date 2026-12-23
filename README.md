<p align="center">
  <img src="docs/creator3d.png" width="136" alt="Creator3D Studio mascot">
</p>
<h1 align="center">Creator3D Studio</h1>
<p align="center"><strong>Build 3D models from instructions or images. Edit the result in place and keep the original.</strong></p>
<p align="center">Windows desktop · Local generation · Rust geometry engine · GLB export</p>

<p align="center">
  <a href="geometry/PHASE7.md">Try scripted modeling</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="geometry/ASSISTANTS.md">Connect an AI assistant</a>
</p>

| Join two solids | Cut three holes | Place two fasteners |
| :---: | :---: | :---: |
| ![Solid angle bracket](docs/angle.png) | ![Drilled bracket](docs/bracket.png) | ![Bracket with two pins and washers](docs/mount.png) |

*Three stages of the same [24-step recipe](geometry/examples/bracket.json), rendered by Skeuos on CPU. Choose `angle`, `bracket` or `mount` in Studio’s Output menu to inspect each stage.*

Creator3D Studio turns a reference image into a textured 3D model on a Windows PC. **Skeuos** is the Rust engine behind scripted modeling, mesh inspection, repair and texture refinement. Its modeling tools run on the CPU with or without an image generator. After setup, the generation workflow runs locally without Python or a paid inference API.

**Phase 8 · Compare and revise against reference images**

Open **Model with Skeuos → Box → Fit to references**. Select **Use sample block outlines** and **Run local fit**. Compare every view before previewing the best step. A compatible assistant can also plan and revise through MCP. Skeuos stops on a worse view or a failed check, and you choose whether to save.

[Try the guided exercise and reproduce the curved-lock comparison](geometry/PHASE8.md)

**Phase 7 · Build and edit with an AI assistant**

Choose a library model and open **Model with Skeuos → Edit source mesh**. Pick a face to extrude or bevel, rebuild a connected patch, or check how much a new part overlaps before attaching it. Compare four views, undo a step or save a separate model. An MCP assistant can propose the same [mesh operations](geometry/PHASE7.md#edit-a-library-mesh) as a replayable recipe.

**Model with a visual reference**

Open **AI tools** to choose images for a vision-capable assistant. The [MCP workflow](geometry/ASSISTANTS.md#model-from-visual-references) lets the assistant inspect them, build an assembly, compare silhouettes and revise individual parts. You choose which recipe to save in Studio.

**Build from instructions**

Open **Model with Skeuos** to explore a 24-step [bracket design](geometry/examples/bracket.json). Join the flanges, cut three mounting holes, then place two reusable fastener groups. [See the modeling guide](geometry/PHASE7.md) for scripts, MCP and named assembly exports.

**Phase 6.5 preview · Edit one region at a time**

| Original | Selected surface | Same selection from +X |
| :---: | :---: | :---: |
| ![Original clay vessel](docs/vessel.png) | ![Front selection](docs/selection.png) | ![Side selection](docs/profile.png) |

*This fluted vessel was built procedurally with Skeuos. [Run the Rust demo](geometry/PHASE6.md#reproduce-the-gallery) to render these views and save an edited GLB on CPU.*

Try **Hair cleanup** on a selected lock or guide its outline with a turnaround sheet. Compare the result at 4× and use **Movement** to see which vertices shifted. [See the benchmark and remaining defects](geometry/PHASE6.md#reproduce-the-hair-benchmark).

[Roadmap](ROADMAP.md) · [Quality benchmarks](geometry/PHASE5.md) · [Four-view results](geometry/PHASE4.md) · [AI tools](geometry/ASSISTANTS.md) · [Skeuos CLI](geometry/README.md) · [Project history](PROJECT_STATUS.md)

## Goal

Give creators a way to keep working on a generated model without starting over. A user should be able to identify a defect, compare a proposed edit from several angles, keep the original, and export the version they prefer. Dimensioned parts and local mesh edits share a recipe format so a creator can inspect and revise an assistant's work.

## What works today

| Stage | What you can do |
| --- | --- |
| Generate | Import a PNG, JPEG, or WebP. Generate a textured mesh locally with Hunyuan3D Mini Turbo and CUDA. Optionally edit the reference first. |
| Inspect | Orbit and zoom in material, clay, or wireframe view. See connected parts, open edges, non-manifold edges, winding conflicts, and zero-area faces. |
| Edit a region | Pick a surface in one of four clay views. Smooth noise, refine contours or fit reference outlines. Compare changes and save a separate copy. |
| Repair | Highlight problem edges. Preview removing detached parts, filling eligible small holes, or separating pinched surfaces. |
| Refine | Rebuild the texture from a matching reference or eligible embedded image. Smooth eligible regions independently and compare before and after. |
| Add a view | Project matching rear and side images onto an existing model and check alignment from fixed camera angles. |
| Keep and export | Save a revised copy to the local library and export a GLB. The original remains available. |

### Try a local shape edit

Open a model and click **Edit region · 4 views** under **Export GLB**. Pick a surface, adjust the radius and try **Smooth surface**. Compare **Before**, **Selection** and **After** at the same angle. Choose **Save edited copy** to keep your original.

For a character sheet, use **Fit turnaround sheet** inside the region editor. It expects a front view, a left-facing profile and a rear view in one row. Use only one subject for initial generation. [See results and limits](geometry/PHASE6.md).

### Choose mesh quality

Start with **High** in Studio. Keep the seed at **42** to compare the same input at different resolutions. **Standard** samples a 97³ grid. **High** and **Ultra** concentrate extra samples near the surface, targeting 193³ and 257³ respectively. The grid and seed appear in **Model information** for new generations. Existing library assets stay unchanged.

On the test character, High separated the thumb from the rest of the hand and improved the hairline, collar and clothing folds. Ultra added finer geometry and a few small detached pieces. Check **Clay** shading and **Skeuos mesh checks** before exporting. See the [generation benchmarks](geometry/PHASE5.md) for the CLI options, timings and limitations.

### Try four-view texturing

Select a textured model in the library. Under **Model information → Skeuos refinement**, use **Rear**, **Side +X** and **Side −X** to load up to three matching images. The front comes from the embedded texture or the loaded front reference. Choose **Preview refinement**, compare **Before** and **After** from several angles, then choose **Save refined copy** or **Cancel**.

Generation still starts with one image. In the texture panel, extra images supply colors to an existing mesh. In the region editor, outline fitting changes vertex positions. Leave smoothing off to preserve its shape. See the [test results and limits](geometry/PHASE4.md).

### Use Skeuos from an AI assistant

The optional [local MCP tools](geometry/ASSISTANTS.md) let an assistant inspect a selected GLB, see four clay renders, preview edits and repairs, and design a dimensioned ring. They work independently of the generation model. No AI provider is configured by default.

### What changed in Phase 3

The old texture pass could stretch background colors across the back of a model. Skeuos now checks which triangles face the source camera, tests their depth, and estimates hidden colors from inside the visible silhouette. New generations use this pass by default. Uncheck **Refine texture after generation** to keep the generator's original projection.

For an existing model, select **Preview refinement** in the model panel. Load the matching front image and select **Use loaded reference** for more source detail. Rotate the model and compare **Before** and **After** before saving.

Single-view reconstruction still has limits. The back is an estimate, side streaks can remain, and smoothing cannot recover missing anatomy. Mesh diagnostics do not certify printability.

## Try Skeuos without a GPU

The standalone Rust crate can build and inspect a procedural part without installing Studio, LibTorch, or model weights. With a Rust 2024-compatible toolchain and platform linker, run these commands from the repository root.

~~~sh
cargo test --locked --manifest-path geometry/Cargo.toml
cargo run --locked --manifest-path geometry/Cargo.toml -- geometry/examples/collar.json collar.glb
cargo run --locked --manifest-path geometry/Cargo.toml -- inspect collar.glb
~~~

The example builds a 50 mm diameter collar with 2,112 triangles. Choose a new output filename on subsequent runs. See the [engine guide](geometry/README.md) for repair and texture commands.

## Run Studio on Windows

Use Windows x64, an NVIDIA GPU with a driver compatible with CUDA 12.8, Rust with the MSVC toolchain, Visual Studio C++ x64 build tools, Node.js with npm, and WebView2. Initial setup needs internet access and several GB of disk space. Review the [model terms](HUNYUAN-LICENSE.txt) before downloading.

~~~powershell
npm.cmd ci
.\setup.ps1
.\studio.ps1
~~~

Setup downloads the pinned Mini Turbo weights and LibTorch to `%LOCALAPPDATA%\Creator3D`. Use `.\setup.ps1 -ImageEditor` for the optional reference editor. Studio stores models in `%LOCALAPPDATA%\com.creator3d.studio\models`. The [setup and verification notes](PROJECT_STATUS.md) cover the standalone generator and installer build.

## Measured results

On an RTX 4050 Laptop GPU with 6 GB VRAM, one Phase 5 High character run generated 76,236 triangles in 13.70 seconds with 2,885 MiB of peak sampled device memory. This covers the worker through GLB export. The optional CPU texture pass runs afterward. The [quality comparison](geometry/PHASE5.md) includes Standard, Ultra and a fully sampled 193³ control. Results depend on the input and system.

On a separate repair fixture, Skeuos reduced 12 open edges and three non-manifold edges to zero. Phase 3 kept the repaired mesh at 17,390 triangles and one connected part. The [test notes](geometry/PHASE3.md) distinguish the two runs and document remaining artifacts.

## Repository map

| Directory | Responsibility |
| --- | --- |
| [geometry](geometry/) | Skeuos library, command-line tools, examples, and regression tests |
| [src](src/) | Rust inference worker, optional reference editor, and GLB export |
| [src-tauri](src-tauri/) | Desktop commands, local library, and preview sessions |
| [frontend](frontend/) | React controls and Three.js viewport |

## Licensing

The original Creator3D Studio and Skeuos code and documentation are public for review. **All rights reserved.** See [LICENSE](LICENSE) for permissions and exceptions.

Model weights and third-party components have separate terms. The [Tencent agreement](HUNYUAN-LICENSE.txt) excludes the European Union, United Kingdom, and South Korea from its territory. See [NOTICE.txt](NOTICE.txt) and the [optional editor model card](https://huggingface.co/timbrooks/instruct-pix2pix) for upstream information. The repository does not include model weights.
