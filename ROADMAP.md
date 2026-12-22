# Creator3D Studio and Skeuos roadmap

Our goal is a local 3D studio where creators can generate, inspect, correct, and edit a model while retaining the original. Skeuos runs geometry work on the CPU so the generator can use GPU memory when needed.

## Achieved

| Milestone | Delivered | Evidence |
| --- | --- | --- |
| Studio foundation | Windows desktop app, local image-to-3D generation, reference editing, model library, viewport, and GLB export | [Studio history](PROJECT_STATUS.md) |
| Skeuos Phase 1 · Inspection | Procedural parts, mesh and texture checks, seam-aware connectivity, and previewable cleanup | [Geometry fixtures](geometry/tests/quality.rs) |
| Skeuos Phase 2 · Repair | Edge overlays, small-hole filling, four-face pinch separation, before-and-after inspection, and separate revisions | [Repair tests](geometry/tests/repair.rs) |
| Skeuos Phase 3 · Visual refinement | Depth-aware texture projection, estimated rear colors, optional smoothing, and an automatic texture pass after generation | [Phase 3 findings](geometry/PHASE3.md) |

Phase 3 is a development preview. It preserves the ability to inspect and repair a model after texturing. The most visible remaining problem is that a single front image cannot describe the back of an object.

## Proposed next milestones

These priorities describe intended work. They have no committed release dates.

| Priority | User outcome | How we will verify it |
| --- | --- | --- |
| Multi-view texturing | Supply a matching side or rear image to improve surfaces hidden in the front view. | Compare fixed-angle renders against the single-view baseline, inspect seams, and report time and peak memory on a 6 GB GPU. |
| Geometry reliability | Inspect residual defects and choose specific regions for repair. | Test intentional openings, intersections, UV seams, and disconnected parts. Reject changes that damage untouched regions. |
| Dimensioned modeling | Add a base or another precisely sized part to a generated model. | Reopen the saved recipe, change dimensions, undo, and check exported measurements and texture retention. |
| Solid operations | Cut, combine, and reshape supported parts. | Exercise grazing, overlapping and coplanar inputs. Verify cavities, volume and topology after export. |
| Local AI editing | Describe an edit and see a validated proposal before applying it. | Replay the same operation deterministically. Ask for clarification on ambiguous targets and preserve the model when an operation fails. |

The [engineering plan](geometry/BUILD_PLAN.md) breaks down implementation and acceptance tests. Its P0–P3 work items are engineering priorities, separate from the numbered preview phases above.
