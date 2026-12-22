# Creator3D Studio

Creator3D Studio turns a reference image into a textured 3D model on a Windows PC. **Skeuos** is the Rust engine that checks the mesh, previews repairs, and refines its surface and texture. After setup, the generation workflow runs locally without Python or a paid inference API.

**Current milestone · Skeuos Phase 3 — Visual refinement**

[Roadmap](ROADMAP.md) · [Phase 3 results](geometry/PHASE3.md) · [Skeuos CLI](geometry/README.md) · [Project history](PROJECT_STATUS.md)

## Goal

Give creators a way to keep working on a generated model without starting over. A user should be able to identify a defect, compare a proposed edit from several angles, keep the original, and export the version they prefer. The long-term goal is to combine that workflow with dimensioned parts and local, instruction-driven editing.

## What works today

| Stage | What you can do |
| --- | --- |
| Generate | Import a PNG, JPEG, or WebP. Generate a textured mesh locally with Hunyuan3D Mini Turbo and CUDA. Optionally edit the reference first. |
| Inspect | Orbit and zoom in material, clay, or wireframe view. See connected parts, open edges, non-manifold edges, winding conflicts, and zero-area faces. |
| Repair | Highlight problem edges. Preview removing detached parts, filling eligible small holes, or separating pinched surfaces. |
| Refine | Rebuild the texture from a matching reference or eligible embedded image. Smooth eligible regions independently and compare before and after. |
| Keep and export | Save a revised copy to the local library and export a GLB. The original remains available. |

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

On one RTX 4050 Laptop GPU with 6 GB VRAM, a fresh character run took 20.97 seconds wall time and peaked at 2,885 MiB of sampled device memory. A separate CPU texture pass took 2.44 seconds. Results depend on the input and system.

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
