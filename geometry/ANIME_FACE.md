# Phases 9.3e–9.3i · Anime face study

**Start with the distance from the eyes to the chin.** The reference has a short, tapered lower face, a restrained mouth and a strong upper lash line. The original sculpt added depth to the lips and nose while keeping the front outline fixed. [Head shape in Studio](PHASE9.md#phase-93f--head-shape-and-profile) now lets a creator change proportions and add a profile drawing.

[Run the comparison](#run-the-comparison) · [Measurements](#what-the-mesh-shows) · [Production research](#what-transfers-to-skeuos) · [Head fit results](#phase-93f--test-the-head-shape) · [Eye detail](#phase-93g--check-the-eyes)

## Read the design before fitting

The [artist's account and character sheet](https://www.reddit.com/r/ChatGPT/comments/1ykoxjl/my_experience_modelling_a_3d_character_with_codex/) describe repeated modeling, paint-over feedback and animation checks. The author preferred a revised face even though it followed some lines less closely. Treat this as one production account. The turnaround drawing provides design cues. It does not establish the depth of a finished mesh or the repeatability of the workflow.

In the supplied screenshot, the front eye centers appear roughly 25–27 pixels apart. The mouth sits about 16 pixels below the eyes and the chin about 26 pixels below. At that size a two-pixel change is about 8% of the eye spacing. Eye corners, lash tips and the actual iris center are hard to separate. The bangs obscure parts of the brow and temples. Keep the profile nose and lip projections unmeasured until a larger, independently aligned side view is available.

| What to preserve | Where to look | What can go wrong |
| --- | --- | --- |
| Wide upper lash, tapered outer corner, light lower lid | Front and both 35° views | A dark closed ring around the whole eye makes it read as a socket. A deep panel hides the far iris. |
| Cheek turning gently into a narrow chin | Front outline and three-quarter cheek beside the mouth | Matching the front width alone can leave an inflated muzzle or a pinched far cheek. |
| Small front nose with a readable side break | Both profiles in clay | Treating a painted highlight as the tip can move the bridge off center. |
| Short mouth mark and quiet lower lip | Neutral, open jaw and profile | A dark full lip outline looks much heavier than the original mark. |
| Brows readable under separated locks | Compare color with clay and inspect both sides | Hair paint can be mistaken for a brow or fitted as part of the skin. |

### Proportions worth testing

Normalize vertical distances by the horizontal distance between the two eye centers. For Skeuos, compute each center as the midpoint of the two **input corner guides**. Use the average eye height, mean mouth corner height and the marked chin. The screenshot estimate uses visible eye centers and the mouth mark. These are approximate comparisons across different characters. The chin guide can be above the actual silhouette.

| Front view | Eye spacing in pixels | Eyes to mouth / spacing | Eyes to chin / spacing |
| --- | ---: | ---: | ---: |
| Reference screenshot, estimated | ~26 | ~0.6 | ~1.0 |
| Ember guides | 100 | 0.82 | 1.48 |
| Tide guides | 115 | 0.70 | 1.19 |
| Ultra guides | 111 | 0.82 | 1.21 |

Try a shorter lower face on a **new** test character. Keep the existing characters as controls. These ratios cannot determine an ideal anime face, a universal scale factor or a score for likeness. The original art is not bundled.

## Run the comparison

From the repository root with Rust installed, choose a new output directory.

```powershell
$env:SKEUOS_GALLERY = Join-Path $PWD 'face-review'
cargo test --manifest-path geometry/Cargo.toml --locked --lib character_gallery -- --ignored --nocapture
```

Open `face-review/ember/review.html` or `face-review/tide/review.html` in a browser. The [Rust test](src/inspect/refine/region/face/turntable.rs) embeds a contact sheet and measurements in each offline [viewer](examples/face-review.html). The HTML template in the repository needs the generated data. The viewer is a development tool separate from Studio.

1. Compare **Original clay** and **Rig clay**. Enable **Guides**. Check the jaw, lips and nose at −90° and 90°. Orange follows the original outer edge and mint follows the neutral rig. Coincident lines appear mint.
2. Compare **Color** with **Blink + gaze** at both 35° angles. Inspect the near lid and the far eye. Select **Jaw open** to inspect the mouth. **Wire** shows the density of the visible triangles.
3. To check a drawing, choose an image for the selected angle. Drag it over the right panel and adjust **Size** and **Opacity**. For a full sheet, enlarge one head and align the eyes first. On a profile, use the eye height and a second visible landmark away from the feature under review. Leave the nose free when judging nose projection.
4. Switch angles to compare. Each angle keeps its own image placement in memory. Reloading clears the references. The overlay changes neither the geometry nor the measurements.

The local Ultra case also requires the [Phase 5 fixtures](FACIAL_DETAIL.md#reproduce-the-benchmark) and matching front PNG. To rebuild it separately, choose another fresh folder.

```powershell
$env:SKEUOS_EXPRESSION_DIR = Join-Path $PWD 'ultra-review'
cargo test --manifest-path geometry/Cargo.toml --locked --lib expression_round_trip -- --ignored --nocapture
node geometry/tests/ultra-rig.mjs --expressions ultra-review/expression.glb --auto
```

Use the [Three.js checks](PHASE9.md#character-checks) with the corresponding gallery paths for Ember and Tide.

## What the mesh shows

![Ember from left profile through front to right profile. Rows show color, original clay, rig clay, wire, blink with gaze, and open jaw.](../docs/characters/angles.png)

*Ember, five angles from the same exported geometry. Rows show unlit color, original clay, rig clay, visible triangle edges, full blink with a rightward glance and open jaw. The simple head and painted hair expose the limits of the sculpt.*

Each column of `angles.png` uses a 384 × 384 orthographic crop. The frame is fixed per character using the source guides, with the rotation center 15% of the crop width forward of the source depth center. Color uses the texture directly. Clay uses recalculated normals and a fixed camera-space light. Rasterization uses the exported position deltas before skinning. See `angles.json` for angles, guide positions, front eye rectangles, visible pixel counts and profile samples.

| Rig | Front eye boxes, width × height | Teeth and tongue pixels, jaw open in front | Largest forward outline change |
| --- | --- | ---: | ---: |
| Ember | 50 × 20, 50 × 20 | 160 | 5 px |
| Tide | 57 × 22, 57 × 22 | 222 | 6 px |
| Ultra | 50 × 20, 52 × 20 | 193 | 6 px |

Eye boxes bound the visible recessed panels. The profile metric takes the largest signed increase in the rightmost occupied pixel per shared row at +90° from source to neutral rig. Orthographic projections from the opposite side share the mirrored outer boundary. Hair and clothing can occlude the skin. These are render pixels in different crops. They measure changes to the mesh, not errors against the drawing.

**A defect exposed by the new views.** Before the correction, Ember and Ultra hid both eye panels from the front but exposed one or two pixels in some turned views during a full blink with gaze. The upper and lower lid edges met in height but retained different depths. Matching the 3D edges alone still allowed the skeleton to separate them. The [expression exporter](src/inspect/refine/region/face/sculpt/expression.rs) now targets a shared seam and samples bone weights with both eyes closed. The exported starting pose stays open. Existing GLBs retain their original weights.

Across all three characters and five angles the closed blink now shows zero eye, mouth lining, tooth or tongue pixels. At neutral the mouth interior also stays hidden. The [Three.js test](tests/expressions.mjs) reopens each GLB and checks 31 paired points per lid seam with the head turned 0.42 radians. The test samples specific views and poses. It cannot rule out every intersection during motion.

**Remaining gap.** Ember and Tide retain rounded, nearly featureless side silhouettes. Ultra has a more pronounced nose and conspicuous texture stretching beside the jaw and behind the ear. Its near eye exposes 286 panel pixels at −90° and only 35 at +90°. Check the hair occlusion and socket placement separately before changing the eyes. The existing [neutral sculpt](src/inspect/refine/region/face/sculpt.rs) pins silhouette vertices and primarily changes depth. Another subdivision pass alone will leave the broad proportions in place.

## What transfers to Skeuos

| Evidence | Engineering decision |
| --- | --- |
| [Polygon Pictures on modeling *BLAME!*](https://cgworld.jp/interview/201705-blame-chara.html) describes standardizing cameras and reviewing where the cheek contour changes direction. | Lock framing for each comparison. Review the cheek and chin in clay before judging lighting. Keep an artist's preference alongside measured errors. |
| [CGWORLD's facial modeling lesson](https://cgworld.jp/feature/1511-modeling.html) describes muscle-oriented loops around eyes, mouth and smile lines. [SOAP, sections 5–6](https://arxiv.org/html/2505.05022v1) addresses deformation, topology correction and rigging across portrait styles. | Preserve loops and semantic regions when changing proportions. Keep hair separate from the skin fit. Reject flipped faces and seam drift, then rebuild expression targets on the accepted shape. No trained model was installed. |
| [The Renko avatar production breakdown](https://cgworld.jp/feature/202001-cgw257t1comp-2.html) describes mouth depth, deliberate nose diagonals, recessed eyes and separate iris, highlight and shadow controls. | Compare the current curved panel against a shallow socket with separate iris and highlight controls. Check the far eye, mouth corner and nose outline in oblique views. |
| [The Precure ending rig breakdown](https://cgworld.jp/article/335-meitanteiprecure02.html) describes splitting the upper lashes to control the intermediate blink. | Attach a tapered lash strip to the lid margin. Review closure at 0, 25, 50, 75 and 100% with gaze in both directions. Keep the lower lash lighter. |
| [Junya Motomura's GDC presentation](https://media.gdcvault.com/gdc2015/presentations/Motomura_Junya_GuiltyGearXrd.pdf) discusses controlling vertex normals for cel shading. The [VRM MToon specification](https://github.com/vrm-c/vrm-specification/blob/master/specification/VRMC_materials_mtoon-1.0/README.md) defines shading shift and outline controls. | Keep geometric normals for validation. Prototype separate shading controls for face shadow placement and line width. Sweep the light across a turning head. Verify the ordinary GLB fallback before VRM export. |
| [The artist's workflow](https://www.reddit.com/r/ChatGPT/comments/1ykoxjl/my_experience_modelling_a_3d_character_with_codex/) used editable hair curves, custom cross sections and view-dependent highlights. | Fit a scalp beneath the fringe first. Store guide curves, section shape, taper and twist independently of shading. Evaluate brow occlusion before adding physics. |

## Phase 9.3f · Test the head shape

[Reproduce the fit](PHASE9.md#reproduce-the-paired-fit) on **Lumen**, a procedural character with a known target. The target shortens the lower face by 7%, narrows the jaw, adds depth to the nose, lips and chin, and gives one cheek more volume. Its analytic deformation is separate from the fitter. Both meshes share vertex correspondence. The two 35° views are excluded from fitting.

![Lumen in four columns showing baseline, front fit, paired fit and target, each from the front, at 35 degrees and in profile](../docs/characters/head-fit.png)

*From left to right, original depth sculpt, front proportions with 5% jaw narrowing, the same fit with side marks, then the target. Compare the nose and the transition below the lower lip in the bottom row.*

| View | Depth sculpt | Front proportions | Front and profile |
| --- | ---: | ---: | ---: |
| Front | 5.52 / 8.14 | 0.53 / 1.20 | 0.53 / 1.20 |
| +35° | 6.34 / 9.51 | 2.49 / 5.76 | 0.63 / 1.97 |
| −35° | 6.29 / 9.51 | 2.40 / 5.76 | 0.57 / 1.61 |

Each pair is the median and 95th percentile of projected distance in a 384-pixel crop across 3,389 corresponding central face vertices. The [test](src/inspect/refine/region/face/gallery/proportion_study.rs) includes vertices regardless of occlusion. It checks unchanged front coordinates when adding the side view, unchanged triangle indices and UVs, and byte-identical vertices outside the head. The preview overlay aligns to within two pixels of all four sampled profile edges. The rig also passes the five-angle visibility checks.

The paired fit is closest in both oblique views. It still misses the asymmetric cheek and some curvature under the lip. This experiment uses synthetic marks, an upright head and a shared mesh. It measures geometric recovery on this example. Independent art, repeated human annotations, merged hair and neck surfaces and stronger asymmetry need separate validation.

## Phase 9.3g · Check the eyes

![A close-up of Tide looking left and right as the lids close in five steps](../docs/characters/eye-blinks.png)

*Each row follows the same eye from open through 25%, 50%, 75% and full blink. The top row looks left and the bottom row looks right. The upper margin carries the lashes while the iris stays behind it.*

The [eye renderer](src/inspect/refine/region/face/sculpt/expression/eyes.rs) bakes the sclera, iris fibers, pupil, dark outer rim, lower arc and glints into padded areas of the exported texture. It places the curved panel 0.112 eye widths behind the rim at its boundary, compared with 0.145 in the source treatment. More of the sideways stretch now falls on the white of the eye. The new lash relief and brow arch use the existing vertices and 15 expression targets. The individual lash tips are painted on the moving lid.

The [regression test](src/inspect/refine/region/face/gallery/eye_study.rs) reads the exported GLB and counts visible eye-panel pixels in a fixed 384 × 384 frame. It checks Ember and Tide at −35°, 0° and +35° in both directions of horizontal gaze. Each eye must lose visible area at every step and reach zero only at closure. These are Tide's counts for the eye on the left of the front image.

| View | Open | 25% | 50% | 75% | Closed |
| --- | ---: | ---: | ---: | ---: | ---: |
| −35° | 1,042 | 818 | 550 | 276 | 0 |
| Front | 1,918 | 1,440 | 956 | 473 | 0 |
| +35° | 1,824 | 1,413 | 943 | 467 | 0 |

The counts measure occlusion. Judge the iris silhouette and lash sweep separately in the close-ups. The glints move with the eye and the brow relief assumes an arch above the marked corners. A fringe or unusually placed source brows can still obscure that arch. [Try the style in Studio or from the CLI](PHASE9.md#phase-93g--illustrated-eyes).

## Phase 9.3h · Move the light

![Ember with standard shading, left and right cel lighting, and a turning blink](../docs/characters/ember-cel.png)

The light sweep showed two problems. A single broad band of light across the cheeks erased the nose, while the outline picked up little marks on the eyelid returns. Studio now mixes a smoother face normal into the lighting calculation, keeps some of the original surface shadow around the nose and suppresses the extra outline near the center of the face. The underlying vertex positions, normals and morphs stay unchanged.

The [WebGL comparison](tests/cel-view.js) renders a saved rig with the Studio shader. It changes each lighting control independently, then checks the head turn and a partial and full blink. Switching back to the original material must reproduce the first frame. The test measures pixel changes. Review the nose, brow and far eye visually at several head angles. A visible change alone cannot establish likeness.

The lighting samples use painted hair. The shader cannot cast a lock's shadow across the brow or recover a missing silhouette. [Reproduce the lighting test](PHASE9.md#reproduce-the-cel-preview).

## Phase 9.3i · Keep the eyes readable

![Tide with short Plum locks from three angles and three lighting conditions](../docs/characters/tide-hair.png)

A front view alone missed a problem with the short cut. A lock beside Tide's cheek hid 409 of 1,892 visible eye-panel pixels in a −30° view. Moving both inner locks outward at eye level kept the tips close to the cheeks. The [gallery test](src/inspect/refine/region/face/gallery/eye_study.rs) now compares visible pixels with and without hair at −30°, 0° and +30° with the brows raised. It checks that each open eye keeps at least 80% of its visible area on these examples and that neither panel shows at full blink. The measurement covers the eye openings. Check the painted brow and the silhouette by eye.

After the adjustment, visible eye-panel counts matched the original rigs at all three angles. Each pair below gives the left and right eye counts in front-view order, in a 384 × 384 orthographic crop. Closed eyes showed zero panel pixels throughout.

| Character and cut | −30° | Front | +30° |
| --- | ---: | ---: | ---: |
| Ember · Mist | 1,032 / 1,920 | 1,934 / 1,934 | 1,923 / 1,032 |
| Tide · Plum | 1,215 / 1,892 | 1,918 / 1,918 | 1,893 / 1,215 |

The [hair generator](src/inspect/refine/region/face/hair.rs) estimates the crown, head width and depth from the original rig using the eye spacing for scale. The cap supports two staggered layers of back locks, longer cheek pieces, seven bangs, fine outer strands and a crown curl. Each guide carries flattened cross sections that taper and twist toward its tip. Painted streaks survive ordinary GLB playback. The Cel shader adds a reflection that responds to the surface normal and light direction.

An existing painted hairline may remain visible between the locks, especially on a source that already has voluminous hair. The fit assumes a level head and the geometry follows the head as one rigid style. [Try both cuts and reproduce the test](PHASE9.md#phase-93i--editable-hair).

Next experiments include expressive corrections (9.3j), physics and VRM (9.3k), then independent likeness review (9.3l). See the [broader roadmap](../ROADMAP.md#phase-9-in-progress).
