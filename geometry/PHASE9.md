# Phase 9 · Character rigging

[Studio workflow](#studio-workflow) · [Hair](#phase-93i--editable-hair) · [Cel lighting](#phase-93h--cel-lighting-and-outlines) · [Illustrated eyes](#phase-93g--illustrated-eyes) · [CPU gallery](#run-the-character-gallery) · [Speech cues](#write-a-speech-clip) · [Checks](#character-checks) · [Body fitting](#phase-92--fit-a-character) · [Manual rigging](#phase-91--manual-rigging)

![Ember in a neutral pose, a wink and a rounded speech pose](../docs/characters/ember.png)

*Ember, rendered from the exported GLB. From left to right, the same mesh at rest, winking with a smile, and forming a rounded vowel.*

## Studio workflow

1. **Choose the original.** Start with a textured Studio character facing +Z, upright in a relaxed A pose with separated arms and legs. For a body-only copy, go directly to [Preview character rig](#phase-92--fit-a-character).
2. **Place seven guides.** Open **Align facial features** and choose the matching front image. Mark both eyes, the mouth corners and the chin in the same order on both views. Choose **Fit view**. Save the guides if you plan to revisit the fit. [Detailed placement instructions](#phase-93a--align-facial-features)
3. **Check the neutral face.** Choose **Preview sculpt**. Inspect the front and both 35° views in Clay and Texture. Adjust feature depth and subdivision, then choose **Update preview**. For a static model, choose **Save sculpted copy** here.
4. **Build the moving surfaces.** Stay in the sculpt preview. Keep the built-in speech demo or choose **Load speech JSON**. Select **Preview expressions**. Skeuos rebuilds the eyelid and lip contours, adds the mouth interior, fits the skeleton and writes the animation.
5. **Test the rig.** Choose **Frame face**. Blink one eye at a time, turn the head and use **Gaze**. Disable **Link eyes** to move each eye separately. Play the speech clip and check the mouth from both sides. **Stop speech** restores the manual mouth controls. **Reset face** clears facial weights and stops playback.
6. **Keep the result.** Choose **Save expression rig**, then **Export GLB** from the library. The GLB opens at rest and includes the timed clip. Pose weights and camera angles are temporary. Return to the original for further mesh edits.

## Phase 9.3i · Editable hair

![Tide with Plum hair under three lights, turning the head and viewed from the side and rear](../docs/characters/tide-hair.png)

*The top row shows the standard material and two Cel light directions. Below, the head turns 30°, then the whole character rotates for a near-profile and rear review. The hair is part of the exported mesh.*

1. Select a saved **expression rig** in the library. Choose **Add hairstyle**. Start from a level head with a clearly defined crown. Both the original and illustrated eyes work.
2. Under **Cut & color**, choose **Mist** for a longer bob or **Plum** for short, swept locks. Adjust the silhouette, base color and highlights. Select **Bangs** to edit the seven fringe tips in front-view order.
3. Choose **Update preview** after changing the cut. Switch between **Original** and **Preview**, orbit around the head, then choose **Frame head** to return to the front. Use **Raise brows** and **Turn head** to check clearance. Clay shows the silhouette without the painted highlights.
4. With **Preview** active, choose **Save hair copy**. The copy retains its source lighting preset, expression targets and speech clip. The editor's inspection pose and shading mode are temporary. Select the new copy and choose **Edit hairstyle** to revise it. Each edit replaces the generated locks and saves a separate rig.

| Control | JSON field | Range and effect |
| --- | --- | --- |
| Base color and highlight | `color`, `highlight` | Three RGB bytes each. The texture includes strand shading and a highlight band. |
| Shine | `shine` | 0–1. Controls the painted highlight and the extra moving reflection in Cel mode. |
| Length and volume | `length`, `volume` | 0–1 each. Length moves the side and back tips. Volume adds clearance around the fitted scalp. |
| Fringe sweep | `sweep` | −1 to 1. Bends the front guides in opposite directions. |
| Tip flare | `flare` | 0–1. Changes the outward curl of the tips and fine strands. |
| Bangs | `bangs` | Seven values from 0 to 1. Increase a value to extend that tip toward the brow. |

**Fit limits.** Skeuos preserves hair painted or modeled into the source. It can show through the fringe or neckline. Choose a matching base color or start with a short-haired source. Check the profile and collar at both ends of a turn. The locks overlap at their roots and follow the head rigidly. They have no collision simulation or secondary motion.

### Reproduce the hair comparison

Run the [gallery](#run-the-character-gallery) first. Each folder includes `hair.glb`. Ember uses [Mist](examples/hair.json) and Tide uses [Plum](examples/plum.json). To try a different cut from the repository root, use a fresh output filename for each step.

```powershell
cargo run --locked --manifest-path geometry/Cargo.toml -- hair-style character-gallery/ember/cel.glb geometry/examples/plum.json character-gallery/ember/short.glb
cargo run --locked --manifest-path geometry/Cargo.toml -- hair-style character-gallery/ember/short.glb geometry/examples/hair.json character-gallery/ember/revised.glb
node geometry/tests/ultra-rig.mjs --expressions character-gallery/ember/revised.glb --sample
node geometry/tests/cel-render.mjs character-gallery/ember/revised.glb character-gallery/ember/hair.png
```

The renderer uses the [same local Chrome setup](#reproduce-the-cel-preview) as the lighting test. The [geometry implementation](src/inspect/refine/region/face/hair.rs) adds a closed scalp and 49 closed locks with 16,400 vertices and 32,600 triangles in total. The single skinned primitive stores the recipe under `meshes[0].extras.hairStyle` and the original vertex, triangle and texture row counts under `hairStart`. Keep the Studio copy for editing. External tools that strip metadata or reorder vertices can prevent subsequent edits.

## Phase 9.3h · Cel lighting and outlines

![Tide under the standard material and two directions of cel lighting, then a head turn and blink](../docs/characters/tide-cel.png)

*Top row, the standard material followed by Cel with the light at −38° and +55°. Bottom row, a −22° head turn with the eyes open, half shut and closed. Both rows use the exported rig.*

1. Choose **Preview expressions → Cel** from the shading menu. Both source eyes and [illustrated eyes](#phase-93g--illustrated-eyes) work. Drag **Turn head** while adjusting the light. The light direction is relative to the camera.
2. Set **Outline** to zero to inspect the silhouette. Try a half blink and an open jaw, then restore the line width. Use **Reset lighting** to return to the preset.
3. Keep **Cel** selected when choosing **Save expression rig** to store these settings. Studio restores them when you select the copy. Saving in Texture, Wire or Clay keeps the standard material without a Cel preset.
4. In the library, **View → Cel** previews lighting on existing expression rigs. Library changes are temporary. **Restore saved lighting** returns to a stored preset. **Export GLB** always copies the saved file.

| Control | JSON field | Range | What changes |
| --- | --- | --- | --- |
| Light direction | `light` | −90° to 90° | Negative values put the light on the left. Zero lights the face from above the camera. |
| Shadow edge | `threshold` | 0.05–0.85 | Higher values put more of the face in shadow. |
| Softness | `softness` | 0.01–0.32 | Sets the width of the transition between lit and shaded areas. |
| Outline | `outline` | 0–3 CSS pixels | Sets the projected line width as you zoom. Zero disables the outline pass. |

The [Studio shader](../frontend/cel.ts) uses the same skin and morph weights for both passes. It smooths the lighting normals across the cheeks and uses the animated surface for secondary nose detail. The outline follows the silhouette and skips the central face. Illustrated eyes gain a light-dependent reflection over the painted glints. This is a stylized lighting model. Hair and clothing do not cast shadows onto the skin.

### Reproduce the Cel preview

The [gallery](#run-the-character-gallery) includes `cel.glb` in both character folders. To apply a different preset, edit a copy of [cel.json](examples/cel.json), keep all four fields and give the result a new filename. Run from the repository root.

```powershell
cargo run --locked --manifest-path geometry/Cargo.toml -- cel-style character-gallery/ember/illustrated.glb geometry/examples/cel.json character-gallery/ember/relit.glb
node geometry/tests/ultra-rig.mjs --expressions character-gallery/ember/relit.glb --sample
node geometry/tests/cel-render.mjs character-gallery/ember/relit.glb character-gallery/ember/lighting.png
```

The Rust step writes `meshes[0].extras.skeuosCel`. The gallery test checks that the entire binary buffer and all other JSON fields match the expression rig. External viewers can ignore the extra settings and render the standard material. A viewer needs the Studio shader to reproduce the exact lighting.

The last two commands use the project's npm dependencies. The [WebGL test](tests/cel-render.mjs) uses local headless Chrome with a temporary profile. Set `CHROME_PATH` if Chrome is outside the default Windows location. Use a trusted local gallery GLB. The test compares pixels after a light sweep, switching off outlines, turning the head and blinking. It also switches back to the original material and checks that the frame matches.

## Phase 9.3g · Illustrated eyes

![Ember with the source eye texture, illustrated turquoise irises, and a glance during a head turn](../docs/characters/ember-eyes.png)

*The first two frames share the same camera and expression. The third shows raised brows and a sideways glance at 26°.*

1. From **Preview sculpt**, choose **Eyes → Illustrated eyes**. The neutral sculpt still shows the source texture. Choose **Preview expressions** to build the new eyes.
2. Switch between **Texture** and **Clay**. Look for the lifted upper lid and the arch beneath the original eyebrow paint. Move **Blink** halfway and try **Gaze** in each direction.
3. Choose **Back to sculpt** to change the style. Choose **Save expression rig** to keep the illustrated version. **Save static sculpt** keeps the source eyes.

| Studio control | JSON key | Range | Effect |
| --- | --- | --- | --- |
| Iris color | `iris` | Three RGB bytes | Sets the base pigment for both irises. The upper shadow and lighter lower arc vary the final color. |
| Iris size | `size` | 0.75–1.20 | Scales the iris and pupil inside the same opening. The lids can cover part of a large iris. |
| Highlights | `shine` | 0–1 | Controls the bright reflected spots. Zero removes the spots and retains the pigment gradient. |
| Lashes | `lashes` | 0–1 | Adds a raised upper lash line with tapered outer tips and a lighter lower rim. Zero keeps the base lid. |
| Brow depth | `brows` | 0–1 | Adds relief beneath the brow. The original painted brow stays in place on the moving skin. |

The [example settings](examples/illustrated-eyes.json) give both eyes a gold iris. Omit `eye_style` to keep the source treatment. An empty `eye_style` object selects the illustrated defaults. The optional `head` and `eye_style` objects can appear together. Only `expression-rig` accepts illustrated eyes.

After [generating the gallery](#run-the-character-gallery), run this from the repository root. Use a new GLB filename each time. The Three.js check uses the project's npm dependencies.

```powershell
cargo run --locked --manifest-path geometry/Cargo.toml -- expression-rig character-gallery/tide/guides.json character-gallery/tide/source.glb character-gallery/tide/front.png character-gallery/tide/gold.glb geometry/examples/illustrated-eyes.json
node geometry/tests/ultra-rig.mjs --expressions character-gallery/tide/gold.glb --sample
```

Each gallery folder also contains `illustrated.glb`, its exact `illustrated.json` recipe, `eyes.png`, `eye-blinks.png` and `eye-coverage.json`. The GLB stores the resolved settings under `meshes[0].extras.eyeStyle`. The painted highlights follow gaze. Cel mode adds a separate moving reflection. [See the partial blink test and its limits](ANIME_FACE.md#phase-93g--check-the-eyes).

## Phase 9.3f · Head shape and profile

Use this step when the eyes line up but the chin is too long, the cheeks are too wide or the nose looks flat in profile. A side drawing is optional. [See the comparison on Lumen](ANIME_FACE.md#phase-93f--test-the-head-shape).

1. Select **Align facial features**, fit all seven front guides and choose **Preview sculpt → Head shape**. Keep the original visible on the left. Use a level front view with neutral lips.
2. Enable **Match front heights** to set the mouth and chin heights from the drawing, normalized by eye spacing. Leave it off for manual changes alone. **Cheek width**, **Jaw width** and **Lower face length** accept −12% to +12%. Negative values narrow or shorten the face. Start with small adjustments. The percent is the control strength before smooth falloff across the surface.
3. To fit depth, choose **Choose profile**. Click the middle of the side face in the image, or use the full image. Set the direction the nose points. Mark the **bridge at eye level**, **nose tip**, **lip seam** and **forward chin pad** in that order. The last mark belongs above the bottom edge of the chin. Click a numbered button to correct a mark. Select **Use these marks**.
4. Choose **Update preview**. Inspect the matching profile and move **Profile overlay** to compare both meshes with the drawing. Check the face from both 35° views with the overlay off. The three residuals measure remaining horizontal differences at the fitted nose, lips and chin in drawing pixels. A low residual cannot establish likeness at other angles.
5. Choose **Preview expressions** to build the moving surfaces on this shape or **Save sculpted copy** for the neutral surface. Changing the shape or accepting new side marks discards the old preview. **Reset settings** clears both the depth and shape controls. **Save guides** stores the front alignment only. The side marks stay in the current dialog.

The [Skeuos shape pass](src/inspect/refine/region/face/sculpt/head.rs) modifies a supported existing head. It applies the original depth relief, then adjusts the lower face relative to the eye line. The side fit uses the bridge as the horizontal origin and the bridge-to-mouth height for independent scale. It samples the forward surface near the centerline, then smoothly distributes the three depth corrections. The side pass keeps the adjusted front coordinates fixed.

**Limits.** Use an upright, near-orthographic profile of the same character, with at least 12 pixels vertically between the bridge and mouth. If the nose points the wrong way, the marks cross, the depth change exceeds 20% of the eye spacing, or a visible layer would cross another, check the marks. Leave the profile unset if features are hidden. The safeguards check sampled visibility and triangle quality. Connected hair, high collars and merged neck geometry may still deform, especially with larger width changes. Check the original and preview before saving.

### Reproduce the paired fit

From the repository root, choose a new directory. The [controlled study](src/inspect/refine/region/face/gallery/proportion_study.rs) creates the original mesh, two references, front guides, shape settings, a neutral GLB, an expression rig, renders and measurements.

```powershell
$env:SKEUOS_HEAD_DIR = Join-Path $PWD 'lumen'
cargo test --manifest-path geometry/Cargo.toml --locked --lib proportion_study -- --ignored --nocapture
cargo run --manifest-path geometry/Cargo.toml --locked -- sculpt-face lumen/guides.json lumen/source.glb lumen/front.png lumen/replay lumen/relief.json
node geometry/tests/ultra-rig.mjs --expressions lumen/rig.glb --sample
```

Both CLI face exporters accept this optional `head` object in the existing relief JSON. The example below uses Lumen's specific side drawing. Coordinates start at the top left, with X increasing rightward and Y increasing downward. The engine reads the numeric annotations directly. No side-image path or detector is required to replay them.

```json
{
  "eyes": 0.8, "nose": 0.55, "lips": 0.7, "cheeks": 0.3, "detail": 2,
  "head": {
    "match_front": true, "cheek_width": 0, "jaw_width": -0.05, "length": 0,
    "profile": {
      "size": [384, 384], "facing_left": true,
      "marks": [[112.5,188.5], [101.5,234.5908], [127.5,266.62], [141.5,293.4784]]
    }
  }
}
```

Omit `profile` to use front proportions alone. Omit `head` to reproduce the original depth sculpt. The optional `shape.json` reports target heights and maximum depth change in eye spacings, plus signed profile residuals and the profile overlay transform when a side view is supplied.

## Phase 9.3e · Face review

Run the [character gallery](#run-the-character-gallery) and open `ember/review.html` or `tide/review.html` in the output folder. Compare clay, color, topology and motion at five angles. Enable **Guides** to see the original feature heights and profile outlines. The optional drawing overlay is local to the browser. [See the measurements and modeling research](ANIME_FACE.md).

New expression rigs close both eyelid margins at the same depth and give matching points the same bone weights. Rebuild from the original unrigged model to update an older export. The offline viewer compares renders separately from Studio's interactive shape controls.

## Phase 9.3d · Gaze and speech

| Neutral | Look right | Full blink |
| :---: | :---: | :---: |
| ![Eyes facing forward](../docs/characters/rest.png) | ![Both irises shifted to screen right](../docs/characters/look.png) | ![Closed lids covering both eye surfaces](../docs/characters/blink.png) |

The 15 morph targets use weights from 0 to 1. Left and right refer to screen order in the initial front view. Each gaze slider drives one of two opposing targets at a time. The curved eye surface turns most at its center and tapers to zero motion at its stitched edge. This approximates a glance within a limited range. The rig has no separate eyeball joints.

| Region | Exported targets | What to check |
| --- | --- | --- |
| Lids and brows | `blinkLeft`, `blinkRight`, `browRaise` | A blink covers the iris without dragging it down. |
| Screen-left eye | `leftLookLeft`, `leftLookRight`, `leftLookUp`, `leftLookDown` | Disable linking and move only this eye. |
| Screen-right eye | `rightLookLeft`, `rightLookRight`, `rightLookUp`, `rightLookDown` | Check the opposite eye stays still. |
| Mouth | `smile`, `jawOpen`, `lipRound`, `tongueUp` | Open the jaw before lifting the tongue. Inspect the corners during a smile. |

The two dental arches each contain eight generated teeth. The tongue is a separate closed surface. Skeuos adds all 17 parts to the same indexed primitive and gives them new texture swatches. They are stylized estimates, since the reference does not show the inside of a closed mouth.

## Run the character gallery

From the repository root, use a Rust 2024 toolchain and platform linker. Cargo needs access to the dependencies on its first run. Choose a **new** directory for each run. The directory is relative to the geometry crate unless you use an absolute path as shown here.

```powershell
$env:SKEUOS_GALLERY = Join-Path (Get-Location) 'character-gallery'
cargo test --manifest-path geometry/Cargo.toml --locked --lib character_gallery -- --ignored --nocapture
```

The [gallery generator](src/inspect/refine/region/face/gallery.rs) builds Ember and Tide from mathematical surfaces, paints their textures and runs the same expression exporter as Studio. It creates a folder per character with `source.glb`, `front.png`, `guides.json`, `rig.glb`, clay and textured renders, and a comparison strip. Ember also includes a 42-frame animated PNG. These are procedural test models with simple bodies. Neither uses the local Ultra files.

![Tide in neutral, winking and speaking poses](../docs/characters/tide.png)

*Tide has a wider head, different eye spacing and a different mouth height. Both samples use the same sculpt settings.*

To recreate Ember with the CLI, run the following after generating the gallery. Use a fresh output filename.

```powershell
cargo run --locked --manifest-path geometry/Cargo.toml -- expression-rig character-gallery/ember/guides.json character-gallery/ember/source.glb character-gallery/ember/front.png character-gallery/ember/replay.glb geometry/examples/relief.json geometry/examples/speech.json
```

The last two arguments are optional. Omit both for the default sculpt and speech demo. To supply only new timings, keep [the default relief file](examples/relief.json) in the first optional position.

## Write a speech clip

Create a JSON array of timed mouth shapes, also called visemes. Each entry is a keyframe. The player blends linearly between adjacent shapes. To hold a shape, repeat it at a later time. This short example closes the lips, opens into a vowel, then returns to rest.

```json
[
  {"seconds": 0.00, "shape": "rest"},
  {"seconds": 0.12, "shape": "m"},
  {"seconds": 0.32, "shape": "a"},
  {"seconds": 0.55, "shape": "a"},
  {"seconds": 0.75, "shape": "rest"}
]
```

| Shape | Motion |
| --- | --- |
| `rest` | Neutral, closed mouth |
| `m` | Closed lips with slight rounding |
| `a` | Wide jaw opening |
| `e` | Spread lips with a smaller opening |
| `o` | Rounded lips and an open jaw |
| `l` | Raised tongue behind the upper teeth |
| `f` | Narrow opening with a small smile |

Use 2 to 2,048 cues. Start at zero with `rest`, increase seconds strictly and end with `rest` within 300 seconds. Studio accepts JSON files up to 256 KiB. The [built-in example](examples/speech.json) lasts 2.65 seconds. **Play speech** loops the silent clip and leaves blinks, gaze and head rotation available. The clip contains timing data only. There is no audio transcription or automatic synchronization.

## Character checks

| Character | Source | Rig vertices | Rig triangles |
| --- | --- | ---: | ---: |
| Ember | Procedural, narrower face | 19,789 | 38,164 |
| Tide | Procedural, wider face | 19,357 | 37,300 |
| Ultra | Local Phase 5 generation, seed 42 | 89,504 | 168,904 |

After generating the gallery, install the repository's JavaScript dependencies and check both files in Three.js.

```powershell
npm.cmd ci
node geometry/tests/ultra-rig.mjs --expressions character-gallery/ember/rig.glb --sample
node geometry/tests/ultra-rig.mjs --expressions character-gallery/tide/rig.glb --sample
```

The tests reopen the exported skin and animation, sample five weights per target, inspect normals, check the eyes during a head turn and look for triangle crossings in eight poses. The crossing check samples a front region, skips shared vertices and does not detect every coplanar contact. The gallery shares one construction method across two sets of proportions. These checks cannot establish performance on arbitrary scans, occluded faces or characters with very different proportions.

### Troubleshooting

| Symptom | What to try |
| --- | --- |
| Saved guides fail to load | Reopen the exact original GLB and front image. Both checksums are recorded in the guide file. |
| A feature crosses a seam or the mesh would fold | Move the marks onto visible skin, use two subdivision passes and reduce neutral depth. If hair or glasses cover the feature, use a clearer source. |
| Body fitting reports ambiguous sections | Check for a relaxed A pose with a clear gap on each side of the torso. Manual body fitting is available separately. |
| Only the five original controls appear | Older 9.3c copies have no speech clip. Rebuild from the original guides to add the new targets. |
| A GLB viewer opens a still face | Choose the animation named `Speech` in a viewer that supports skinned GLBs and morph targets. |

## Phase 9.3c · Preview expressions

Start with the original textured, unrigged A-pose character facing +Z. In **Align facial features**, load the front reference and guides, then choose **Preview sculpt**. Check the neutral face first. **Preview expressions** builds the expression surfaces and body rig from the same inputs and sculpt settings in one operation.

1. Use **Frame face** and switch between Texture, Clay and Wire. Try each blink separately, then raise the brows, smile and open the jaw. Turn the head to check the lid edges and lips from another angle.
2. **Save expression rig** creates a separate GLB with a 15-joint skin. The first release included five morph targets. Current exports include the [additional gaze and speech targets](#phase-93d--gaze-and-speech). The saved model starts with all weights at zero.
3. For mesh edits or a new fit, return to the unrigged source. If a cut is rejected, check that all seven anchors lie on visible skin. Try two subdivision passes. Hair crossing a feature, large seams or a coarse mesh can prevent fitting.

Skeuos fits contour rings to the source skin and moves the lids over independent textured eye surfaces. The lip rims turn inward to a recessed lining. The jaw control deforms the lower lip and chin.

The exporter keeps a single indexed primitive, adds padded texture strips for the new surfaces and stores sparse position and normal deltas. The original asset is unchanged. The mesh extras include the face center, eye spacing and three half-open triangle ranges for the two eye surfaces and mouth lining.

### Reproduce the Ultra expression rig

Run from the repository root with the local Phase 5 fixtures. Use a new destination file. Optionally append the path to a [sculpt settings file](#reproduce-the-ultra-sculpt).

```powershell
cargo run --manifest-path geometry/Cargo.toml --locked -- expression-rig geometry/examples/ultra-face.json output/Skeuos-Phase5/examples/ultra.glb output/Skeuos-Phase5/examples/character-front-reference.png output/ultra-expressions.glb
node geometry/tests/ultra-rig.mjs --expressions output/ultra-expressions.glb --auto
cargo test --manifest-path geometry/Cargo.toml --locked --lib expression_round_trip -- --ignored --nocapture
```

The fixed 384 × 384 front crop gives the following visible pixel counts on the current Ultra export. They measure occlusion on this character. The Three.js test also repeats the elbow, knee and head checks.

| Pose | Left eye | Right eye | Lining | Teeth and tongue |
| --- | ---: | ---: | ---: | ---: |
| Rest | 660 | 682 | 0 | 0 |
| Half blink and half-open jaw | 327 | 346 | 63 | 112 |
| Full blink | 0 | 0 | 0 | 0 |
| Open jaw | 660 | 682 | 125 | 214 |
| Wink, raised brows, smile and open jaw | 0 | 682 | 147 | 229 |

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

The command writes `model.glb`, `relief.json` and 30 before-and-after PNGs covering front, both 35° angles and both profiles. Pass an edited `relief.json` as the final argument to try new settings. Each depth strength ranges from 0 to 1 with at least one nonzero. The defaults are `{"eyes":0.8,"nose":0.55,"lips":0.7,"cheeks":0.3,"detail":2}`.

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

The [face study](FACIAL_DETAIL.md) compares texture, geometry and triangle coverage across three resolutions and tests whether subdivision alone adds relief. It includes an offline viewer and the research behind the alignment, sculpting and rigging tools. Independent profile fitting and broader evaluation remain open.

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
