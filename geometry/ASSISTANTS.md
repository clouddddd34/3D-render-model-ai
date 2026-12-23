# Using Skeuos with AI assistants

Skeuos offers an optional local Model Context Protocol (MCP) server over standard input and output. The host starts it with one GLB. The server takes an in-memory snapshot of that file and accepts structured tool calls. It has no network listener, API key, shell tool, library browser or save command. The standalone CLI and these tools work without the Tencent worker or an NVIDIA GPU.

| Tool | Inputs | Result |
| --- | --- | --- |
| `inspect_mesh` | Empty object | Triangle count, topology and texture diagnostics for the selected GLB |
| `preview_repair` | Boolean `fillHoles` and `splitEdges` | Before and after diagnostics from an in-memory repair, or the reason the candidate was rejected |
| `review_views` | Optional `brush` | Four 384 × 384 clay images, selection count, smaller part counts and the connected mask |
| `preview_region` | `brush`, `operation`, `strength` | Four candidate images, movement and surface variation. Outline fitting also reports before and after error. |
| `design_ring` | Numeric `outerDiameter`, `boreDiameter` and `height` in mm | A validated standalone ring recipe and geometry report |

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

**Privacy.** The two visual tools return rendered PNG views of the selected mesh. A cloud-backed client may send those renders and measurements to its provider. Use a local client for private artwork. The server omits source photos, raw vertex lists, user file paths and the GLB. Other tools enabled in a client have their own permissions. Input limits are 64 MiB per GLB and 64 KiB per incoming protocol message. Image responses can be larger. Use supported, trusted GLBs. The repair tool retains the Studio layout restrictions.

## Preview a region

Call `review_views` with an empty object. The returned images are front, +X, rear and −X, in that order. Pick a visible pixel with origin at the top left, x increasing right and y increasing down. Supply a brush to the same tool to see the mask. Its radius is measured along the mesh as a percentage of the longest bounding-box dimension.

For example, on the Phase 5 Ultra character, pass this to `preview_region` for a rear hair preview.

~~~json
{"brush":{"camera":"rear","x":192,"y":65,"radius":9},"operation":"hair","strength":0.8}
~~~

Operations are `smooth`, `hair`, `guidedHair`, `sculpt`, `define`, `inflate`, `fit` and `fitSheet`. For `guidedHair`, supply a turnaround with the same host flags as `fitSheet`. Add `"detail": true` to `preview_region` to append three PNGs from the selected angle in order of before, after and movement. These close-ups may show more detail to the client. The default remains four views. Camera names are `front`, `positiveX`, `rear`, and `negativeX`. Strength ranges from 0.01 to 1 and radius from 1 to 40. Each call starts with the original mesh.

The host may supply reference images at startup. Use `--front turnaround.png` alone for `fitSheet`. For `fit`, combine a front or rear image and a side view. Other operations ignore the images. Each reference has a 16 MiB file limit for MCP. The assistant cannot supply a path or commit changes.

~~~sh
skeuos mcp selected.glb --front front.png --positive-x facing-left.png --rear rear.png
~~~

See [Phase 6](PHASE6.md) for fitting limits, measurement units and a reproducible example.

## Where AI fits

- An assistant can propose operations and explain measured changes. Rust validates inputs, computes geometry and reports failures. A measured reduction in boundary edges can still close an intentional opening.
- Image-to-3D generation is separate. Today Studio uses the local Hunyuan worker. A future backend should accept the same generation request, report progress and cancellation, and normalize its result to an editable mesh with explicit units, orientation, materials and texture coordinates. An assistant connection does not replace this backend.
- The local protocol was exercised with the MCP TypeScript SDK client. No individual provider account, remote service or model was used for the test. The adapter follows [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) and [stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports).
