# Skeuos Phase 3 visual refinement

23 December 2026 · Windows preview · RTX 4050 Laptop GPU, 6,141 MiB

**Decision.** Keep Mini Turbo for shape generation. Run the texture pass on the CPU after the worker exits. Default it on for new Studio generations with a checkbox to opt out. Apply geometry smoothing only by explicit request. An existing asset stays untouched when previewing or saving a revision.

## Research and constraints

[Tencent's Hunyuan3D 2 repository](https://github.com/Tencent-Hunyuan/Hunyuan3D-2) lists 16 GB VRAM for the combined shape and texture pipeline. [Hunyuan3D 2.1](https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1) lists 21 GB for texture alone. Those are upstream requirements for different configurations from our local Mini Turbo worker. Their full pipelines exceed this laptop's capacity in the documented configurations.

The [Open3D mesh tutorial](https://www.open3d.org/docs/latest/tutorial/geometry/mesh.html#Taubin-filter) describes using opposing Laplacian filters to reduce shrinkage. Our Rust implementation uses two pairs of passes at 0.5 and −0.53, pins vertices near reported edge issues and strong changes in face orientation, moves UV duplicates together and caps movement at 18% of the shortest neighboring edge. It recomputes area-weighted normals. Smoothing can soften small features. It cannot reconstruct fingers or generate facial anatomy.

[Waechter et al.](https://download.mmag.hrz.tu-darmstadt.de/media/FB20/GCC/paper/Waechter-2014-LTB.pdf) discuss selecting source views and handling texture seams across photographs. [TEXTure](https://arxiv.org/abs/2302.01721) uses multiple viewpoints and generative painting. Our current input is one front image. We use its projected depth to distinguish visible surfaces from hidden ones. No extra diffusion model or external service runs.

## What changed

The original worker assigns triangles to atlas halves by their position relative to Z zero. Its rear estimate blends pixels from the extreme left and right borders. The character sample contains gray backdrop colors at those borders. The old output visibly spreads them across the character's back.

1. Use the cropped reference when available. Reuse Studio's uniform-background removal and preserve supplied alpha. Size the front atlas between 512 and 1,024 pixels per axis. Legacy previews can instead use an original embedded front texture. They cannot recover missing detail.
2. Rasterize triangle depth from the front. Select the front or estimated rear chart using triangle orientation and projected depth. Preserve chart assignment next to open edges so new seams do not interfere with hole filling.
3. Extend interior colors past the transparent fringe. Sample inset colors within each contiguous foreground span and smooth the rear estimate more vertically than horizontally. This reduces background bleed while retaining differences between limbs. UVs and render vertex counts may change even when the triangle positions stay identical.
4. Recheck the GLB. Reject changes in triangle, component, edge defect or degenerate counts. If automatic texture refinement cannot run, Studio keeps the worker's model and indicates the fallback. The manual preview caches its candidate in memory and saves those bytes to a new library asset.

## Verification

- One fresh run of the existing Windows worker on the character reference took 20.97 seconds wall time. The worker reported 18.27 seconds internally. Device-wide peak sampled usage was 2,885 MiB across 88 samples. The debug CLI texture step took another 2.44 seconds. These are single-run measurements. Sampling can miss peaks.
- A separate Windows test library exercised Generate with automatic texture refinement, surface-only preview and save, and reference reprojection with cancel. Both saved models kept 17,394 triangles. The new mesh had 12 open and two non-manifold edges before and after texture processing. A separate CLI repair then reduced both counts to zero.
- A separate local test compared the earlier repaired character with its refined copy. Both have 17,390 triangles, one part and zero flagged edge defects. We compared front, side and rear views under the same lighting. The comparison uses the matching original reference and both refinement options.
- The character's rear clothing has substantially less gray bleed and the front retains more facial detail. The back of the head is approximate, some side streaks remain and the hands are still simplified. An angled cottage reference still produces conspicuous stripes across the unseen roof. Use additional registered views for future work on these limitations.
- Offline tests passed for the geometry crate (18 tests) and Studio backend (two tests). The frontend production build passed with a bundle size warning. The preview uses a GNU Rust development build and the existing MSVC CUDA worker. No installer was rebuilt.
