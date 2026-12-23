# Phase 5 · Adaptive mesh generation

Studio offers three mesh quality levels at generation time. Choose **High** first. Try **Ultra** when smaller features matter and inspect disconnected parts before saving an edited copy. For comparisons, keep the reference image, seed and texture setting fixed. In **Clay** view, inspect the actual shape of the hair, collar, sleeves, and hands. Changing quality requires a new generation.

## Command line

The generator defaults to Standard and seed 42 for existing scripts. The desktop app defaults to High and seed 42. The seed accepts integers from 0 through 4294967295. Each output path must be new.

~~~powershell
.\run.ps1 reference.png standard.glb --quality standard --seed 42
.\run.ps1 reference.png high.glb --quality high --seed 42
.\run.ps1 reference.png ultra.glb --quality ultra --seed 42
~~~

The worker records the grid side length and seed in `asset.extras.creator3d`. Skeuos carries these values into the inspection report. Older models can omit them. The same seed controls the initial noise. Exact results may vary with drivers, hardware and model versions.

## Character comparison

Measured on 23 December 2026 with the same front image, seed 42, Hunyuan3D Mini Turbo and an RTX 4050 Laptop GPU with 6,141 MiB VRAM. Times cover the standalone worker including startup and original GLB export. The optional Studio CPU texture pass runs separately.

| Grid | Neural field samples | Wall time | Triangles | Connected parts | Peak sampled GPU memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| Standard 97³ | 912,673 | 13.85 s | 17,408 | 1 | 2,885 MiB |
| High 193³ | 1,079,582 | 13.70 s | 76,236 | 1 | 2,885 MiB |
| Ultra 257³ | 2,454,708 | 16.52 s | 143,208 | 4 | 2,885 MiB |

All three outputs had zero flagged open edges, non-manifold edges, winding conflicts and degenerate triangles. Ultra had 116 triangles outside its largest component. High showed a distinct thumb, clearer hair edges, a collar and additional garment folds. Fingers and facial anatomy remain simplified. The original pre-change character run produced 17,394 triangles, 12 open edges and two non-manifold edges.

A separate dense 193³ control evaluated all 7,189,057 points in 27.19 s. The adaptive run used approximately 15% as many neural queries. Both files had identical index buffers and embedded texture bytes. The maximum vertex displacement was 0.00001093 in model coordinates, roughly 0.001 grid cells. This comparison measures extraction fidelity on one example. Thin features entirely missed by the first grid can still disappear.

For a second input, a cottage at seed 42 produced 79,380 triangles and 8 parts at Standard, and 346,924 triangles and 18 parts at High. The High run took 14.92 s with 2,885 MiB sampled GPU usage. Both outputs had zero flagged edge defects. More geometry can include more fragments. Use the cleanup preview to judge whether detached objects are intentional.

These are individual runs. Startup costs and competing applications can affect timing. GPU usage was sampled device-wide at a requested interval of 125 ms. Peaks between samples may be missed.

## How it works

1. Encode the image and generate the latent shape once. Standard evaluates a 97³ grid. High starts at 97³ and Ultra at 129³.
2. Find coarse cells whose corners cross the surface. Reuse existing nodes, query intermediate points in a surrounding band, and interpolate same-sign regions farther away. Batches stay at or below 9,409 points regardless of output resolution.
3. Smooth the field on the final grid. At ambiguous checkerboard squares, change a low-magnitude sample only if it reduces the number of incident ambiguities. High and Ultra suppress isolated occupied samples without a face neighbor. This can remove tiny features. Larger separate parts stay available for review.
4. Extract the entire grid with Surface Nets, including the positive boundary planes. Check the exported model in Skeuos. These checks do not certify printability.

## Windows preview

The preview uses a GNU Rust Studio shell and an MSVC-target Rust worker linked using Rust's bundled linker, Microsoft libraries and cached Rust dependencies. The machine lacked the Visual Studio linker. The normal Visual Studio build and NSIS installer were not verified. In a separate Studio library, the seed-42 High output matched the manually texture-refined CLI file byte for byte. Seed 17 produced a different High model with 75,444 triangles. Studio also rejected an out-of-range seed and retained the four-view controls.
