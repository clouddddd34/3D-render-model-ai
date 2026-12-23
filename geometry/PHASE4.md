# Skeuos Phase 4.1 · Four-view texture preview

Combine a front texture with one, two or three additional images on a supported Studio model. The **Rear**, **Side +X** and **Side −X** slots appear together under **Skeuos refinement**. Use the same pose and similar lighting for all views. A saved Phase 3 model can provide the front directly. To rebuild a saved multi-view model, load the original front image, select **Use loaded reference**, and supply all desired extra views again.

## Changes since Phase 4

- Each additional view starts with a foreground crop. A silhouette search adjusts position and scale independently along each axis. Corrections are bounded to 6.25% translation and 12.5% resizing per axis. The original fit stays in place unless intersection over union improves by at least 0.005. Less than 50% overlap blocks the preview.
- For each triangle, Skeuos considers the centroid and six additional points near its edges and corners. It checks the foreground mask, camera depth and face orientation, choosing the most direct eligible camera. The order of input files does not affect the result.
- Adjacent secondary views blend toward a shared seam color. The base texture remains unchanged. Feathering stops when adjacent pixels jump sharply in depth. This limits color transfer between a sleeve and the body behind it. Each additional view must contribute triangles.
- The GLB records camera names, fit adjustments, silhouette overlap and triangle counts in `asset.extras.skeuosFit`. The output omits image paths. See the [CLI examples](README.md#phase-41-four-view-texturing).

## Verification on 23 December 2026

The original Phase 4 synthetic test stamped a gold motif at a fixed position on every test image. This placed it on the arm in both side images. The replacement test uses a 3D position on the back so each view renders the same design. Fixed front, left, right and rear renders showed the emblem on the back only. Some streaks remained along the sleeves. The fixtures use the same pose and geometry, so they cannot establish quality on photographs. The alignment test also uses a deliberately displaced mask.

| Source | Triangles assigned |
| --- | ---: |
| Base texture including fallback | 7,306 |
| Rear | 4,890 |
| Side +X | 2,539 |
| Side −X | 2,655 |

The combined GLB had 17,390 triangles, one connected part, and zero open edges, non-manifold edges, winding conflicts or degenerate faces. One packaged debug CLI run took 2.67 seconds with a sampled peak process working set of 46.5 MiB. This measures the texture pass on a previously generated model. A separate Windows test checked the file picker, duplicate prevention, removal, four camera angles, comparison, cancellation and saving. The saved file matched the CLI result byte for byte. The original hash stayed unchanged.

The model shape still comes from one image. Extra views cannot recover missing fingers, change the pose or align arbitrary camera perspectives. Different lighting and colors can remain visible across seams.

## Earlier Phase 4 two-view test

The sections below describe the previous single-extra-image build. The camera conventions still apply.

An existing textured Studio model can take one extra image in **Skeuos refinement**. The operation runs on the CPU. It does not invoke the CUDA worker or change the generation defaults.

## Choosing images

Use a single subject in the same pose, shot straight on with similar lighting. Transparent backgrounds work best. Studio also attempts to remove uniform backgrounds. Avoid turnarounds with several figures in one file.

| Camera position | What the extra image should show | CLI flag |
| --- | --- | --- |
| Rear | The subject from behind, without manual mirroring | `--rear` |
| Side +X | Profile with the subject facing left in the image | `--positive-x` |
| Side −X | Profile with the subject facing right in the image | `--negative-x` |

The preview starts at the selected angle. Check **Before** and **After** from the side as well. Save a separate copy only if the projection lines up. A saved Phase 3 texture can be reused directly. For earlier Studio files, Skeuos builds the base from the eligible embedded front texture or a supplied front reference. To replace a second view, supply the original front reference and select **Use loaded reference**. This prevents repeated atlas growth.

## How it works

Skeuos fits the foreground bounds to an orthographic projection of the mesh. It rejects a second view when the intersection of the foreground and projected silhouette is below half their union. This coarse check cannot verify identity or pose.

The new image gets a separate part of the atlas. A triangle must face that camera more directly than the front camera and pass depth and foreground checks at four interior points. Faces next to open edges retain the base mapping for subsequent repairs. Skeuos blends the added image toward the original along shared edges. A new copy must preserve triangle, component, degenerate face and edge defect counts.

## Verification on 23 December 2026

The fixture was a Phase 3 character with 17,390 triangles and one connected component. A synthetic orthographic render of the same geometry carried an asymmetric gold emblem and bands. Fixed front, side and rear renders showed the new detail on the back and preserved the front appearance. Feathering softened the transition at the silhouette. Some side streaks and color differences remained. All three outputs retained one part and zero open or non-manifold edges.

| Extra view | Wall time | Peak process working set |
| --- | ---: | ---: |
| Rear | 2.63 s | 23.2 MiB |
| Side +X | 1.61 s | 22.8 MiB |
| Side −X | 1.61 s | 22.8 MiB |

These are single Windows GNU debug CLI runs on a laptop with an RTX 4050 and 6,141 MiB VRAM. They include process startup and file I/O. The maximum reported device memory use across 52 samples was 0 MiB. Sampling can miss peaks. Studio rendering and generation are outside this measurement.

Tests cover asymmetric view orientation, occlusion, overlap rejection, invalid input, atlas reuse and rebuilding. A Windows Studio test in a separate library exercised the native file picker, angle menu, comparison, cancellation, removal and saving a copy. The original GLB hash stayed unchanged.

The extra images were generated test patterns. Quality on real paired photographs remains unverified. Strong perspective differences, occlusion, lighting changes and pose differences can leave seams or misaligned details. Surfaces hidden from both cameras still rely on the base texture.
