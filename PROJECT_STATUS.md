# 3D Creator AI project status

This file is the source of project context for future sessions. Update it when a technical decision changes, a milestone is verified, or a blocker appears. Record the actual result and enough detail to reproduce it.

## Product direction

Build an original Windows desktop studio that turns a reference image into a textured 3D model. The first release should let a user import one image, generate a model locally, orbit and zoom in the viewport, and export a `.glb` file. Tripo Studio is a reference for the workflow. The application will use independently available model weights and run generation offline after setup, with no Python dependency or paid inference API.

Longevity is the priority. Keep the generation pipeline behind a small Rust interface that accepts an image and generation settings and returns a textured GLB. This gives us room to replace the model or inference runtime while preserving the application and existing projects.

## Current status

- The machine's NVIDIA GeForce RTX 4050 Laptop GPU was detected with 6,141 MiB of VRAM. Windows is the first platform.
- REA 7.2.0 and its skill were installed locally and registered with Codex. The MCP server answered a tool-list request, and REA was visible in Codex after restart. Use it as an optional development tool for observing workflows when needed.
- Tripo's publicly documented image-to-3D workflow was reviewed. No Tripo API was connected.
- The architecture below is a proposal. The app, Rust inference port, and GPU benchmark are still pending. The published Stable Fast 3D memory figure does not establish that our pipeline will fit this machine.

## Proposed stack

| Layer | Technology | Reason |
| --- | --- | --- |
| Desktop shell and core | Tauri 2 and Rust | Package a Windows desktop app with local filesystem access and a Rust backend. |
| Interface | React, TypeScript, Vite, and Tailwind CSS | Build the studio interface with typed components and a fast development loop. |
| 3D viewport | Three.js and React Three Fiber | Load GLB assets and build interactive orbit, zoom, wireframe, and material previews. |
| Model inference | `tch-rs`, CUDA-enabled LibTorch, and SafeTensors | Load pretrained weights from Rust and use PyTorch's native tensor engine without a Python runtime. |
| Image processing | Rust `image` and `fast_image_resize` | Decode and resize inputs locally. Evaluate background removal separately. |
| Geometry | Rust, `nalgebra`, and `meshopt` | Handle geometry calculations and optimize meshes. UV unwrapping and texture baking need their own implementations or native libraries. |
| Jobs | Tokio with one generation job at a time | Keep the interface responsive and avoid competing GPU allocations. |
| Storage | SQLite via `rusqlite` and local files | Store job and project metadata in SQLite and keep images and GLBs on disk. |
| Asset format | GLB (binary glTF) | Store geometry, materials, and textures in one file for preview and export. |

Start with **Stable Fast 3D (SF3D)** as the candidate model. Its reference implementation reconstructs a textured GLB from one image and documents about 6 GB of VRAM for default single-image inference. The Rust path needs to reproduce input preparation, model execution, mesh extraction, UV unwrapping, texture baking, and GLB export. The model weights require Hugging Face access for the initial download. Rust and the reference implementation can use the same underlying tensor engine, so performance and memory improvements need to be measured. [Stable Fast 3D repository](https://github.com/Stability-AI/stable-fast-3d) · [tch-rs documentation](https://github.com/LaurentMazare/tch-rs)

## First milestone

Produce one genuine textured GLB from one reference image on the RTX 4050, entirely offline after setup and with no Python dependency.

1. Verify that Rust can load CUDA-enabled LibTorch and run a tensor on the laptop GPU.
2. Load the SF3D weights from disk and implement the single-image generation path through GLB export.
3. Run the full pipeline with a clean, single-object image. Record the GPU and driver, model and runtime versions, settings, elapsed time, peak dedicated VRAM, and output file size. Open the asset in a GLB viewer or Blender to verify the geometry and textures.
4. If memory is tight, test lower texture resolution first, then measure mixed precision, chunked work, or CPU offload where applicable. Treat 512, 1024, and 2048 pixel textures as candidate settings until measured.

## Roadmap after the first milestone

1. **Desktop studio.** Add drag-and-drop import, job progress, a 3D viewport, an asset library, and GLB export.
2. **Mesh and texture tools.** Evaluate polygon reduction, retopology, repair, UV editing, retexturing, OBJ and STL export, and multi-view generation.
3. **Additional AI features.** Evaluate text-to-3D, segmentation, rigging, animation, and support for additional local models.

## Progress log

| Date | Progress | Next step |
| --- | --- | --- |
| 2026-12-21 | Verified GPU, connected REA to Codex, reviewed Tripo's public workflow, and documented the Rust-first architecture. | Run the Rust and CUDA smoke test on Windows. |
