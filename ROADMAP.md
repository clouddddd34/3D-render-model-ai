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

The [optional assistant tools](geometry/ASSISTANTS.md) use a local MCP connection. An SDK test covered inspection, an in-memory repair and a separate dimensioned ring. The current preview uses aligned synthetic views for verification. Real paired photographs and inconsistent poses remain to be evaluated.

## Proposed next milestones

These priorities describe intended work. They have no committed release dates.

| Priority | User outcome | How we will verify it |
| --- | --- | --- |
| Generation reliability | Cancel an in-progress generation and review small detached parts. | Test cancellation at each inference stage, check that no incomplete asset appears, then generate again. Expand quality comparisons across real inputs and multiple seeds. |
| Input and view alignment | Preview foreground masks, warn about clutter and let creators align real paired views. | Check busy backgrounds, shadows, mismatched poses and visibility at the arm and torso. |
| Generator choice | Keep the offline worker and test a second backend behind a common import and validation step. | Run both on identical inputs. Compare local and hosted options for mesh quality, editability, latency, cost and data sent. Require explicit opt-in before uploading. |
| Distribution and examples | Offer reproducible builds, comparison renders and a Windows installer. | Run mesh and frontend checks in CI and test on a clean Windows PC. |
| Geometry reliability | Import more GLB layouts, inspect residual defects and click to select repair regions. | Test intentional openings, intersections, UV seams, and disconnected parts. Reject changes that damage untouched regions. |
| Dimensioned modeling | Add a base or another precisely sized part to a generated model. | Reopen the saved recipe, change dimensions, undo, and check exported measurements and texture retention. |
| Solid operations | Cut, combine, and reshape supported parts. | Exercise grazing, overlapping and coplanar inputs. Verify cavities, volume and topology after export. |
| Local AI editing | Describe an edit and see a validated proposal before applying it. | Replay the same operation deterministically. Ask for clarification on ambiguous targets and preserve the model when an operation fails. |

The [engineering plan](geometry/BUILD_PLAN.md) breaks down implementation and acceptance tests. Its P0–P3 work items are engineering priorities, separate from the numbered preview phases above.
