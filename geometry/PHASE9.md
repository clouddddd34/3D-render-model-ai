# Phase 9 · Character rigging

## Phase 9.3c · Preview expressions

Start with the original textured, unrigged A-pose character facing +Z. In **Align facial features**, load the front reference and guides, then choose **Preview sculpt**. Check the neutral face first. **Preview expressions** builds the expression surfaces and body rig from the same inputs and sculpt settings in one operation.

1. Use **Frame face** and switch between Texture, Clay and Wire. Try each blink separately, then raise the brows, smile and open the jaw. Turn the head to check the lid edges and lips from another angle.
2. **Save expression rig** creates a separate GLB with a 15-joint skin and five morph targets. The sliders preview motion. The saved model starts in the neutral pose with all weights at zero. The same controls appear when you reopen the copy in Studio.
3. For mesh edits or a new fit, return to the unrigged source. If a cut is rejected, check that all seven anchors lie on visible skin. Try two subdivision passes. Hair crossing a feature, large seams or a coarse mesh can prevent fitting.

The target names are `blinkLeft` and `blinkRight` in front-view screen order, plus `browRaise`, `smile` and `jawOpen`. Each uses weights from 0 to 1. Skeuos fits contour rings to the source skin and moves the lids over separate, stationary textured eye surfaces. The lip rims turn inward to a recessed lining. The jaw control deforms the lower lip and chin. This version has no gaze rotation, teeth, tongue, speech or animation clips.

The exporter keeps a single indexed primitive, adds padded texture strips for the new surfaces and stores sparse position and normal deltas. The original asset is unchanged. The mesh extras include the face center, eye spacing and three half-open triangle ranges for the two eye surfaces and mouth lining.

### Reproduce the Ultra expression rig

