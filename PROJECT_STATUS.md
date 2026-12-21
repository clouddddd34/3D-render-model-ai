# 3D Creator AI project status

This file is the source of project context for future sessions. Update it when a technical decision changes, a milestone is verified, or a blocker appears. Record the actual result and enough detail to reproduce it.

## Product direction

Build an original Windows desktop studio that turns a reference image into a textured 3D model. The first release should let a user import one image, generate a model locally, orbit and zoom in the viewport, and export a `.glb` file. Tripo Studio is a reference for the workflow. The application will use independently available model weights and run generation offline after setup, with no Python dependency or paid inference API.

Longevity is the priority. Keep the generation pipeline behind a small Rust interface that accepts an image and generation settings and returns a textured GLB. This gives us room to replace the model or inference runtime while preserving the application and existing projects.

## Current status

- The machine's NVIDIA GeForce RTX 4050 Laptop GPU was detected with 6,141 MiB of VRAM. Windows is the first platform.
- REA 7.2.0 and its skill were installed locally and registered with Codex. The MCP server answered a tool-list request, and REA was visible in Codex after restart. Use it as an optional development tool for observing workflows when needed.
- Tripo's publicly documented image-to-3D workflow was reviewed. No Tripo API was connected.
- Phase 1 runs as a Windows command-line tool. It accepts PNG, JPEG, and WebP images, reports progress, and writes a textured GLB. Two example files passed validation and opened in Three.js. The desktop interface is planned for Phase 2.
- The first model is **Hunyuan3D 2 Mini Turbo**. The original candidate, Stable Fast 3D, required gated Hugging Face access. Mini Turbo offered a downloadable FP16 checkpoint with all three network stages. The generator runs locally with Rust and CUDA. [Model card](https://huggingface.co/tencent/Hunyuan3D-2mini) and [license](HUNYUAN-LICENSE.txt)

## Run Phase 1

Use PowerShell in the repository root on Windows x64. This machine already has the files. On a new machine install Rust with the MSVC toolchain, Visual Studio 2022 C++ build tools and a CUDA 12.8 compatible NVIDIA driver. Run `./setup.ps1` once online to fetch the locked Rust dependencies, LibTorch and model weights. The downloads and extracted runtime use several GB in `%LOCALAPPDATA%\Creator3D`.

```powershell
.\run.ps1 --smoke
.\run.ps1 ".\reference.png" ".\output\my-model.glb"
```

Substitute your input path and use a new output name each time. The launcher runs Cargo offline and compiles on first use. For best results, start with a front view of a single object on a transparent background. The simple background remover uses color similarity from the corners and works best with plain backgrounds.

### Verified results on 2026-12-21

The Rust port loads the DINOv2 image encoder, diffusion transformer and VAE in sequence. It evaluates attention in chunks of 256 queries. Five diffusion steps use seed 42 and guidance 5. Surface Nets extracts the mesh from a smoothed 97 × 97 × 97 grid. The GLB embeds a 1024 × 512 PNG with separate front and rear regions.

| Input from Tencent's example set | Elapsed | Peak sampled VRAM | Triangles | GLB bytes |
| --- | ---: | ---: | ---: | ---: |
| [004.png](https://github.com/Tencent-Hunyuan/Hunyuan3D-2/blob/main/assets/example_images/004.png) | 22.35 s | 2,885 MiB | 55,220 | 1,885,160 |
| [052.png](https://github.com/Tencent-Hunyuan/Hunyuan3D-2/blob/main/assets/example_images/052.png) | 24.08 s | 2,885 MiB | 83,024 | 2,715,532 |

Measured once per input on the RTX 4050 Laptop GPU with driver 591.59, Rust 1.93, tch 0.23, LibTorch 2.10.0+cu128 and the Mini Turbo FP16 weights pinned in `setup.ps1`. The elapsed time starts inside the executable and ends after saving the GLB. It excludes compilation and downloads. Device-wide memory usage was sampled with `nvidia-smi` every 150 ms and may miss shorter peaks.

Both GLBs passed the Khronos glTF Validator with zero errors and warnings. Three.js renders from three angles showed the expected shape and front texture. Side and rear detail is approximate because the exporter projects the input and fills hidden regions with edge colors. The angled cottage sample shows stretching and some detached small parts. Improve texture projection, background isolation and small-component cleanup before targeting production assets.

## Proposed stack

| Layer | Technology | Reason |
| --- | --- | --- |
| Desktop shell and core | Tauri 2 and Rust | Package a Windows desktop app with local filesystem access and a Rust backend. |
| Interface | React, TypeScript, Vite, and Tailwind CSS | Build the studio interface with typed components and a fast development loop. |
| 3D viewport | Three.js and React Three Fiber | Load GLB assets and build interactive orbit, zoom, wireframe, and material previews. |
| Model inference | `tch-rs`, CUDA-enabled LibTorch, and SafeTensors | Load pretrained weights from Rust and use PyTorch's native tensor engine without a Python runtime. |
| Image processing | Rust `image` | Decode, isolate, resize and composite the subject locally. |
| Geometry | Rust and `fast-surface-nets` | Extract a triangle mesh from the model's occupancy field. Rust code projects the texture and packs the GLB. |
| Jobs | Tokio with one generation job at a time | Keep the interface responsive and avoid competing GPU allocations. |
| Storage | SQLite via `rusqlite` and local files | Store job and project metadata in SQLite and keep images and GLBs on disk. |
| Asset format | GLB (binary glTF) | Store geometry, materials, and textures in one file for preview and export. |

## Roadmap after the first milestone

1. **Desktop studio.** Add drag-and-drop import, job progress, a 3D viewport, an asset library, and GLB export.
2. **Mesh and texture tools.** Evaluate polygon reduction, retopology, repair, UV editing, retexturing, OBJ and STL export, and multi-view generation.
3. **Additional AI features.** Evaluate text-to-3D, segmentation, rigging, animation, and support for additional local models.

## Progress log

| Date | Progress | Next step |
| --- | --- | --- |
| 2026-12-21 | Verified GPU, connected REA to Codex, reviewed Tripo's public workflow, and documented the Rust-first architecture. | Run the Rust and CUDA smoke test on Windows. |
| 2026-12-21 | Phase 1 reached the offline image-to-GLB milestone on two inputs. Fixed CUDA linking and GLB bounds. | Connect the Rust generator to a Tauri viewport and surface its progress during generation. |
