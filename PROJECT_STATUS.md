# 3D Creator AI project status

This file is the source of project context for future sessions. Update it when a technical decision changes, a milestone is verified, or a blocker appears. Record the actual result and enough detail to reproduce it.

## Product direction

Build an original Windows desktop studio that turns a reference image into a textured 3D model. The first release should let a user import one image, generate a model locally, orbit and zoom in the viewport, and export a `.glb` file. Tripo Studio is a reference for the workflow. The application will use independently available model weights and run generation offline after setup, with no Python dependency or paid inference API.

Longevity is the priority. Keep the generation pipeline behind a small Rust interface that accepts an image and generation settings and returns a textured GLB. This gives us room to replace the model or inference runtime while preserving the application and existing projects.

## First priority — Skeuos

Build **Skeuos**, our Rust geometry engine, as the shared quality layer for Studio outputs. Prioritize checks and reversible improvements to generated and cleaned assets before new modeling tools, AI commands or additional generators. Preserve existing files, textures and intentional separate parts. Track progress in the [Skeuos build plan](geometry/BUILD_PLAN.md).

## Current status

- **Phase 9.3h** adds [Cel lighting and outlines](geometry/PHASE9.md#phase-93h--cel-lighting-and-outlines) to Studio expression rigs. Skeuos stores the settings in GLB extras and preserves the original material and animation. The local run passed 88 geometry tests and 12 Studio tests. Headless WebGL checks covered Ember, Tide, Lumen and Ultra. Other viewers need a compatible shader to reproduce the Studio look.

- **Phase 9.3g** adds [illustrated eyes](geometry/PHASE9.md#phase-93g--illustrated-eyes) in Skeuos and Studio. The style is optional. It adds layered iris color, baked glints, tapered lashes and relief beneath the source brows. The [blink study](geometry/ANIME_FACE.md#phase-93g--check-the-eyes) checks both gaze directions on Ember and Tide. The illustrated style applies to expression rigs. Static sculpts retain the original eye artwork.

- **Phase 9.3f** adds [optional head shaping and profile fitting](geometry/PHASE9.md#phase-93f--head-shape-and-profile) to Skeuos and Studio. The [Lumen experiment](geometry/ANIME_FACE.md#phase-93f--test-the-head-shape) reduced median projected errors at both held-out angles while preserving the front coordinates. These results cover a synthetic mesh and known target. Manual profile marks, hair occlusion and integrated neck geometry need broader testing.

- **Phase 9.3e** adds [five-angle face comparisons](geometry/ANIME_FACE.md) to the gallery and local Ultra tests. The offline viewer supports optional reference overlays. Skeuos now closes the eyelids along a shared 3D seam and samples binding weights there. Three.js verified both seams during a head turn on all three exports. The local run passed 81 geometry and 10 Studio tests including opt-in cases. Next, test head proportions against independently aligned front and side drawings.

- **Phase 9.3d** adds [gaze and timed speech](geometry/PHASE9.md#phase-93d--gaze-and-speech) in Skeuos and Studio. The single-primitive GLB contains 15 body joints, 15 facial targets, 16 teeth, a tongue and a silent clip. The [CPU gallery](geometry/PHASE9.md#run-the-character-gallery) builds Ember and Tide from source. Three.js reopened both and the local Ultra export. The full local run passed 80 geometry tests and 10 Studio tests. Audio analysis, independent profile fitting and wider generated-character coverage remain open.

- **Phase 9.3c** adds [expression rigs](geometry/PHASE9.md#phase-93c--preview-expressions) to Skeuos and Studio. Independent blinks, brow raise, smile and jaw opening work alongside the body rig. Ultra passed front-view closure, motion and Three.js pose checks. Broader character validation remains open.
- **Phase 9.3b** adds [neutral face sculpting](geometry/PHASE9.md#phase-93b--sculpt-a-neutral-face) to Skeuos and Studio. The default Ultra sculpt adds 9,537 vertices while retaining the source texture and original UVs. The sculpted copy passed the head, elbow and knee pose checks after rigging. Depth is estimated from front guides.
- **Phase 9.3a** adds [facial alignment in Skeuos and Studio](geometry/PHASE9.md#phase-93a--align-facial-features). Studio saved an editable seven-anchor recipe and the CLI reproduced its projection and mesh contacts. The Ultra sample measured 1.30 reference pixels RMS on fitted anchors and a 6.66-pixel offset on the independent nose check.

- **Phase 9.3 research** adds a [facial detail benchmark and viewer](geometry/FACIAL_DETAIL.md). One subdivision pass on Ultra increased the triangle count fourfold with less than 0.0001 pixel of depth change across 9,380 sampled facial pixels. The next proposed milestone is an editable seven-anchor registration preview. No facial geometry was changed.

- **Phase 9.2** adds [automatic A-pose fitting and pose previews](geometry/PHASE9.md) to Studio, plus an editable skeleton through the Skeuos `fit-rig` command. The larger left/right 95th-percentile knee edge distortion fell from 46.15% to 31.98% on Ultra. Standard, High and Ultra use the same character. Test more characters before expanding pose support.

- **Phase 9.1** adds [manual rigging and GLB export](geometry/PHASE9.md) to the Skeuos CLI. The Ultra fixture reopened in Three.js with 15 joints. Lowering the neck pivot from 0.62 to 0.58 resolved excess edge compression in the sampled face region. The character geometry is unchanged. Anatomy reconstruction is still open.

- **Phase 8** adds [bounded iteration and local fitting](geometry/PHASE8.md). The guided lock exercise retained step 3 after step 4 reduced side overlap. A separate one-step test on the Ultra copy placed a lock against three shared views. Side overlap increased from 84.80% to 86.76% with front and rear unchanged. The library original remained byte-identical. These tests exercised the local MCP server with scripted requests.
- **Phase 7.4 and 7.5** add [source-bound editing](geometry/PHASE7.md#edit-a-library-mesh), mesh subdivision, face extrusion and beveling, connected patch replacement and scripted solid attachment or cutting. The Studio and MCP tests verify deterministic replay. The local Ultra fixture retained its original embedded image across these operations. Geometry integration runs on CPU.
- **Phase 7.3** adds a Studio MCP setup panel, explicit reference sharing, silhouette comparison and revisable assembly drafts. See the [visual test](geometry/PHASE7.md#phase-73--visual-guidance-for-assistants).

- **Phase 7.2** adds [scripted assembly modeling](geometry/PHASE7.md), Booleans on procedural solids, the design_assembly MCP tool and separate flat and named GLB exports. No provider account or image generator is required to replay scripts.

- **Phase 7.1** adds CPU extrusion, editable presets, four-view MCP proposals and [replayable modeling recipes](geometry/PHASE7.md). New parts are standalone. The generation worker is unchanged.

- **Phase 6.5 local preview** adds multi-pass sculpting, constrained edge flips on selected hair, sheet guidance, native detail views and displacement visualization. [Reproduce the measurements](geometry/PHASE6.md#reproduce-the-hair-benchmark).

- **Phase 6 preview** adds CPU clay renders, click selection, region brushes, silhouette fitting, checked copies and two visual MCP tools. [Phase 6](geometry/PHASE6.md) records reproducible tests and remaining character work. The generator and model weights are unchanged.

- **Phase 5** adds adaptive generation in the CUDA worker and mesh quality and seed controls in Studio. High is the Studio default. The CLI keeps the original 97³ resolution unless given a quality flag. See [verification and build notes](geometry/PHASE5.md).

- **Skeuos Phase 4.1** combines front, rear and side references on one existing model. [Assistant tools](geometry/ASSISTANTS.md) offer optional, local mesh inspection and repair previews over MCP. See the [measured results](geometry/PHASE4.md) and [roadmap](ROADMAP.md). The Studio milestones below track the earlier application rollout separately.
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

### Skeuos Phase 3 visual refinement

Launch Studio with `.\studio.ps1` from the repository root. Texture refinement is enabled by default for new generations. Disable **Refine texture after generation** for the previous worker output. For existing models, choose **Preview refinement** in Model information. Load the matching front view and select **Use loaded reference** to recover more source detail. Surface smoothing is optional. Compare Before and After, then save a separate copy. See the [research, tests and limits](geometry/PHASE3.md).

### Skeuos Phase 2 mesh repair

Select a model in Studio. In Skeuos mesh checks, highlight edges and choose either or both repair options. Preview repair compares the original and candidate at the same viewing angle. Save repaired copy from After or cancel to discard it. The developer build uses the existing CUDA worker and library. The installed Studio is unchanged.

### Clean up detached geometry

Select a model and scroll to **Skeuos mesh checks**. For supported disconnected meshes, choose **Preview cleanup** and inspect the largest component in 3D. Cancel to keep everything as-is or click **Save copy** to add the result to the library. The original stays available. This operation can remove intentional details and does not repair defects in the largest part.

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

1. **Skeuos output quality.** Phase 3 retains Phase 2 repair and adds CPU texture projection and optional smoothing. Next investigate additional views for unseen surfaces, texture seams and residual geometry defects.
2. **Skeuos editing.** Add dimensioned parts, editable assemblies and reversible mesh tools using the same checks.
3. **Generation and textures.** Evaluate multi-view generation, retexturing and additional export formats.
4. **Additional AI features.** Introduce validated local modeling commands after manual edits are reliable. Evaluate segmentation, rigging, animation, and support for additional local models.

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
| 2026-12-23 | Prioritized Skeuos. Four tests passed with cargo +stable-gnu test --locked --offline --manifest-path geometry/Cargo.toml. The inspect CLI found no zero-area triangles in six output GLBs and the sample collar. npm.cmd run build passed. Tauri cargo +stable-gnu check passed with externalBin disabled only for the check because the generator is packaged for MSVC. | Verify the packaged save flow on MSVC and add seam-aware topology checks. |
| 2026-12-23 | Skeuos topology, texture checks and reversible cleanup preview are in the desktop preview. Ten engine tests and one Tauri save test passed on stable-gnu. Native WebView2 showed legacy asset reports and cancel left the library count unchanged. A separate frontend harness tested save with simulated IPC. The real cottage CLI copy retained all 81,184 surviving triangles with unchanged vertex records and the same 367,826 PNG bytes. | Highlight problem edges and compare diagnostics. The preview uses the existing MSVC generator. Test new generation and the full installer separately. |
| 2026-12-23 | Skeuos Phase 2 passed 16 geometry tests and two Studio tests on stable-gnu. Built the frontend and custom-protocol Windows preview with the existing MSVC worker copied alongside. Native WebView2 verified both individual repairs, combined comparison and cancel. A temporary library verified saving a separate byte-identical preview. Character open edges fell from 12 to 0 and non-manifold edges from 3 to 0. Original corner UVs, normals and PNG bytes match. | Test more generated assets and investigate remaining edge cases. Fresh generation and the installer were not tested in this phase. |
| 2026-12-23 | Phase 3 CPU texture refinement and optional surface smoothing passed 18 geometry tests, two backend tests and a Windows test in a separate library. The 17,390-triangle repaired character retained one part and zero flagged edges. See geometry/PHASE3.md for research, timings and test details. | Investigate multi-view references for back and side detail. |
