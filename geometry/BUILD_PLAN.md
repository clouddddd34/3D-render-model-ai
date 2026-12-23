# Skeuos — Creator3D engine build plan

Research snapshot • 23 December 2026 • Windows desktop • Independent Rust implementation

**First release goal.** Run Skeuos on every newly generated or cleaned Studio model. Identify invalid mesh data before saving, explain quality issues in the model panel and preserve the original asset. Prioritize this shared path ahead of new modeling features.

**Implemented in source.** The Skeuos CLI builds hollow rotational parts and inspects both local GLB layouts. Studio calls the same inspector before committing a new asset. Invalid position or index data aborts the save. Zero-area faces are reported without modifying geometry. Older assets remain readable without reports. Exporting a saved file still copies its original bytes.

## Phase 9 implementation and acceptance

[Phase 9.3i](PHASE9.md#phase-93i--editable-hair) builds a scalp and tapered hair from a saved expression rig. Check closed surfaces, eye visibility, head binding and repeatable edits on Ember and Tide. Hair physics and removal of existing painted hair remain open.

[Phase 9.3h](PHASE9.md#phase-93h--cel-lighting-and-outlines) adds live Cel shading and silhouette outlines. Skeuos checks the preset and preserves the binary data. The [WebGL comparison](tests/cel-view.js) checks each control, a turning blink and restoration of the standard material.

[Phase 9.3g](PHASE9.md#phase-93g--illustrated-eyes) adds illustrated eye surfaces to expression rigs. The gallery compares the source and illustrated treatments, then checks that visible panel area shrinks through five blink positions at three angles and reaches zero at closure for either horizontal gaze.

[Phase 9.3e](ANIME_FACE.md) compares front, oblique and profile views and tests lid contact under skinning. [9.3f](ANIME_FACE.md#phase-93f--test-the-head-shape) compares the depth sculpt with front-only and paired-view head fitting on Lumen. Both held-out 35° views improved. Test independent artwork and repeated annotations next.

[Phase 9.3d](PHASE9.md#phase-93d--gaze-and-speech) adds linked or independent gaze, teeth, tongue and timed mouth poses. Run the [CPU gallery and Three.js checks](PHASE9.md#run-the-character-gallery) on Ember and Tide. The Ultra fixture additionally checks body deformation and measures eye, lining and oral visibility in a fixed front crop.

The [facial detail study](FACIAL_DETAIL.md) covers the Phase 9.3 benchmark, prior work and proposed acceptance checks. [Phase 9.3a](PHASE9.md#phase-93a--align-facial-features) maps visible facial points to the unskinned mesh and measures independent check points in reference pixels. [Phase 9.3b](PHASE9.md#phase-93b--sculpt-a-neutral-face) adds a neutral sculpt with optional local subdivision and three-angle comparisons. [Phase 9.3c](PHASE9.md#phase-93c--preview-expressions) adds independent blinks, raised brows, a smile and jaw opening. Verify closure and combined motion in the exported rig.

The [rigging preview](PHASE9.md) supports manual joints and automatic A-pose fitting. Studio previews joint motion before saving. The benchmark measures elbow and knee distortion at three resolutions of one character. Next, test different characters and proportions, assess joint folds, and evaluate hand and face topology against landmarks.

## Phase 8 implementation and acceptance

The [iteration evaluator](PHASE8.md) keeps the last accepted geometry, scores every camera against the same masks and stops on regression, invalid geometry, a plateau, the target or the host limit. A scripted stdio benchmark compares manual edits, automatic fitting and a combination on the same pair of synthetic references. Studio checks the expected checksum before staging a proposal. A separate approval is required to create an asset.

## Phase 7 implementation and acceptance

Studio, the CLI and the MCP adapter call the same Rust recipe evaluator. [Phase 7](PHASE7.md) covers dimensioned modeling, grouped assemblies, reference-guided revisions and integration with a selected source. A recipe can contain up to eight mesh edits. The acceptance tests check deterministic renders and saved GLB bytes, preservation of the source, and rejection of invalid or read-only saves.

## Phase 6 implementation and next tests

The [region editor](PHASE6.md) shares four-view rendering, selection, fitting and edit validation across Studio and MCP. Its first release uses a single connected brush. The reference fitting pass can shift outlines and the hair and anatomy brushes can refine existing detail. They cannot infer hidden topology.

Extend repeat-edit tests to more UV seams and thin geometry. Keep the original, require explicit saves and reject expired previews. Track character reconstruction separately from sculpting on the [product roadmap](../ROADMAP.md).

## What the research changes

The comparison uses [Sculta v0.4.7](https://github.com/wrong-nebula/sculta/releases/tag/v0.4.7). Issue reports are design inputs. We haven't independently reproduced them. Development branch reports may describe behavior outside that release.

| Evidence | Decision for Creator3D |
|---|---|
| [Format documentation](https://github.com/wrong-nebula/sculta/blob/main/docs/reference/language-and-formats.md) specifies which image and UV combinations survive export. [#864](https://github.com/wrong-nebula/sculta/issues/864) requests mapping for new extrusion walls. | Keep existing image bytes and corner attributes intact. Give new surfaces an explicit material or mapping. Flag unsupported data before editing. |
| [#861](https://github.com/wrong-nebula/sculta/issues/861) requests a mapping from old vertices to new ones after a weld. | Keep geometric connectivity separate from texture and normal splits. Record source corners so selections, seams and materials survive edits. |
| [#458](https://github.com/wrong-nebula/sculta/issues/458) describes warnings on deliberate contacts and small gaps. | Store intended contact between named parts. Show separate checks for display assemblies and single printable solids. |
| [#717](https://github.com/wrong-nebula/sculta/issues/717) describes one user's difficulty with complex requests. [#859](https://github.com/wrong-nebula/sculta/issues/859) reports examples diverging from a published tool. | Preview edits from multiple angles. Generate the AI command list from the same versioned types that execute it. Run every published example against the shipping build. |
| [#656](https://github.com/wrong-nebula/sculta/issues/656) requests freeform editing. | Add local smoothing with a selection mask and pinned boundaries after seam handling works. Retain precise construction tools for mechanical parts. |
| [#866](https://github.com/wrong-nebula/sculta/issues/866) reports a missing cavity in a development STEP importer despite a closed mesh. | Compare dimensions, voids and volume after round trips. Edge checks alone cannot establish that a part retained its shape. Defer STEP. |

## Local evidence

From the repository root, run the read-only diagnostic on the local samples with Node.

~~~powershell
node geometry/baseline.mjs geometry/collar.glb output/cottage.glb output/character-clean-background.glb
~~~

| Sample | Triangles | Vertex records | Repeated XYZ records | Matches current cleanup layout |
|---|---:|---:|---:|---|
| Collar | 2,112 | 1,056 | 0 | No |
| Cottage | 83,024 | 42,195 | 714 | Yes |
| Character | 17,378 | 9,276 | 586 | Yes |

The baseline counts byte-identical positions beyond the first and hashes the first embedded image when present. Its layout column records the legacy Studio filter for comparison. Current [Skeuos cleanup](src/inspect/cleanup.rs) handles both local layouts. [Synthetic test fixtures](tests/quality.rs) exercise seams, UV and image errors, legacy metadata and cleanup without local sample files.

**Fit matters.** The [example](examples/collar.json) specifies a 16 mm bore. With 96 segments the theoretical centered clearance diameter is 16 × cos(π/96), or 15.99143 mm. That 0.00857 mm difference comes from tessellation alone. Choose segment counts from an allowed diameter error and measure the exported mesh. Keep manufacturing allowances separate.

**Texture preservation.** Compare each edit with the original GLB. When a single view lacks rear details, ask for a matching view and measure projection quality independently.

## Delivery sequence

### P0 — Shared output quality (active)

The [Phase 3 preview](PHASE3.md) adds single-view texture refinement and surface smoothing to the shared output work. The P1–P3 sections below describe proposed development priorities. Their numbering is independent of preview releases.

Implemented seam-aware component and edge counts, winding conflicts, UV validity and embedded base-color image reference checks. Studio displays a report per asset and previews keep-largest cleanup in a separate viewport. Cancel discards the result. Saving creates a copy. Both actions use the same deterministic Rust operation.

Phase 2 adds through-mesh edge markers, opt-in small-hole filling, splitting selected four-face pinches, and before/after comparisons. The original cottage sample goes from 30 non-manifold edges to one with repair alone and from four connected parts to five. Keeping the largest component is a separate action. Next inspect the residual edge and test for local self-intersections. Preserve the distinction between intentional openings and unwanted defects.

1. Extend the CPU-only reader in the geometry crate beyond the two known layouts. Follow primitive attributes, accessors, offsets, strides and index types. Validate bounds, finite coordinates and index ranges before allocation or indexing. Reject unsupported transforms and extensions explicitly.
2. Preserve original bytes for untouched assets. Keep position IDs, per-corner UVs, normals, material slots and source IDs separately. Use position equivalence only to analyze connectivity within a part.
3. Retain the cleanup restrictions for unsupported layouts. Before supporting multi-node assets, require a part selection to prevent whole-assembly cleanup from deleting a valid base.

**Pass when** both layouts load, malformed buffers return errors without panics, and a seam fixture has one connected surface with two distinct UVs at the same point. No-op saves preserve original bytes. A failed operation creates no library entry.

### P1 — Ship the display-base workflow

1. Add a solid cylinder with cap centers and a box. Keep construction in millimeters and convert to glTF meters once. Store the user's height calibration separately from viewport framing. Offer relative sizing until a physical dimension is known.
2. Attach a separate base node under the selected model. Preview contact in front, side and underside views. Allow manual vertical adjustment for outlier geometry. Mark this as an assembly. Only the named contact receives a tolerance.
3. Use a Tauri background task and the existing commit_asset path. Save model.glb plus a versioned recipe containing source asset ID and digest, stable node IDs, units, transforms, dimensions and edit history. Preview in memory. Apply creates a revision. Cancel discards it. Exported GLBs must open independently.

**Pass when** a 100 mm character on a 60 mm diameter, 5 mm high base measures 105 mm overall with zero gap in a controlled fixture. Verify within 0.01 mm. Reopen, resize and undo. Compare source texture hashes, UVs and material bindings, inspect the three views, and require zero errors from the [Khronos validator](https://github.com/KhronosGroup/glTF-Validator).

### P2 — Local edits and robust geometry

Start with selected smoothing and a scoped weld. Pin boundaries, preserve texture seams, and report changed faces. Next test cuts and unions on closed solids. Preview contact warnings separately from open boundaries, self-intersections and inverted faces. If a result fails, keep the previous revision and identify the affected region.

**Pass when** unselected vertices stay fixed, source mappings survive a weld, and the test set covers disjoint, touching, grazing, coplanar, open and inverted inputs. A 10 mm cube with a centered 4 mm cubic cavity must retain 936 cubic mm of material and its void after export. A 0.005 mm bore-error target must increase the sample resolution or return a clear limit. Never silently fill a cavity.

### P3 — Let a local assistant propose edits

Start with a typed form and deterministic commands. Later connect an offline language model to the same operations. A request such as “make the base 5 mm wider” should identify the base and preview its old and new diameter. Ask for clarification when the target or dimension is ambiguous. Bound operation count, mesh size and execution time. Never accept executable code or arbitrary file paths as model output.

**Pass when** replay of the same recipe on the same build produces the same geometry, invalid commands leave the library untouched, and documented examples run in tests. Compare manual and assisted completion on the same tasks. Record correct dimensions, preserved materials, rejected commands and revision count.

## Performance and scope

Benchmark the three fixtures on the target laptop. Record cold start separately, then 30 warm previews per asset, median and p95 latency, peak process memory and output size. Initial target for updating only a base transform is p95 under 100 ms from input to visible frame. Measure before committing to a performance claim. Keep modeling on CPU workers. Viewport rendering can still use the GPU.

The [local MCP preview](ASSISTANTS.md) now covers read-only tools for one selected GLB. Defer full CAD exchange, print certification, an HTTP service and browser deployment until a desktop workflow needs them. The first release succeeds when a user can reliably edit and reopen a textured assembly.
