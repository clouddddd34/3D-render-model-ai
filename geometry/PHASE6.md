# Phase 6 preview · Edit one region

The region editor uses the existing mesh. It runs on the CPU without a generator, GPU inference, API key or assistant session. Initial image-to-3D generation still uses one image and the existing worker.

## Try it in Studio

1. Select a Studio model. Under **Export GLB**, click **Edit region · 4 views**.
2. Choose Front, Side +X, Rear or Side −X. Click a visible surface. Teal shows the selection. Coral marks smaller disconnected parts when visible. Check all four thumbnails before removing any parts using the separate cleanup tool.
3. Adjust the radius. Selection follows mesh edges with a soft falloff. One click replaces the previous region. Use the zoom button to cycle through 1×, 2× and 4× around a selected point.
4. Choose an operation and strength. **Preview region edit** always starts from the original. Compare **Before**, **Selection** and **After**.
5. From **After**, choose **Save edited copy**. It stores the checked GLB as a new library entry. Cancel to discard the preview. To stack edits, select a saved copy and reopen the editor.

| Operation | What to try | Limit |
| --- | --- | --- |
| Smooth surface | Select a noisy cloth fold. The brush weights neighbors with similar normals more heavily. | Can soften small details. |
| Hair cleanup | Select a hanging lock from the rear. The brush favors vertically aligned neighbors. | Assumes upright hair flow. It cannot grow missing hair, reconnect locks or remove separate parts. |
| Define detail | Select an existing facial or hand contour to sharpen it. | Can amplify noise. |
| Add volume | Lift a small surface along its normals. | Cannot separate fused fingers or infer anatomy. |
| Fit outlines | Choose matching individual images. Pair a front or rear with at least one side. | Adjusts outer profiles along X and Z. |
| Fit turnaround sheet | Choose one image with three separate figures in a row, front, left-facing profile, rear. | Requires blank gaps and a transparent or uniform background. |

Use the reference sheet only inside the region editor. A sheet passed to **Generate** may create three bodies. For individual images, +X faces left and −X faces right. Check the front filename if an image was already loaded in Studio.

## What the numbers mean

- **Selected** and **moved** count unique positions across texture seams. The radius and maximum shift use the longest bounding-box dimension. The update is capped at 30% of each vertex's shortest adjacent edge before falloff and strength.
- **Surface variation** is the weighted mean angle between normals at neighboring vertices in the same selection. A decrease can indicate smoothing. It does not measure resemblance.
- **Outline error** is mean absolute horizontal error at the left and right extremes of up to 96 height bands, averaged across supplied views and expressed as a percentage of model height. Reference foregrounds are centered and scaled by height. Edits keep Y fixed. A fit must reduce average error without worsening any view beyond numerical tolerance. Occluded features and internal gaps are outside this metric.
- The CPU renderer uses an orthographic depth buffer for each 384 × 384 image. The brush starts at the dominant corner of the visible triangle and follows shortest paths along edges across coincident UV vertices. Connected surfaces can wrap around to the far side. Very small parts may be subpixel.
- Edits pin flagged edge vertices, reduce a step that threatens triangle orientation or area, retain indices, UVs and texture bytes, then repeat the topology checks. The checks do not detect every self-intersection. Only supported Studio and Skeuos layouts are editable, up to one million vertices and two million triangles.

## Local verification

The Phase 5 Ultra benchmark used seed 42 and 143,208 triangles. Three smaller pieces contained 116 triangles. The original GLB stayed byte-identical. These independent MCP previews used 80% strength and the same input. Pixel coordinates start at the top left.

| Operation | Camera, pixel and radius | Selected | Moved | Surface variation |
| --- | --- | ---: | ---: | ---: |
| Hair cleanup | Rear (192, 65), 9% | 2,493 | 2,478 | 17.40° → 16.61° |
| Define detail | Front (192, 51), 6% | 984 | 976 | 9.32° → 9.66° |
| Add volume | Front (116, 185), 5% | 618 | 617 | 15.11° → 15.17° |
| Smooth surface | Front (192, 160), 9% | 2,720 | 2,697 | 11.22° → 10.90° |

A separate turnaround fit at the same rear pick reduced whole-model outline error from 0.91161% to 0.91116% of height. The difference is small. This is evidence of a constrained adjustment on one character, without proof of improved anatomy or accurate hidden geometry.

The Windows development preview used the GNU Rust Studio shell and the existing Phase 5 MSVC worker. A native check covered selecting the rear, previewing, comparing and cancelling. A temporary library test verifies a valid ticket saves the exact candidate once and preserves the source. The installer and fresh GPU generation were outside this run.

## Reproduce the gallery

From the repository root, use an unused output folder. The example builds a fluted vessel, renders the front and selected angles, and saves the original and smoothed GLBs. It requires no private reference files.

~~~sh
cargo run --locked --release --manifest-path geometry/Cargo.toml --example region_demo -- output/region-demo
cargo test --locked --release --manifest-path geometry/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
~~~

The Studio tests require the desktop build prerequisites and matching sidecar described in the [project notes](../PROJECT_STATUS.md). See [assistant tools](ASSISTANTS.md) for read-only image previews and [roadmap](../ROADMAP.md) for remaining reconstruction work.
