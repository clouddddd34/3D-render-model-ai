# Phase 8 · Iterative creation

Skeuos can evaluate a series of modeling proposals against the same reference images. A compatible MCP assistant supplies a goal and plan, inspects the renders, and chooses each revision. A local fitter can also adjust supported profiles without a provider account or GPU. The Rust evaluator decides whether to keep each attempt. Only the creator can save a copy in Studio.

## Try the built-in exercise

1. Open **Model with Skeuos → Box → Fit to references**.
2. Select **Use sample block outlines**. The target front is twice as wide as it is tall. The side is square.
3. Choose **Measure only** to record the current scores. Try **Run local fit** with four steps and a 99% target. On the default box the side score rises from 66.5% to 100% in one step and the front stays at 99.4%.
4. Select **Side +X** and switch between **Show start** and **Show best**. Teal indicates missing area and coral indicates extra area.
5. Choose **Preview best step** to rebuild the retained recipe. Depth should change from 30 to 20 mm. Width remains 40 mm and height remains 20 mm. Review the model before choosing **Save as new model**. Cancel to discard the preview.

For your own comparison, choose individual views or one turnaround sheet ordered front, left-facing profile and rear. Use matching poses with transparent or plain backgrounds. Measure a manual design, return to modeling, change its dimensions and build the starting preview, then run the fit against the same images. The manual row is kept while this dialog is open and the normalized reference masks still match.

## Assistant workflow

Use **AI tools** to select what to share and set the iteration step limit. The server reads its inputs once. A remote assistant may send shared images and renders to its provider. The local fitter runs without an MCP client.

~~~sh
skeuos mcp --share-front front.png --share-positive-x side.png --max-steps 4
~~~

1. Call `view_references`. Build a starting model with `design_assembly` or `design_extrusion`. For a host-supplied Studio or Skeuos GLB use revision 0 instead.
2. Call `start_iteration` with the returned revision, a short goal, one to eight plan items, a budget and a target. Each camera must have a usable silhouette.

~~~json
{
  "revision": 1,
  "goal": "Match the outlines of the 48 mm lock",
  "plan": ["Adjust the bend", "Review both views", "Tune the upper sections"],
  "budget": 4,
  "target": 0.99
}
~~~

3. Read the four renders, the overlay for each reference and the score history. For a supported profile call `iteration_step` with `{"step":1}` to propose a local fit. To direct a revision, supply the complete replacement `recipe` alongside the step number. For mesh edits keep the supplied source fingerprint, replace the initial inspect operation and include every edit in order. Each candidate starts from the original GLB.
4. Use the returned `nextStep` for the next call. A null value ends the loop. Call `iteration_status` with `{}` to recover the retained proposal or `{"finish":true}` to stop early.
5. Paste the result's JSON text containing both `recipe` and `checksum` into **Model with Skeuos → Recipe JSON** and build the preview. Studio checks the rebuilt GLB against the expected checksum. A mismatch clears the candidate. A plain recipe can also be edited and previewed independently. The checksum detects accidental differences and provides no authentication.

One run is allowed per server process. Starting a run pins the procedural draft and all shared views. The earlier `compare_reference` tool still addresses the starting draft or supplied GLB. Use `iteration_status` for the current best. Restart the process to change inputs or begin another run. The step cap applies to candidate evaluations in the run. Read-only inspection, requests that fail schema validation, stale requests and independent Phase 7 previews are separate.

## What stops a run

- The baseline is step 0. Every attempted revision consumes one of 1–8 steps, subject to the host's limit. Studio proposes four by default. A direct server without a lower host limit allows up to eight.
- Each view measures the intersection divided by the union of two centered, uniformly scaled silhouette masks. Scores are equally weighted. A candidate must improve the mean by at least 0.0001 and cannot reduce any individual view.
- A failed build, unusable mask, read-only candidate, reported assembly overlap, unresolved collision check, degenerate face, non-manifold edge, winding problem or texture issue blocks acceptance. Increased open edges, lost texture presence or changed source-mesh component count also stop the run.
- Stop on any failure or plateau, when every view reaches the requested target, when the budget runs out or on an explicit stop. The report keeps failed scores and reasons where available. Only the highest accepted model remains available for replay.

The local fitter keeps height fixed and adjusts the horizontal span of boxes, vertical cylinders and section profiles. Front and rear guide width and X offsets. Side views guide depth and Z offsets. Complex assemblies and existing meshes need explicit proposals. The evaluator cannot determine whether the assistant followed a prose goal, preserved exact dimensions or improved hidden surfaces, color, anatomy or artistic quality. Always check the masks, the model and its measurements.

## Reproduce the comparison

Build the engine, then run the Node script from the project root. Use a new output directory and add `.exe` to the executable path on Windows.

~~~sh
cargo build --release --locked --manifest-path geometry/Cargo.toml
node geometry/examples/verify-iteration.mjs geometry/target/release/skeuos output/iteration-demo
~~~

The [fixture](examples/verify-iteration.mjs) uses synthetic renders of the [48 mm lock](examples/lock.json). All runs start with the same five-section approximation. The manual proposal is a fixed edit from the earlier modeling exercise. The guided run uses that edit first, followed by local fitting. The script drives live stdio calls and replays each retained recipe with the CLI. It does not contact an external AI provider.

| Retained proposal | Front overlap | Side +X overlap |
| --- | ---: | ---: |
| Starting profile | 82.01% | 79.37% |
| Manual edit | 91.92% | 90.49% |
| Local fit alone, step 3 | 89.11% | 93.70% |
| Manual edit plus fitting, step 3 | 95.61% | 95.77% |

| Manual side overlay | Guided side overlay |
| --- | --- |
| ![Manual side silhouette with missing and excess areas](../docs/lock-manual-side.png) | ![Retained side silhouette after guided revision](../docs/lock-guided-side.png) |

The next guided attempt reached 96.02% front but dropped to 93.13% side. The evaluator stopped and returned step 3. This synthetic comparison exercises rollback and replay. It does not predict performance on unfamiliar images.