Run from the repository root with the local Phase 5 fixtures. Use a new destination file. Optionally append the path to a [sculpt settings file](#reproduce-the-ultra-sculpt).

```powershell
cargo run --manifest-path geometry/Cargo.toml --locked -- expression-rig geometry/examples/ultra-face.json output/Skeuos-Phase5/examples/ultra.glb output/Skeuos-Phase5/examples/character-front-reference.png output/ultra-expressions.glb
node geometry/tests/ultra-rig.mjs --expressions output/ultra-expressions.glb --auto
cargo test --manifest-path geometry/Cargo.toml --locked --lib expression_round_trip -- --ignored --nocapture
```

Ultra produced 87,022 vertices and 164,008 triangles. In the 384 × 384 front crop the visible eye surfaces covered 660 and 682 pixels at rest, 327 and 346 at half blink, and zero at full blink. The mouth lining covered zero pixels at rest and 339 at full opening. These are visibility checks on one character. The Three.js test also samples five weights per control, checks for crossing triangles in six facial poses and repeats the limb tests. It cannot exclude every collision or establish performance on other characters.

## Phase 9.3b · Sculpt a neutral face

Use a textured, unrigged Studio character facing +Z with a near-frontal reference. Follow [the alignment steps](#phase-93a--align-facial-features) below, fit all seven anchors and choose **Preview sculpt**. The four optional checks stay independent of the sculpt.

1. Compare **Clay** from the front and at both 35° angles. Inspect the eyelid rims, sockets, nose bridge and tip, closed lips and cheeks. Switch to **Texture** to check painted features and **Wire** to see where triangles were added.
2. Adjust the four depth controls. Choose zero subdivision passes to keep existing topology or one or two to refine the face locally. Choose **Update preview** after any change.
3. Choose **Save sculpted copy** to keep the reviewed GLB as a separate asset. Fit the body rig on that copy after sculpting.

Skeuos estimates depth from the guides and the existing surface. It moves vertices along Z within a connected patch, keeps the outer boundary fixed and interpolates new UVs separately on each chart. The source texture stays intact. A front image cannot establish the true profile. The mesh checks catch excessive stretch, rotation and sampled visibility changes, but cannot rule out every self-intersection. The eyes and closed mouth remain part of the same surface.

### Reproduce the Ultra sculpt

From the repository root, use a new output directory under an existing parent.

```powershell
cargo run --manifest-path geometry/Cargo.toml --locked -- sculpt-face geometry/examples/ultra-face.json output/Skeuos-Phase5/examples/ultra.glb output/Skeuos-Phase5/examples/character-front-reference.png output/face-93b
```

The command writes `model.glb`, `relief.json` and 18 before-and-after PNGs. Pass an edited `relief.json` as the final argument to try new settings. Each strength ranges from 0 to 1 with at least one nonzero. The defaults are `{"eyes":0.8,"nose":0.55,"lips":0.7,"cheeks":0.3,"detail":2}`.

| Local passes | Vertices added | Vertices moved, including new ones | Triangles | Maximum depth change as % of eye spacing |
| --- | ---: | ---: | ---: | ---: |
| 0 | 0 | 619 | 143,208 | 5.12% |
| 1 | 1,947 | 2,351 | 147,026 | 5.52% |
| 2 | 9,537 | 9,161 | 162,054 | 5.55% |

These figures measure geometry changes on Ultra. They do not measure likeness or profile accuracy.

## Phase 9.3a · Align facial features

Select a textured, unrigged Studio model and open **Align facial features**. This tool fits an orthographic front view and records surface locations. The original GLB and its textures stay unchanged.

1. Choose a front reference. Click the face center to zoom in or use the full image for a portrait. The model starts with a crop near the top of an upright character. Use **Recenter** and the crop width control for other proportions before marking points.
2. Click a point on the model and the corresponding point on the reference. Place all four eye corners from screen left to right, followed by the two mouth corners and the chin. Use **Texture** for painted features and **Clay** or **Wire** for the underlying shape. Select a row to correct a point or adjust its confidence.
3. Choose **Fit view**. Visible points have weight 1, uncertain points 0.25, and ignored or missing points 0. Fit at least one point on each eye and one lower-face point. The solver rejects reversed corner order and poorly spread marks.
4. Use the four optional check rows to measure the nose, upper eyelids and lip seam. Run **Fit view** again after changing any marks. These points never influence the fit. Red dots show projected mesh points. Red lines lead to their reference targets. Change overlay opacity to inspect the underlying image.
5. **Save guides** writes a new JSON file. It includes only complete pairs, confidence, model crop, reference size and input checksums. Use **Load guides** with the same model and reference to replay it. No source images or absolute paths are stored. Unsaved changes are temporary.

### Reproduce the Ultra comparison

Use [the seven-anchor example](examples/ultra-face.json) with the original Ultra character and front PNG. The example coordinates were marked by hand. The nose check uses the forward depth peak from the [facial study](FACIAL_DETAIL.md). Reproduce the Studio result from the repository root with the CLI.

```powershell
cargo run --manifest-path geometry/Cargo.toml --locked -- align-face geometry/examples/ultra-face.json output/Skeuos-Phase5/examples/ultra.glb output/Skeuos-Phase5/examples/character-front-reference.png
cargo test --manifest-path geometry/Cargo.toml --locked --lib face_guides_replay -- --ignored
```

The model crop center is expressed in fractions of a square enclosing the mesh bounds, measured from the top left. Its width is a fraction of the largest mesh dimension. The model points are pixel indices on a 384 × 384 render. Reference points are continuous original-image coordinates measured from the top left. The output gives the 2D similarity matrix, per-point errors, visible triangle indices, barycentric coordinates and rest positions in model space.

| Ultra measurement | Reference pixels |
| --- | ---: |
| RMS across seven included anchors | 1.30 |
| Nose tip check | 6.66 |
| Screen-left upper eyelid check | 2.00 |
| Screen-right upper eyelid check | 0.66 |
| Lip seam check | 0.87 |

The fit uses weighted least squares for uniform scale, rotation and translation. The displayed RMS gives each included anchor equal weight after the fit. A saved Studio guide replayed in the CLI with identical output. The nose discrepancy warrants review against a profile before any change to depth. A front projection alone cannot tell whether the shape, paint or manual annotation is responsible.

## Phase 9.3 · Facial detail research

The [face study](FACIAL_DETAIL.md) compares texture, geometry and triangle coverage across three resolutions and tests whether subdivision alone adds relief. It includes an offline viewer and a proposed alignment and reconstruction workflow. Facial reconstruction and expression export remain in development.

## Phase 9.2 · Fit a character

In Studio, select an unrigged library character and choose **Preview character rig**. Start with an upright A pose, Y up, facing +Z. Arms should angle outward with hands near hip level and visible gaps between the legs. Use the skeleton overlay, switch to a side view and try bending each elbow and knee. Choose **Save rigged copy** to keep the 15 joints and weights in a separate library model. Preview rotations reset when switching joints. Export writes the rest pose.

For an editable skeleton, run these commands from the repository root. Inspect or adjust the JSON before the second command. Use fresh output names.

```powershell
$source = 'output/Skeuos-Phase5/examples/ultra.glb'
cargo run --manifest-path geometry/Cargo.toml --locked -- fit-rig $source fitted.json
cargo run --manifest-path geometry/Cargo.toml --locked -- rig fitted.json $source fitted.glb
node geometry/tests/ultra-rig.mjs $source fitted.glb --auto
```

The fitter samples horizontal triangle intersections at fixed fractions of body height. It estimates joint centers from the horizontal and depth ranges of separate limb sections. It allows larger gaps between fingers at hand height. Missing or merged sections can block the estimate. Unusual proportions, accessories and clothing can bias the fit even if all checks pass. Use the manual workflow below in those cases.

The optional `bend` value on a forearm or shin is a half-width in model units. At a shared pivot the two bones split their combined influence with a smooth transition along the limb. Keep the parent's end and the child's start identical when editing a bend.

### Deformation comparison

Three.js rotated one joint at a time by 1.05 radians about X, with opposite signs for elbows and knees. For each side the test measures the absolute fractional length change of triangle edges in a fixed window around the joint. The table shows the larger of the two sides' 95th percentiles. Lower values mean less distortion. The test also checks that the target hand or foot moves and the opposite side stays still.

| Fixture | Elbow | Knee |
| --- | ---: | ---: |
| Ultra manual skeleton | 26.05% | 46.15% |
| Ultra automatic | 21.95% | 31.98% |
| High automatic | 21.95% | 32.31% |
| Standard automatic | 21.63% | 33.34% |

All three resolutions come from one reference character. The test windows are specific to these fixtures. These results do not establish performance on other characters. The most distorted sampled Ultra knee edge still changed by 54.15%. The fitter does not reconstruct facial details or separate fused fingers.

## Phase 9.1 · Manual rigging

Run from the repository root with the local Phase 5 Ultra fixture and the project's Node dependencies. Choose a fresh output name each time.

```powershell
cargo run --manifest-path geometry/Cargo.toml --locked -- rig geometry/examples/ultra-rig.json output/Skeuos-Phase5/examples/ultra.glb character.glb
node geometry/tests/ultra-rig.mjs output/Skeuos-Phase5/examples/ultra.glb character.glb
```

## Place joints

Copy the [example skeleton](examples/ultra-rig.json) for each source. Set `source` to the Skeuos checksum of the input file. With Node 24, run the following from the project root.

```powershell
node -e "const b=require('fs').readFileSync(process.argv[1]); console.log(require('zlib').crc32(b).toString(16).padStart(8,'0')+'-'+b.length)" model.glb
```

Use 2–64 uniquely named bones. Give the first bone a null parent and each subsequent bone the zero-based index of an earlier parent. Supply absolute XYZ endpoints in mesh coordinates. The start is the joint pivot. The end guides skin weights. Both must lie in the bounding box, which can include empty space.

The binder blends the four nearest segments using Gaussian weights. Set `blend` in model units between 0.01% and 25% of the longest bounding-box dimension. Nearby surfaces can influence each other across gaps. Review the result in a skin-aware viewer. Only unrigged Studio and Skeuos single-mesh layouts are supported. Finish mesh edits before binding. The CLI writes a new file with a skeleton and weights, without animation clips.

## Ultra results

Three.js reopened all 76,094 vertices within 0.000001 model units of rest. The test checks the entire original binary buffer including the embedded image, and uses a stub for image decoding. It checks normalized weights, joint indices and local shape in coordinate-defined regions.

| Rotation in local radians | Sample | Vertices | Mean displacement |
| --- | --- | ---: | ---: |
| Positive X forearm, −0.8 about X | Positive X hand | 883 | 0.24475 |
| Negative X forearm, −0.8 about X | Negative X hand | 890 | 0.24466 |
| Head, 0.45 about Y | Front face | 1,017 | 0.05991 |

In each pose the other two samples moved less than 0.001 units. Sampled moving edges at least 0.00001 units long stayed within 10% of rest length. These checks do not measure elbow folds, finger separation, facial expression or anatomical correctness. The rig preserves existing topology.
