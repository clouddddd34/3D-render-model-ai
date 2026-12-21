# 3D Creator AI project status

This file is the source of project context for future sessions. Update it when a technical decision changes, a milestone is verified, or a blocker appears. Record the actual result and enough detail to reproduce it.

## Product direction

Build an original Windows desktop studio that turns a reference image into a textured 3D model. The first release should let a user import one image, generate a model locally, orbit and zoom in the viewport, and export a `.glb` file. Tripo Studio is a reference for the workflow. The application will use independently available model weights and run generation offline after setup, with no Python dependency or paid inference API.

Longevity is the priority. Keep the generation pipeline behind a small Rust interface that accepts an image and generation settings and returns a textured GLB. This gives us room to replace the model or inference runtime while preserving the application and existing projects.

## Current status

- The machine's NVIDIA GeForce RTX 4050 Laptop GPU was detected with 6,141 MiB of VRAM. Windows is the first platform.
- REA 7.2.0 and its skill were installed locally and registered with Codex. The MCP server answered a tool-list request, and REA was visible in Codex after restart. Use it as an optional development tool for observing workflows when needed.
- Tripo's publicly documented image-to-3D workflow was reviewed. No Tripo API was connected.
- Phase 1 runs as a Windows command-line tool. It accepts PNG, JPEG, and WebP images, reports progress, and writes a textured GLB. Two example files passed validation and opened in Three.js.
- Phase 2 adds a Tauri desktop studio with image import, live generation progress, a persistent model library, an orbitable 3D viewport, and native GLB export.
- The first model is **Hunyuan3D 2 Mini Turbo**. The original candidate, Stable Fast 3D, required gated Hugging Face access. Mini Turbo offered a downloadable FP16 checkpoint with all three network stages. The generator runs locally with Rust and CUDA. [Model card](https://huggingface.co/tencent/Hunyuan3D-2mini) and [license](HUNYUAN-LICENSE.txt)

## Run the desktop studio

From the repository root on Windows, install Node.js, run `npm ci` once, and complete the generator setup below. Launch with `.\studio.ps1`. Use `.\studio.ps1 -Build` to produce the Windows x64 installer under `src-tauri/target/release/bundle/nsis`. The installer bundles the generator executable. The studio reads the model weights and LibTorch from the same setup directory as the CLI.

Import a PNG, JPEG, or WebP using the file picker or drag and drop. Use the × on the image to clear the reference, or the × on the edited preview to discard just that version. Click **Generate** to run the CUDA worker and see the active stage and elapsed time. Inspect the result in material, clay, or wireframe mode. The model panel shows mesh counts and size, and the bottom library shows previews rendered from the saved GLBs. Use **Export GLB** to copy a model to another folder.

Keyboard shortcuts are **Ctrl+O** to open an image, **Ctrl+Enter** to generate, **Ctrl+E** to export, and **F** to frame the model.

### Edit a reference with an instruction

Run `.\setup.ps1 -ImageEditor` once and reopen Studio. This fetches about 2.1 GB of additional weights for InstructPix2Pix. Import a reference, expand **Edit reference**, enter an instruction such as “Turn it into a bronze statue,” and click **Preview edit**. Select **Original** or **Edited** to choose which image feeds **Generate**. The image editor runs locally in Rust and CUDA using the same LibTorch installation as mesh generation.

On the RTX 4050, the bronze example took about 20 seconds including CLI startup, with a 2,237 MiB peak sampled by `nvidia-smi`. The model can change unintended features. For example, the request “Make the blue roof red” recolored the walls of the sample cottage. Review the preview before generating. [InstructPix2Pix checkpoint](https://huggingface.co/timbrooks/instruct-pix2pix/tree/31519b5cb02a7fd89b906d88731cd4d6a7bbf88d)

### Clean up detached geometry

Select a generated model and click **Keep largest component** in the model panel. Studio saves and selects a new library asset containing the component with the most triangles. The operation keeps the original model and the embedded texture. Use it on models where detached parts are unwanted.

The studio runs the existing Rust generator as a child process, with one GPU job at a time. The app stores each finished GLB and its metadata under `%LOCALAPPDATA%\com.creator3d.studio\models`. Windows WebView2 renders the embedded React and Three.js interface in the installed app.

## Run the generator directly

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
| Interface | React, TypeScript, Vite, and CSS | Build the studio interface with typed components and local styles. |
| 3D viewport | Three.js | Load GLB assets and provide interactive orbit, zoom, wireframe, and material previews. |
| Model inference | `tch-rs`, CUDA-enabled LibTorch, and SafeTensors | Load pretrained weights from Rust and use PyTorch's native tensor engine without a Python runtime. |
| Image processing | Rust `image` | Decode, isolate, resize and composite the subject locally. |
| Geometry | Rust and `fast-surface-nets` | Extract a triangle mesh from the model's occupancy field. Rust code projects the texture and packs the GLB. |
| Jobs | Tauri worker and a CUDA child process | Keep the interface responsive and limit the studio to one generation job at a time. |
| Storage | Local GLB files and JSON metadata | Reopen generated assets after restarting the studio. |
| Asset format | GLB (binary glTF) | Store geometry, materials, and textures in one file for preview and export. |

## Roadmap after the first milestone

1. **Desktop studio.** Implemented image import, job progress, a 3D viewport, a persistent asset library, and GLB export.
2. **Mesh and texture tools.** Keep-largest-component cleanup works on Studio GLBs. Evaluate polygon reduction, retopology, repair, UV editing, retexturing, OBJ and STL export, and multi-view generation.
3. **Additional AI features.** Evaluate text-to-3D, segmentation, rigging, animation, and support for additional local models.

## Progress log

| Date | Progress | Next step |
| --- | --- | --- |
| 2026-12-21 | Verified GPU, connected REA to Codex, reviewed Tripo's public workflow, and documented the Rust-first architecture. | Run the Rust and CUDA smoke test on Windows. |
| 2026-12-21 | Phase 1 reached the offline image-to-GLB milestone on two inputs. Fixed CUDA linking and GLB bounds. | Connect the Rust generator to a Tauri viewport and surface its progress during generation. |
| 2026-12-21 | Verified native image selection, CUDA generation and progress, GLB display, viewport modes, library persistence after restart, and byte-identical GLB export. Built the Windows installer and launched the release executable with Vite stopped. | Improve texture projection, detached geometry cleanup, and background isolation. |
| 2026-12-21 | Redesigned the studio with docked panels, an indeterminate stage display, real mesh statistics and library thumbnails. Used the supplied logo for the native Windows app and installer icons. | Continue mesh and texture improvements. |
| 2026-12-21 | Verified local prompt editing, original and edited reference selection, and generation of a 51,918-triangle GLB from the edited reference. Added Phase 3 component cleanup and removed 1,840 detached triangles from the cottage while preserving its embedded texture. | Evaluate topology reduction and texture improvements. |
| 2026-12-21 | Fixed the Windows release policy that blocked the viewport and library from loading embedded GLB textures. Tested a single-view character crop in 21.14 seconds. The front colors and silhouette carry through, while the side and rear still show projection artifacts. | Improve single-view character detail and add multi-view conditioning. |
| 2026-12-21 | Fixed uniform background removal for screenshots with a thin, contrasting border. Regenerated the cropped character in 19.80 seconds. The GLB passed validation and the front no longer shows the wide background bands. | Improve projection and use additional views for side and rear detail. |
