# Phase 9.3 · From painted features to facial geometry

Research and local benchmark · 23 December 2026

**Follow-up study.** [Phase 9.3e](ANIME_FACE.md) measures the exported face from five angles, checks the lid seam under head rotation and compares guide proportions with an illustrated turnaround.

[Phase 9.3f](ANIME_FACE.md#phase-93f--test-the-head-shape) compares front and paired profile fitting. [Phase 9.3g](ANIME_FACE.md#phase-93g--check-the-eyes) follows the moving lashes and iris through five blink positions. [Try the illustrated eye controls](PHASE9.md#phase-93g--illustrated-eyes) on an expression rig.

**Start by lining up the eyes, nose and lips on the unrigged face.** Preserve the character's illustrated proportions. Give the eyelids and mouth deliberate contours before adding small surface details. The first useful result is a face that still reads correctly with the texture hidden and the head turned.

The benchmark, offline comparison viewer, [seven-anchor alignment preview](PHASE9.md#phase-93a--align-facial-features), [neutral sculpt](PHASE9.md#phase-93b--sculpt-a-neutral-face) and [expression rig](PHASE9.md#phase-93c--preview-expressions) are implemented. No external model was installed or evaluated. The source GLBs remained byte-identical.

## What the current character actually contains

The local front reference is 444 × 811 pixels. A visual estimate puts the iris centers around (211, 87) and (243, 87), only about 32 pixels apart. Each visible eye spans roughly 15 pixels. Preserve its distinctive shape and brow angle. A one-pixel disagreement in this image is already about 3% of the distance between the eyes. Enlarging the crop helps a person mark it but supplies no additional observations.

The [fixture study](src/inspect/refine/region/face_study.rs) uses the same depth rasterizer and seam-aware normals as the editor. It renders each saved character from the front and from ±35° with unlit color, clay shading and visible triangle edges. These are three views of an estimate. They cannot establish the character's true profile.

| Front window | Standard | High | Ultra | Ultra median triangles crossed vertically |
| --- | ---: | ---: | ---: | ---: |
| Eye −X | 20 / 425 | 57 / 384 | 102 / 408 | 10 |
| Eye +X | 27 / 425 | 76 / 386 | 121 / 409 | 10 |
| Nose | 16 / 420 | 73 / 400 | 116 / 420 | 12.5 |
| Mouth | 25 / 351 | 56 / 338 | 98 / 351 | 9 |

Each pair counts visible triangles and distinct nearest texture texels sampled in a fixed rectangle. The last column takes the median number of distinct visible triangles touched by each vertical line in that window. These are coverage measurements, not anatomical labels, independent observations or usable edge loops. Each atlas is 1024 × 1024. The rectangles include some surrounding skin, and the character shifts slightly across resolutions.

**The eyes are the biggest opportunity.** In color the brows, dark upper lash line and warm irises make the expression recognizable. The clay view shows a broad change in slope below the brow with very little definition of the upper and lower lid margins. The wire view shows grid-like triangles crossing the eyelids. Moving a patch of those triangles downward would also move the painted iris.

**Check alignment before sculpting.** In the 384 × 384 Ultra front render, the maximum depth in the nose window is at (190, 208). A manual pick near the painted tip at (209, 222) lies about 24 render pixels away. The painted highlight, the actual tip and the most forward sample can differ. This is a reason to review registration, not a measured 3D error or a prescription to move the nose 24 pixels. Use the viewer to test alternative picks.

**The lips are mainly a color cue.** A line and lower-lip shadow are visible in color. The neutral clay surface gives little indication of a separate upper rim, lower rim or opening. A dark painted seam gives no evidence about teeth or the mouth interior.

### Control experiment

I ran the existing [midpoint subdivision](src/inspect/refine/region/construct.rs) once on Ultra in memory, then rendered both meshes with identical camera settings. The triangle count rose from 143,208 to 572,832. Across all 9,380 pixels in the four windows the maximum absolute depth change was **0.00005045 pixel** in the orthographic frame. This measures depth at the specified sample positions, not a shaded-image difference. Midpoints provide more vertices to move. The new relief still has to come from a fitted shape or an explicit sculpt.

## What the research changes

| Question | Evidence | Decision for Skeuos |
| --- | --- | --- |
| Can one detector cover all styles? | [Google Face Landmarker](https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker) provides 478 landmarks and 52 expression coefficients. [hysts' anime detector](https://github.com/hysts/anime-face-detector) targets near-frontal illustrated faces with 28 points. [PAniC-3D](https://openaccess.thecvf.com/content/CVPR2023/papers/Chen_PAniC-3D_Stylized_Single-View_3D_Reconstruction_From_Portraits_of_Anime_Characters_CVPR_2023_paper.pdf) examines stylized portraits with complex hair and accessories. | Benchmark each detector against hand marks on the same inputs. Start with editable guides that work offline without a detector. Neither point count nor expression coefficients establish mesh quality. |
| How can a stylized face keep its proportions? | [SOAP](https://arxiv.org/html/2505.05022v1) fits a deformable rigged template across styles and discusses topology damage from large deformations. [MeshLAM](https://arxiv.org/abs/2604.22865) predicts shape and texture separately. | Preserve the artist's eye width, spacing, tilt, chin and jaw. Fit the face alone. Exclude bangs, ribbons, ears and loose strands from the skin solve. Treat generated views as hypotheses. |
| How should eyelids move? | [Disney Research on eyelids](https://studios.disneyresearch.com/2015/07/27/detailed-spatio-temporal-reconstruction-of-eyelids/) treats the moving lid as its own reconstruction problem. [Bhat et al.](https://www.cs.cmu.edu/~kiranb/facialCapture/bhatSCA13.pdf) use contour constraints around mobile facial features. | Fit arcs between the corners. Check eyelid contact with an eye surface throughout closure. Keep the iris independent of the lid before promising blinks or gaze. |
| How much shape should come from shading? | [DECA](https://deca.is.tue.mpg.de/) separates persistent detail from expression-dependent displacement. [Smith et al.](https://openaccess.thecvf.com/content_CVPR_2020/papers/Smith_A_Morphable_Face_Albedo_Model_CVPR_2020_paper.pdf) model facial reflectance separately. | Keep painted lines and highlights out of the height field. Use geometry for silhouettes, lids and lips. Reserve optional normal detail for features that survive review under lighting from both sides. |
| How do we keep edits local? | [Sorkine and Alexa](https://igl.ethz.ch/projects/ARAP/) describe locally rigid surface deformation with constraints. | Compare a fixed-boundary deformation against the existing brush on the same landmarks. Constrain the boundary and solve seam duplicates together. This preserves shape locally but cannot create an opening. |
| When can the mouth actually open? | [OmniFaceRig](https://arxiv.org/abs/2606.08043) separates eligibility checks, template registration, oral geometry and collision-aware transfer. Its [limitations](https://arxiv.org/html/2606.08043v3) include penetration at extreme poses. | Stage a closed-mouth sculpt first. Opening requires separate lip margins, inner lining and clearance tests. The paper's GPU and external-model assumptions do not establish performance on the Studio CPU path. |
| What counts as evidence of improved shape? | [NoW](https://now.is.tue.mpg.de/) evaluates against aligned reference geometry. | Use known surfaces for 3D error and held-out artwork for visible contour checks. Keep the two scores separate. The illustrated fixture has no scan ground truth. |

### Model and redistribution choices

Use the existing Rust renderer, explicit user marks and original geometry for the first prototype. This keeps a no-download CPU path. The [DECA license](https://github.com/yfeng95/DECA/blob/master/LICENSE) limits its model and software to noncommercial scientific research. The [FLAME license page](https://flame.is.tue.mpg.de/modellicense.html) distinguishes the attribution-licensed **FLAME 2023 Open** model from the other releases. Evaluate the exact asset, model weights, dependencies and attribution obligations separately before any distribution. No paper's implementation or dataset is required to reproduce this study.

## Proposed implementation sequence

### 9.3a · Match the face before changing it

1. Start from the original unskinned GLB. Store its Skeuos checksum, reference dimensions and checksum, camera, crop and artist corrections. Reopening a stale recipe should fail before writing anything.
2. Ask for a neutral close-up from the same character when available. A real three-quarter or side drawing provides the strongest extra constraint on the nose, lips and chin. Keep the full-body reference for head scale. Do not silently substitute a different expression.
3. Seed the crop from the head joint if available. Support a manually placed box so an unsupported body pose does not block face work. Use the existing depth buffer to pick a triangle and barycentric coordinates, and recheck visibility after each deformation.
4. Fit translation, scale and in-plane rotation first. Use the eye corners, mouth corners and chin with an overlay. Inspect whether all features share one offset before assigning any error to geometry. Keep camera changes, texture registration and mesh edits as separate proposals.
5. Mark each landmark visible, uncertain or occluded. Exclude occluded targets. Do not reflect hidden details onto the opposite side without showing the proposal. Keep any centerline symmetry penalty weak enough to retain intentional asymmetry.

| Guide group | Placement | Use |
| --- | --- | --- |
| Eyes | Inner and outer corners, upper and lower lid peaks and pupil center per side | Preserve aperture, tilt and gaze. The pupil guides appearance only. |
| Brows | Inner end, arch and tail per side | Retain the expression and distinguish hair from the brow ridge. |
| Nose | Root, bridge, tip, base and two wings | Separate front alignment from profile depth. Do not infer nostril holes from shadow. |
| Lips | Two corners, two upper peaks, central notch, seam center and lower midpoint | Fit upper and lower contours independently. Retain the illustrated mouth width. |
| Outline | Two cheek landmarks, two jaw turns and chin | Protect lower-face shape and head-to-neck continuity. Re-evaluate the visible outline for each camera. |

These 34 proposed guide points are an optional vocabulary. Start with seven anchors, the four eye corners, two lip corners and chin. Add only points the image supports. Record the original pixel location and its uncertainty. Use iris centers as a normalization distance only if both are visible and the gaze is near frontal.

### 9.3b · Resolve the neutral sculpt

The first implementation compares fixed topology with one and two passes of local subdivision. It estimates depth from a front view. The research goals below extend beyond this release, particularly side-reference fitting and rebuilding the patch with contour-following rings.

Work in a connected skin patch with locked boundaries. Solve the broad cheek, chin and bridge shapes first. Then refine the following areas independently, in priority order.

1. **Eyes.** Lay down inner and outer corners, a continuous upper rim, a lighter lower rim and a crease fading toward the corners. Preview the socket in profile. Preserve the stylized iris scale and avoid imposing a human eyeball radius on an exaggerated design.
2. **Mouth.** Build a continuous lip seam, a restrained upper bow, lower-lip volume, corners and a shallow transition to the chin. Keep the corners connected. Preserve the source expression at rest.
3. **Nose.** Fit bridge width and tip position in front view. Use the side reference for tip projection, wings and the underside. Protect the transition into the cheeks. Keep depth changes optional when only a front image is available.
4. **Cheeks and jaw.** Match the cheek contour, jaw taper and chin from multiple views. Keep the hairline, ears and neck fixed. Add subtle brow and cheek support last so they do not erase the eye shape.

Compare three candidates using identical guides, starting geometry and camera. Use a baseline with camera and color registration only, a deformation with fixed topology, and a locally rebuilt patch with contour-following rings. Choose the simplest result that passes the checks. If the existing mesh cannot represent two separate contours, stop and offer patch replacement. Keep UV seams distinct, preserve the outer boundary exactly and interpolate attributes only within a chart.

### 9.3c · Add expression-ready surfaces

For a true blink, give the iris and sclera their own surface and remove the duplicate eye paint beneath the moving lid. For jaw motion, create an actual opening and inner lip return, then an oral lining. Add teeth and tongue only as clearly identified new geometry. A closed neutral face can ship without these parts.

Test left and right blink, brow raise, a small smile and jaw opening individually before combinations. Inspect weights 0, 0.25, 0.5, 0.75 and 1, then combine blink with a head turn and smile with jaw opening. Watch for iris smearing, lid penetration, lip inversion, exposed holes, tooth collisions and neck movement.

The [glTF morph-target tutorial](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_017_SimpleMorphTarget.html) explains weighted vertex deltas. The [glTF specification](https://github.com/KhronosGroup/glTF/blob/main/specification/2.0/Specification.adoc#3714-morph-targets) defines their application before skinning. Finalize topology and UV duplication before authoring deltas. Keep neutral weights at zero. Test normals as well as positions after reopening in Three.js.

**Export layout.** The [expression exporter](src/inspect/refine/region/face/sculpt/expression.rs) completes the static geometry and texture charts before [binding](src/inspect/rig.rs). It then appends the morph targets to the same primitive. The [editing checks](src/inspect/cleanup.rs) still reject skinned models and morph targets. Separate eyeball rotation and multi-primitive editing remain open.

## How to decide whether a revision is better

| Test | Measurement and acceptance decision |
| --- | --- |
| Face resemblance | Mark a second set of points or curves that were not used in fitting. Report median and 95th-percentile reprojection error per feature in source pixels. Repeat the annotation to estimate uncertainty. Do not claim a win smaller than this uncertainty. |
| Profile | Hold out an independently supplied angle. Compare nose tip, upper lip, lower lip and chin offsets separately. Flag unknown depth if a profile is unavailable. |
| Actual relief | Review unlit texture, clay lit from opposite directions and the wire mesh. On a known synthetic head compare aligned point-to-surface error and normal angles. A color-only improvement cannot pass the geometry test. |
| Topology | Reject new flipped or degenerate triangles, unintended holes, non-manifold edges, boundary drift and self-intersections. Check UV orientation and the protected vertex set outside the patch. |
| Motion and export | Verify both eyes can close without moving the irises, the closed mouth has no gap and no teeth cross the lips. Compare posed positions before and after GLB export. Re-run the Phase 9.2 limb checks. |
| Generalization | Test an independent stylized character, a face with bangs or glasses, a deliberately asymmetric face, a tiny full-body reference and a profile-only input. Record rejected cases. Three resolutions of one character count as one character. |

**Current evidence.** The eye-and-mouth alignment preview supports seven anchors and four independent check points on the Ultra regression case. The [9.3d gallery and checks](PHASE9.md#character-checks) extend the coverage to two procedural characters. The [articulation code](src/inspect/refine/region/face/sculpt/expression/articulation.rs) adds a bounded gaze deformation, two eight-tooth arches, a tongue and seven timed mouth poses. The tests measure panel visibility and sample triangle crossings. Dense contour evaluation, audio alignment and independent profile validation remain open.

## Reproduce the benchmark

From the repository root, use a new directory under an existing parent. The three checksum-pinned GLBs live in the local Phase 5 examples directory. The test is opt-in because these generated files are outside version control.

```powershell
$env:SKEUOS_STUDY_DIR = Join-Path $PWD 'output/face-study-new'
cargo test --manifest-path geometry/Cargo.toml --offline --locked --lib face_study -- --ignored --nocapture
node geometry/examples/face-study.mjs $env:SKEUOS_STUDY_DIR
```

Open `face-study.html` in that directory. Select a resolution, switch angles, hide the guides or click the texture to compare the same point across the three panels. The HTML contains all 27 renders and the measurements. It does not load remote scripts or upload the source.
