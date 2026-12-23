# Phase 5 · Archived character fixtures

The former image reconstruction pipeline has been removed. These historical measurements explain the Standard, High and Ultra fixture names used by later tests. Existing GLBs can still carry their original grid size and seed in `asset.extras.creator3d`. For current tools see the [Skeuos guide](README.md).

## Character comparison

Measured on 23 December 2026 with the same front image, seed 42, and an RTX 4050 Laptop GPU with 6,141 MiB VRAM. Times cover the standalone worker including startup and original GLB export. The optional Studio CPU texture pass runs separately.

| Grid | Neural field samples | Wall time | Triangles | Connected parts | Peak sampled GPU memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| Standard 97³ | 912,673 | 13.85 s | 17,408 | 1 | 2,885 MiB |
| High 193³ | 1,079,582 | 13.70 s | 76,236 | 1 | 2,885 MiB |
| Ultra 257³ | 2,454,708 | 16.52 s | 143,208 | 4 | 2,885 MiB |

All three outputs had zero flagged open edges, non-manifold edges, winding conflicts and degenerate triangles. Ultra had 116 triangles outside its largest component. High showed a distinct thumb, clearer hair edges, a collar and additional garment folds. Fingers and facial anatomy remain simplified. The original pre-change character run produced 17,394 triangles, 12 open edges and two non-manifold edges.

A separate dense 193³ control evaluated all 7,189,057 points in 27.19 s. The adaptive run used approximately 15% as many neural queries. Both files had identical index buffers and embedded texture bytes. The maximum vertex displacement was 0.00001093 in model coordinates, roughly 0.001 grid cells. This comparison measures extraction fidelity on one example. Thin features entirely missed by the first grid can still disappear.

For a second input, a cottage at seed 42 produced 79,380 triangles and 8 parts at Standard, and 346,924 triangles and 18 parts at High. The High run took 14.92 s with 2,885 MiB sampled GPU usage. Both outputs had zero flagged edge defects. More geometry can include more fragments. Use the cleanup preview to judge whether detached objects are intentional.

These are individual runs. Startup costs and competing applications can affect timing. GPU usage was sampled device-wide at a requested interval of 125 ms. Peaks between samples may be missed.
