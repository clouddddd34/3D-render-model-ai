# Creator3D Studio and Skeuos roadmap

Our goal is a local 3D studio where creators can generate, inspect, correct, and edit a model while retaining the original. Skeuos runs geometry work on the CPU so the generator can use GPU memory when needed.

## Achieved

| Milestone | Delivered | Evidence |
| --- | --- | --- |
| Studio foundation | Windows desktop app, local image-to-3D generation, reference editing, model library, viewport, and GLB export | [Studio history](PROJECT_STATUS.md) |
| Skeuos Phase 1 · Inspection | Procedural parts, mesh and texture checks, seam-aware connectivity, and previewable cleanup | [Geometry fixtures](geometry/tests/quality.rs) |
| Skeuos Phase 2 · Repair | Edge overlays, small-hole filling, four-face pinch separation, before-and-after inspection, and separate revisions | [Repair tests](geometry/tests/repair.rs) |
| Skeuos Phase 3 · Visual refinement | Depth-aware texture projection, estimated rear colors, optional smoothing, and an automatic texture pass after generation | [Phase 3 findings](geometry/PHASE3.md) |
| Skeuos Phase 4 · Two-view preview | Apply one rear or side image to an existing model, compare fixed camera angles, and save a copy. | [Phase 4 results](geometry/PHASE4.md) |
| Skeuos Phase 4.1 · Four-view preview | Combine a front texture with up to three extra images. Correct small alignment errors, choose visible surfaces, and blend colors across seams. | [Results and limits](geometry/PHASE4.md) |
| Phase 5 · Generation quality | Choose a seed and mesh resolution. Sample fine details near the surface, resolve ambiguous grid squares and inspect the result in Studio. | [Generation tests](geometry/PHASE5.md) |
| Skeuos Phase 6 · Region editor preview | Four clay views, connected selection, local brushes, outline fitting and checked copies. The same CPU operations are available as MCP previews. | [Phase 6 evidence](geometry/PHASE6.md) |
| Skeuos Phase 7 · AI-operated modeling | Scripted solids and assemblies, reference comparison, subdivision, face and region modeling, fit checks and reversible edits in Studio | [Modeling guide and acceptance checks](geometry/PHASE7.md) |
| Skeuos Phase 8 · Iterative creation | Assistant plans and bounded revisions, local profile fitting, per-view evaluation, rollback and explicit approval | [Manual and assisted comparisons](geometry/PHASE8.md#reproduce-the-comparison) |
| Skeuos Phase 9.1–9.3d · Characters | Body rigging, guided facial sculpting, gaze, modeled teeth and tongue, timed speech and animated GLB export | [Run the illustrated gallery](geometry/PHASE9.md#run-the-character-gallery) |
| Skeuos Phase 9.3e · Face study | Five-angle comparisons, reference overlays and eyelid contact during head turns | [Review the evidence](geometry/ANIME_FACE.md) |
| Skeuos Phase 9.3f · Head proportions | Cheek and jaw widths, lower-face length, front height matching and optional side fitting | [Fit a head in Studio](geometry/PHASE9.md#phase-93f--head-shape-and-profile) |
| Skeuos Phase 9.3g · Illustrated eyes | Layered iris color and highlights, lid-mounted lashes, brow relief and partial blink tests | [Try the eye controls](geometry/PHASE9.md#phase-93g--illustrated-eyes) |
| Skeuos Phase 9.3h · Cel lighting | Live light direction, shadow edge, softness, outlines and portable Studio settings | [Compare lighting on a moving rig](geometry/PHASE9.md#phase-93h--cel-lighting-and-outlines) |

## Phase 6 progress

| Step | Available now | Work still needed |
| --- | --- | --- |
| 6.1 · Evaluate | Four orthographic clay views, smaller-part highlights, local surface variation, displacement and topology checks | Compare more subjects, seeds and cameras. Evaluate self-intersections and visible defects. |
| 6.2 · Select | Click a visible surface, follow connected edges across UV seams and adjust a soft radius | Paint, subtract and persist multiple masks. |
| 6.3 · Refine | Smooth one region with normal-aware weights and pinned defect edges | Tune larger edits while retaining sharp folds. |
| 6.4 · Fit views | Use separate images or one spaced turnaround sheet to adjust horizontal contours in a selected region | Handle occlusion, inconsistent poses and internal silhouettes. Test on real paired photography. |
| 6.5 · Hair | [Multi-pass hair cleanup, guided outlines, local edge flips, native close-ups and movement maps](geometry/PHASE6.md) | Rebuild missing locks and distinguish intentional strands from debris. |
| 6.6 · Anatomy | Sharpen existing features or add local volume to manually selected areas | Research landmarks, topology changes for fused fingers and reconstruction of missing anatomy. |

The Ultra character generated at 257³ with seed 42 remains the unchanged local benchmark. The [assistant interface](geometry/ASSISTANTS.md) shares the editor's Rust implementation. Saving an assistant suggestion stays under creator control.

## Phase 7 delivered

[7.5 · Integration](geometry/PHASE7.md#edit-a-library-mesh) measures solid overlap, previews placement, attaches or cuts a part, and rebuilds a picked patch. Existing embedded images carry over on supported layouts. Assembly checks report unresolved pairs explicitly.

[7.4 · Construction](geometry/PHASE7.md#mesh-recipe-reference) adds midpoint subdivision, triangle extrusion and bevels. A source-bound recipe can combine up to eight modeling and brush operations. The Studio tests compare renders and saved bytes with the shared Rust preview, reject invalid edits and confirm that the original stays intact.

[7.3 · Visual guidance](geometry/ASSISTANTS.md#model-from-visual-references) exposes selected reference images, matched orthographic comparisons and revisions of named assembly steps. The assistant chooses the changes. Next, test more varied subjects and track improvements across independent camera views.

[7.2 · Build from instructions](geometry/PHASE7.md) adds scripted solids, union, subtraction, intersection, rotations, reusable nested groups and named assembly export. The 24-step bracket is a working example in Studio, the CLI and MCP.

[7.1 · Modeling recipes](geometry/PHASE7.md) introduces standalone box, cylinder and curved lock presets, profile extrusion, path subdivision and replay of single brush edits. Studio and MCP share the Rust implementation. Saved Studio models retain the recipe for revision.

## Phase 8 delivered

[Iterative creation](geometry/PHASE8.md) lets a compatible assistant plan, render, evaluate and revise within a host-limited budget. Studio also runs local fitting on supported profiles. The same-reference exercise improved the curved lock from 91.92% front and 90.49% side overlap after a manual edit to 95.61% and 95.77% after two fitting steps. The engine rejected a subsequent side regression and retained the earlier recipe. Saving requires a separate user action.

## Phase 9 in progress

[Phase 9.2](geometry/PHASE9.md#phase-92--fit-a-character) fits a 15-joint skeleton to supported A poses. Studio previews joint motion and saves a separate rigged model. The CLI also accepts manual joint placement.

[The facial detail study](geometry/FACIAL_DETAIL.md) led to seven-point alignment, a neutral sculpt and moving lids and lips. [Phase 9.3d](geometry/PHASE9.md#phase-93d--gaze-and-speech) adds gaze, teeth, tongue and timed speech. The exported GLB has 15 facial morph targets. [See the checks on Ultra, Ember and Tide](geometry/PHASE9.md#character-checks). Separate fingers, profile validation and more varied generated characters remain open.

[Phase 9.3e](geometry/ANIME_FACE.md) adds a repeatable visual comparison and fixes the blink seam in newly exported rigs. [Phase 9.3f](geometry/ANIME_FACE.md#phase-93f--test-the-head-shape) tests paired fitting on Lumen. [Phase 9.3g](geometry/PHASE9.md#phase-93g--illustrated-eyes) adds optional illustrated eyes. [Phase 9.3h](geometry/ANIME_FACE.md#phase-93h--move-the-light) adds live Cel lighting and outlines. Next, prototype editable hair and check how it frames the brow (9.3i). Follow that with expressive corrections, physics, VRM and a likeness review. The proposed order then returns to hands and fingers (9.4), full-body anatomy (9.5) and clothing (9.6).

## Longer-term direction

| Phase | Goal | Acceptance test |
| --- | --- | --- |
| 9 · Characters and rigging | Explore anatomy reconstruction, joint placement and skinning. | Check face and hand geometry, deformation across poses, and GLB round trips. |
| 10 · Integrated studio | Combine procedural, local generation and optional assistant workflows. | Finish and reopen a textured project with revision history, including a path independent of Hunyuan. |

## Proposed next milestones

These priorities describe intended work. They have no committed release dates.

| Priority | User outcome | How we will verify it |
| --- | --- | --- |
| Generation reliability | Cancel an in-progress generation and review small detached parts. | Test cancellation at each inference stage, check that no incomplete asset appears, then generate again. Expand quality comparisons across real inputs and multiple seeds. |
| Input and view alignment | Preview foreground masks, warn about clutter and let creators align real paired views. | Check busy backgrounds, shadows, mismatched poses and visibility at the arm and torso. |
| Generator choice | Keep the offline worker and test a second backend behind a common import and validation step. | Run both on identical inputs. Compare local and hosted options for mesh quality, editability, latency, cost and data sent. Require explicit opt-in before uploading. |
| Distribution and examples | Offer reproducible builds, comparison renders and a Windows installer. | Run mesh and frontend checks in CI and test on a clean Windows PC. |
| Geometry reliability | Import more GLB layouts, inspect residual defects and constrain topology repairs to selected regions. | Test intentional openings, intersections, UV seams, and disconnected parts. Reject changes that damage untouched regions. |
| Dimensioned modeling | Add a base or another precisely sized part to a generated model. | Reopen the saved recipe, change dimensions, undo, and check exported measurements and texture retention. |
| Solid operations | Extend supported GLB layouts and measure minimum clearance between assembly parts. | Exercise grazing, overlapping and coplanar inputs. Verify cavities, volume and topology after export. |
| Local AI editing | Describe an edit and see a validated proposal before applying it. | Replay the same operation deterministically. Ask for clarification on ambiguous targets and preserve the model when an operation fails. |

The [engineering plan](geometry/BUILD_PLAN.md) breaks down implementation and acceptance tests. Its P0–P3 work items are engineering priorities, separate from the numbered preview phases above.
