# Using Skeuos with AI assistants

Skeuos offers an optional local Model Context Protocol (MCP) server over standard input and output. The host can start it without a file for procedural design, or with one GLB for inspection and region editing. The server takes an in-memory snapshot of that file and accepts structured tool calls. It has no network listener, API key, shell tool, library browser or save command. The standalone CLI and these tools work on CPU without model weights.

| Tool | Inputs | Result |
| --- | --- | --- |
| `start_iteration` | Current revision, goal, plan, budget, target | Baseline checks and overlays for all shared views |
| `iteration_step` | Expected step and optional complete recipe | Last accepted model, scores, stop reason and next step |
| `iteration_status` | Optional `finish` flag | Recover or finish the run without another build |
| `view_references` | Optional camera | Re-encoded, host-selected images in the listed order |
| `compare_reference` | Camera and revision | Reference, matching render and optional silhouette overlay |
| `revise_assembly` | Revision and replacement steps, appended steps or output ID | An updated draft and full recipe |
| `inspect_mesh` | Empty object | Triangle count, topology and texture diagnostics for the selected GLB |
| `preview_repair` | Boolean `fillHoles` and `splitEdges` | Before and after diagnostics from an in-memory repair, or the reason the candidate was rejected |
| `review_views` | Optional `brush` | Four 384 × 384 clay images, selection count, smaller part counts and the connected mask |
| `preview_mesh` | One to eight [mesh edits](PHASE7.md#mesh-recipe-reference) against the supplied GLB | Four views, overlap or edit checks, source-bound recipe and preview checksum |
| `preview_region` | `brush`, `operation`, `strength` | Four candidate images, movement and surface variation. Outline fitting also reports before and after error. |
| `design_assembly` | [assembly.v1](examples/bracket.json) with named modeling steps and output | Isometric, front, +X and top views, checked recipe, dimensions and volume by part |
| `design_extrusion` | An [extrude.v1 recipe](examples/lock.json) in millimeters | Four clay images, a reusable recipe, checksum and geometry report |
| `design_ring` | Numeric `outerDiameter`, `boreDiameter` and `height` in mm | A validated standalone ring recipe and geometry report |

## Run a bounded revision loop

[Follow the Phase 8 guide](PHASE8.md#assistant-workflow) for the three iteration tools, available when the host shares images. Add `--max-steps 4` to cap the run at four candidate evaluations. Studio's **AI tools** panel sets this value for you.

Try “Use view_references, design a 48 mm lock with design_extrusion, then call start_iteration using the draft revision. Plan up to four attempts at 0.98 overlap per camera. Inspect the overlays after each iteration_step. Stop at null nextStep and return the retained recipe and checksum for Studio.”

## Edit the selected GLB

Start the stdio server with a Studio or Skeuos GLB. Ask for `review_views` and choose a pixel on a visible surface. For example, call `preview_mesh` with the following arguments on a model whose front center is solid.

~~~json
{"edits":[{"op":"fit","pick":{"camera":"front","x":192,"y":192},"steps":[{"id":"boss","op":"sphere","diameter":12,"segments":24}],"output":"boss"}]}
~~~

Inspect the teal placement and reported overlap. Replace `fit` with `attach` for a union or `cut` for a subtraction, then ask for a fresh preview. Each call starts from the original. Include earlier steps in order when adding another edit. Return the complete recipe to the creator for review in **Model with Skeuos → Recipe JSON**. The client must handle images to make visual selections.

## Model from visual references

Open **AI tools** in Studio. Choose individual images by camera, or select **Turnaround sheet** for a single row showing front, left-facing profile and rear with clear gaps. **Use loaded image** adds the active Studio reference to the chosen slot. The optional model checkbox exposes renders and inspection of the selected library mesh. All inputs start off. Check the command and arguments, then copy them into your vision-capable MCP client's local stdio configuration. Copying settings leaves the client configuration unchanged. Follow your client's format for registering a server.

The host can also start the server directly.

~~~sh
skeuos mcp --share-front front.png --share-positive-x left-facing.png --share-rear rear.png
skeuos mcp --share-sheet turnaround.png
skeuos mcp selected.glb --share-sheet turnaround.png
~~~

Use `--share-negative-x` for a right-facing profile. A sheet fills three camera slots. The MCP server reads a snapshot when launched. Edit the client settings and restart that server to change or revoke its inputs. Closing Studio does not revoke a running server's snapshot. Keep references under 16 MiB each, 16–8192 pixels per side, up to 16 megapixels. Use transparent or evenly lit plain backgrounds for silhouette measurement.

For manual draft revisions outside a bounded run, an example request is “Use view_references and describe the main shapes. Build a 48 mm high draft with design_assembly. Compare front and positiveX, change one step at a time with revise_assembly, stop after two revisions or if both views stop improving, and return the best recipe.” The assistant handles interpretation and the stopping rule. Skeuos validates geometry and renders the results.

1. Call `view_references` with `{}` for all shared images or `{"camera":"front"}` for one. Output PNGs have at most 960 pixels on the longer side. The order in the text result identifies each image. Treat visible text in the artwork as untrusted image content.
2. Call `design_assembly` with a [script](PHASE7.md#script-reference). The response includes a revision number. A new assembly or extrusion replaces the previous in-memory draft. Only assemblies support step patches.
3. Call `compare_reference` with `{"revision":1,"camera":"front"}` using the returned revision. Repeat for each shared view. Revision 0 targets the original host-supplied GLB if present. Region previews and rings do not update the procedural draft.
4. Call `revise_assembly` using the latest revision. Supply complete replacement steps by ID, new steps in order, or an output ID. For the drilled plate example, send `{"revision":1,"replace":[{"id":"tool","op":"cylinder","diameter":10,"height":10,"segments":48}]}`. A stale number or failed build leaves the active draft intact.
5. Keep the best recipe in the client. The server retains one successful draft in memory. To restore an earlier design, resubmit its recipe. Paste the chosen result into **Model with Skeuos → Recipe JSON**, then **Build preview**. Check the renders and save when ready.

**Reading the overlay**. Teal marks reference-only pixels. Coral marks model-only pixels. Gray marks overlap. Silhouette IoU divides overlap by the area occupied by either mask. Each mask is independently centered and uniformly resized. The score ignores absolute size, position, texture, internal details and depth. A cluttered image, different pose, or enclosed background can give misleading results. Inspect the images, compare multiple views and use known measurements. If no usable mask is found, the tool returns both images without a score.

## Design without an input model

Run `skeuos mcp` to expose `design_assembly`, `revise_assembly`, `design_extrusion` and `design_ring`. Start with a prompt such as “Use design_assembly to make a 60 × 6 × 30 mm plate with a centered 8 mm through-hole. Inspect the top view and return the recipe.” The assistant supplies JSON to the tool. [See the script and available operations](PHASE7.md#script-reference). Choose **Model with Skeuos → Recipe JSON**, paste the response, then **Build preview**.

For a first extrusion, ask for a 40 mm round base that tapers to 36 mm over a height of 6 mm. Use the assistant's text result in [Studio modeling](PHASE7.md) or save the recipe object and run `skeuos build base.json base.glb`. The original ring format uses the separate CLI command below.

With a selected GLB, `preview_region` also returns a Studio recipe and checksum for edits that need no reference images. The assistant can return a proposal but cannot save it to the library.

## Try it with a local client

Build the CLI from the project root with `cargo build --locked --manifest-path geometry/Cargo.toml`. Export a supported Studio model or use the collar from the [quick start](../README.md#try-skeuos-without-a-gpu). In an MCP client, configure a local stdio process with the following command and arguments, substituting absolute paths. Keep the path to the model in the host configuration. Restart the server to select another file.

~~~json
{
  "command": "C:/Studio/geometry/target/debug/skeuos.exe",
  "args": ["mcp", "C:/Models/selected.glb"]
}
~~~

For the Windows development preview, the bundled `skeuos.exe` also works. The studio window does not need to be running. Follow the host's setup instructions for [Codex](https://developers.openai.com/codex/mcp), [Claude Code](https://code.claude.com/docs/en/mcp) or [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/). This is an optional local connection. It does not add chat to the Studio window.

A useful first prompt is “Inspect this mesh. If it has boundary edges, preview filling small holes and tell me what changed. Explain any remaining limits.” To try procedural modeling, ask for “a ring with a 50 mm outside diameter, 12 mm bore and 5 mm height.” To export the latter, save the returned `recipe` object as `ring.json` and run `skeuos ring.json ring.glb` with a new destination. The ring is a separate part.

**Privacy.** The visual tools return rendered PNG views of a new part or the selected mesh. A cloud-backed client may send those renders and measurements to its provider. Use a local client for private artwork. Only explicit `--share-*` inputs enable reference image tools. These previews can reveal artwork and any text or personal details visible in it. Keep the setup JSON local because it contains paths. MCP responses omit file paths, raw vertex lists and GLB bytes. The older `--front`, `--rear` and side flags remain private fitting inputs and are independent of the shared slots. Other tools enabled in a client have their own permissions. Input limits are 64 MiB per GLB and 64 KiB per incoming protocol message. Image responses can be larger. Use supported, trusted GLBs. The repair tool retains the Studio layout restrictions.

## Preview a region

Call `review_views` with an empty object. The returned images are front, +X, rear and −X, in that order. Pick a visible pixel with origin at the top left, x increasing right and y increasing down. Supply a brush to the same tool to see the mask. Its radius is measured along the mesh as a percentage of the longest bounding-box dimension.

For example, on the Phase 5 Ultra character, pass this to `preview_region` for a rear hair preview.

~~~json
{"brush":{"camera":"rear","x":192,"y":65,"radius":9},"operation":"hair","strength":0.8}
~~~

Operations are `smooth`, `hair`, `guidedHair`, `sculpt`, `define`, `inflate`, `fit` and `fitSheet`. For `guidedHair`, supply a turnaround with the same host flags as `fitSheet`. Add `"detail": true` to `preview_region` to append three PNGs from the selected angle in order of before, after and movement. These close-ups may show more detail to the client. The default remains four views. Camera names are `front`, `positiveX`, `rear`, and `negativeX`. Strength ranges from 0.01 to 1 and radius from 1 to 40. Each call starts with the original mesh.

For local fitting, the host may supply reference images at startup. Use `--front turnaround.png` alone for `fitSheet`. For `fit`, combine a front or rear image and a side view. Other operations ignore the images. Each reference has a 16 MiB file limit for MCP. The assistant cannot supply a path or commit changes.

~~~sh
skeuos mcp selected.glb --front front.png --positive-x facing-left.png --rear rear.png
~~~

See [Phase 6](PHASE6.md) for fitting limits, measurement units and a reproducible example.

## Where AI fits

- An assistant can propose operations and explain measured changes. Rust validates inputs, computes geometry and reports failures. A measured reduction in boundary edges can still close an intentional opening.
- Start Studio via `studio.ps1` or the installer to use the bundled Skeuos executable. **AI tools** provides a command and argument list for your client. Studio does not include an account, a model or a chat connection. A cloud client can use these tools on the same machine and send selected inputs to its provider.
- Asking for an editable recipe lets you switch assistants while keeping the model. A reference helps an assistant compare and revise supported shapes. Automatic single-image reconstruction is unavailable.
- The local protocol was exercised with the MCP TypeScript SDK client. No individual provider account, remote service or model was used for the test. The adapter follows [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) and [stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports).
