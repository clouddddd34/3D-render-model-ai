# 3D Creator AI project status

This file is the source of project context for future sessions. Update it when a technical decision changes, a milestone is verified, or a blocker appears. Record the actual result and enough detail to reproduce it.

## Product direction

Skeuos is the CPU modeling engine and command-line tool. AI assistants can reason about goals, compare references and propose recipes through MCP. Creator3D Studio previews and saves the result. The assistant can be online. Studio does not require a specific provider or credentials.

## Next milestone

The [Phase 10 plan](ROADMAP.md#phase-10-plan) starts with MCP client compatibility checks for Codex, Gemini and Claude. The first character goal is an editable head built from front and side references. The local MCP test below verifies the transport and recipe replay. Provider testing and automatic head construction are still open.

## Skeuos transition

- Removed the single-image reconstruction worker, model setup, generation controls and installer dependency. Preserve existing library entries and legacy grid and seed metadata for inspection.
- Studio packages Skeuos for **AI tools**. **Model with Skeuos** builds recipes. **File → Import GLB** or drag and drop adds an inspected copy of a supported self-contained file up to 64 MiB.
- The optional 2D reference editor lives in its own crate. Its GPU dependencies are excluded from the default build. Previously downloaded files and installed applications are unaffected.
- [Windows setup](README.md#run-studio-on-windows) · [Assistant workflow](geometry/ASSISTANTS.md) · [Roadmap](ROADMAP.md)

### Verification on Windows x64

On 24 December 2026, `studio.ps1 -Gnu -Build` built the frontend, Rust executables and NSIS installer. The installer script includes Skeuos and the WebView2 loader. The default geometry tests and all 14 Studio tests passed, including five using the local character fixture. Import tests cover independent copies, invalid input, unsupported extensions and URI resources.

A local stdio test sent [bracket.json](geometry/examples/bracket.json) to `design_assembly` using the packaged Skeuos binary. It returned four renders and a recipe without writing a model. Replaying the recipe with `skeuos build` produced 1,788 triangles and the same checksum, `6f3a77b6-32836`. No cloud account was used. A clean-machine install and the optional CUDA editor runtime remain unverified.

## Current status

- **Phase 9.3i** adds [editable hair](geometry/PHASE9.md#phase-93i--editable-hair) to saved expression rigs. The Mist and Plum examples use a fitted scalp, layered locks, seven adjustable bangs, texture highlights and a moving Cel reflection. [The gallery](geometry/ANIME_FACE.md#phase-93i--keep-the-eyes-readable) checks silhouette changes, eye clearance and repeatable edits. Hair follows the head rigidly. The original surface and any existing hair remain underneath.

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

- **Phase 6 preview** adds CPU clay renders, click selection, region brushes, silhouette fitting, checked copies and two visual MCP tools. [Phase 6](geometry/PHASE6.md) records reproducible tests and remaining character work.

- **Skeuos Phase 4.1** combines front, rear and side references on one existing model. [Assistant tools](geometry/ASSISTANTS.md) offer optional, local mesh inspection and repair previews over MCP. See the [measured results](geometry/PHASE4.md) and [roadmap](ROADMAP.md).

## Working with existing models

### Skeuos Phase 2 mesh repair

Select a model in Studio. In Skeuos mesh checks, highlight edges and choose either or both repair options. Preview repair compares the original and candidate at the same viewing angle. Save repaired copy from After or cancel to discard it.

### Clean up detached geometry

Select a model and scroll to **Skeuos mesh checks**. For supported disconnected meshes, choose **Preview cleanup** and inspect the largest component in 3D. Cancel to keep everything as-is or click **Save copy** to add the result to the library. The original stays available. This operation can remove intentional details and does not repair defects in the largest part.

## Historical checks

These records describe earlier builds. Use the current setup above for new installations.

| Date | Result | Follow-up at the time |
| --- | --- | --- |
| 2026-12-23 | Prioritized Skeuos. Four tests passed with cargo +stable-gnu test --locked --offline --manifest-path geometry/Cargo.toml. The inspect CLI found no zero-area triangles in six output GLBs and the sample collar. npm.cmd run build passed. Tauri cargo +stable-gnu check passed with externalBin disabled only for the check because the generator is packaged for MSVC. | Verify the packaged save flow on MSVC and add seam-aware topology checks. |
| 2026-12-23 | Skeuos topology, texture checks and reversible cleanup preview are in the desktop preview. Ten engine tests and one Tauri save test passed on stable-gnu. Native WebView2 showed legacy asset reports and cancel left the library count unchanged. A separate frontend harness tested save with simulated IPC. The real cottage CLI copy retained all 81,184 surviving triangles with unchanged vertex records and the same 367,826 PNG bytes. | Highlight problem edges and compare diagnostics. The preview uses the existing MSVC generator. Test new generation and the full installer separately. |
| 2026-12-23 | Skeuos Phase 2 passed 16 geometry tests and two Studio tests on stable-gnu. Built the frontend and custom-protocol Windows preview with the existing MSVC worker copied alongside. Native WebView2 verified both individual repairs, combined comparison and cancel. A temporary library verified saving a separate byte-identical preview. Character open edges fell from 12 to 0 and non-manifold edges from 3 to 0. Original corner UVs, normals and PNG bytes match. | Test more generated assets and investigate remaining edge cases. Fresh generation and the installer were not tested in this phase. |
| 2026-12-23 | Phase 3 CPU texture refinement and optional surface smoothing passed 18 geometry tests, two backend tests and a Windows test in a separate library. The 17,390-triangle repaired character retained one part and zero flagged edges. See geometry/PHASE3.md for research, timings and test details. | Investigate multi-view references for back and side detail. |
