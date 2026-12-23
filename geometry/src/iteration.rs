//! One bounded modeling run. Keep only the accepted geometry and an audit of
//! attempts. Neither the assistant nor this evaluator receives a save handle.
use crate::{Camera, MeshEdit, ModelPreview, Recipe, SharedReference, checksum};
use image::GrayImage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type Check<T> = Result<T, &'static str>;

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IterationPlan {
    pub goal: String,
    pub plan: Vec<String>,
    pub budget: usize,
    pub target: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IterationReport {
    #[serde(flatten)]
    pub plan: IterationPlan,
    pub best_step: usize,
    pub stopped: Option<&'static str>,
    pub history: Vec<Attempt>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub step: usize,
    pub accepted: bool,
    pub method: &'static str,
    pub reason: &'static str,
    pub checksum: Option<String>,
    pub scores: Vec<Score>,
    pub triangles: Option<usize>,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub camera: Camera,
    pub mask_checksum: String,
    #[serde(rename = "silhouetteIoU")]
    pub silhouette_iou: f64,
}

// Width and horizontal center measured as fractions of subject height.
struct Profile {
    aspect: f64,
    rows: Vec<Option<(f64, f64)>>,
}
impl Profile {
    fn from_mask(mask: &GrayImage) -> Self {
        let rows: Vec<_> = mask
            .rows()
            .map(|line| {
                let mut xs = line.enumerate().filter(|(_, p)| p[0] > 100).map(|(x, _)| x);
                let l = xs.next()?;
                Some((l, xs.next_back().unwrap_or(l)))
            })
            .collect();
        let top = rows.iter().position(Option::is_some).unwrap();
        let bottom = rows.iter().rposition(Option::is_some).unwrap();
        let h = (bottom - top + 1) as f64;
        let left = rows.iter().flatten().map(|p| p.0).min().unwrap();
        let right = rows.iter().flatten().map(|p| p.1).max().unwrap();
        let center = (left + right) as f64 / 2.;
        Self {
            aspect: (right - left + 1) as f64 / h,
            rows: rows[top..=bottom]
                .iter()
                .rev()
                .map(|r| {
                    r.map(|(l, r)| ((r - l + 1) as f64 / h, ((l + r) as f64 / 2. - center) / h))
                })
                .collect(),
        }
    }
    fn at(&self, f: f64) -> Option<(f64, f64)> {
        let y = ((self.rows.len() - 1) as f64 * f.clamp(0., 1.)).round() as usize;
        let mut sum = (0., 0., 0.);
        for &(w, x) in self.rows[y.saturating_sub(2)..(y + 3).min(self.rows.len())]
            .iter()
            .flatten()
        {
            sum = (sum.0 + w, sum.1 + x, sum.2 + 1.);
        }
        (sum.2 > 0.).then(|| (sum.0 / sum.2, sum.1 / sum.2))
    }
}
pub(crate) struct Measurement {
    score: Score,
    target: Profile,
    actual: Profile,
    pub overlay: String,
}
impl Measurement {
    pub fn new(
        camera: Camera,
        silhouette_iou: f64,
        target: &GrayImage,
        actual: &GrayImage,
    ) -> Self {
        Self {
            score: Score {
                camera,
                mask_checksum: checksum(target.as_raw()),
                silhouette_iou,
            },
            target: Profile::from_mask(target),
            actual: Profile::from_mask(actual),
            overlay: String::new(),
        }
    }
}

pub struct Iteration {
    pub report: IterationReport,
    best: ModelPreview,
    views: Vec<Measurement>,
    references: Vec<SharedReference>,
    source: Option<Vec<u8>>,
}

fn evaluate(preview: &ModelPreview, refs: &[SharedReference]) -> Check<Vec<Measurement>> {
    let q = preview
        .inspection
        .quality
        .as_ref()
        .ok_or("Missing mesh inspection.")?;
    if q.winding_conflicts + q.non_manifold_edges + preview.inspection.degenerate_triangles > 0
        || q.texture_issue.is_some()
    {
        return Err("Resolve mesh or texture defects before iterating.");
    }
    if preview.collision_counts.unresolved != 0 || preview.collision_counts.overlaps != 0 {
        return Err("Overlapping or unresolved assembly parts.");
    }
    if serde_json::to_vec(&preview.recipe)
        .map_err(|_| "Invalid recipe.")?
        .len()
        > 60000
    {
        return Err("Reduce the recipe size for Studio replay.");
    }
    refs.iter().map(|r| r.measure(&preview.bytes)).collect()
}

impl Iteration {
    pub fn start(
        plan: IterationPlan,
        refs: &[SharedReference],
        recipe: Recipe,
        source: Option<&[u8]>,
    ) -> Check<Self> {
        let valid = |s: &String| !s.trim().is_empty() && s.len() <= 400;
        if !(1..=8).contains(&plan.budget)
            || !(0.01..=1.).contains(&plan.target)
            || !valid(&plan.goal)
            || !(1..=8).contains(&plan.plan.len())
            || !plan.plan.iter().all(valid)
        {
            return Err(
                "Supply a goal, 1–8 short plan items, a 1–8 step budget and a target from 0.01 to 1.",
            );
        }
        if refs.is_empty()
            || refs.len() > 4
            || refs
                .iter()
                .enumerate()
                .any(|(i, r)| refs[..i].iter().any(|x| x.camera == r.camera))
        {
            return Err("Provide one to four distinct reference cameras.");
        }
        let mut best = recipe.preview(source)?;
        if best.read_only {
            if !matches!(&recipe,Recipe::Mesh{edits,..} if matches!(edits.as_slice(),[MeshEdit::Inspect]))
            {
                return Err("A fit overlay cannot be the baseline.");
            }
            let bytes = source.ok_or("Missing source mesh.")?;
            best.bytes = bytes.to_vec();
            best.checksum = checksum(bytes);
        }
        let views = evaluate(&best, refs)?;
        let baseline = Attempt {
            step: 0,
            accepted: true,
            method: "baseline",
            reason: "Starting model",
            checksum: Some(best.checksum.clone()),
            triangles: Some(best.inspection.triangles),
            scores: views.iter().map(|v| v.score.clone()).collect(),
        };
        let mut run = Self {
            report: IterationReport {
                plan,
                best_step: 0,
                stopped: None,
                history: vec![baseline],
            },
            best,
            views,
            references: refs.to_vec(),
            source: source.map(<[u8]>::to_vec),
        };
        run.check_limit();
        Ok(run)
    }
    pub fn best(&self) -> &ModelPreview {
        &self.best
    }
    pub fn overlays(&self) -> Vec<String> {
        self.views.iter().map(|v| v.overlay.clone()).collect()
    }
    pub fn finish(&mut self) {
        self.report.stopped.get_or_insert("Finished by assistant");
    }
    fn check_limit(&mut self) {
        if self
            .views
            .iter()
            .all(|v| v.score.silhouette_iou >= self.report.plan.target)
        {
            self.report.stopped = Some("Target reached in every view");
        } else if self.report.history.len() > self.report.plan.budget {
            self.report.stopped = Some("Step budget reached");
        }
    }
    // Each attempted build consumes a step. Never advance on a stale request.
    pub fn advance(&mut self, step: usize, proposal: Option<Recipe>) -> Check<()> {
        if self.report.stopped.is_some() {
            return Err("This iteration has stopped. Inspect the retained recipe.");
        }
        if step != self.report.history.len() {
            return Err("Stale step. Request iteration_status.");
        }
        let mut row = Attempt {
            step,
            accepted: false,
            method: if proposal.is_some() {
                "proposal"
            } else {
                "local fit"
            },
            reason: "",
            checksum: None,
            scores: vec![],
            triangles: None,
        };
        let trial = (|| {
            let recipe = match proposal {
                Some(r) => r,
                None => self.suggest()?,
            };
            let next = recipe.preview(self.source.as_deref())?;
            if next.read_only {
                return Err("A read-only overlay cannot replace a model.");
            }
            row.checksum = Some(next.checksum.clone());
            row.triangles = Some(next.inspection.triangles);
            let views = evaluate(&next, &self.references)?;
            row.scores = views.iter().map(|v| v.score.clone()).collect();
            let q = next.inspection.quality.as_ref().unwrap();
            let prev = self.best.inspection.quality.as_ref().unwrap();
            if q.boundary_edges > prev.boundary_edges
                || q.texture_present != prev.texture_present
                || (self.source.is_some() && q.components != prev.components)
            {
                return Err("Mesh integrity regressed");
            }
            let mut gain = 0.;
            for (old, new) in self.views.iter().zip(&views) {
                let delta = new.score.silhouette_iou - old.score.silhouette_iou;
                if delta < 0. {
                    return Err("A reference view regressed");
                }
                gain += delta;
            }
            if gain / (views.len() as f64) < 0.0001 {
                return Err("No measurable improvement");
            }
            Ok((next, views))
        })();
        match trial {
            Ok((next, views)) => {
                row.accepted = true;
                row.reason = "Improved without regression";
                self.best = next;
                self.views = views;
                self.report.best_step = step;
            }
            Err(e) => {
                row.reason = e;
                self.report.stopped = Some(e);
            }
        }
        self.report.history.push(row);
        if self.report.stopped.is_none() {
            self.check_limit();
        }
        Ok(())
    }

    // Keep height fixed. Aggregate opposing cameras in model coordinates.
    // First correct global proportions, then adjust individual profile rows.
    fn suggest(&self) -> Check<Recipe> {
        let mut recipe = serde_json::to_value(&self.best.recipe).map_err(|_| "Invalid design.")?;
        let unsupported = "Use an assistant proposal for complex assemblies or source mesh edits.";
        let output = recipe["output"].clone();
        let part = match recipe["kind"].as_str() {
            Some("assembly.v1") => recipe["steps"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|s| s["id"] == output)
                .ok_or(unsupported)?,
            Some("extrude.v1") => &mut recipe,
            _ => return Err(unsupported),
        };
        let number = |v: &Value| v.as_f64().ok_or("Invalid dimension.");
        let mut cylinder = vec![];
        for side in [false, true] {
            let views: Vec<_> = self
                .views
                .iter()
                .filter(|v| matches!(v.score.camera, Camera::PositiveX | Camera::NegativeX) == side)
                .collect();
            if views.is_empty() {
                continue;
            }
            let ratio = views
                .iter()
                .map(|v| v.target.aspect / v.actual.aspect)
                .sum::<f64>()
                / views.len() as f64;
            let scale = ratio.clamp(0.65, 1.5);
            if part["op"] == "box" {
                let index = if side { 2 } else { 0 };
                part["size"][index] = json!(number(&part["size"][index])? * scale);
            } else if part["op"] == "cylinder" {
                cylinder.push(scale);
            } else {
                let sections = part["sections"].as_array_mut().ok_or(unsupported)?;
                let base = number(&sections[0]["y"])?;
                let height = number(&sections.last().unwrap()["y"])? - base;
                let (width, axis) = if side { ("depth", "z") } else { ("width", "x") };
                let uniform = sections
                    .iter()
                    .all(|s| s[width] == sections[0][width] && s[axis] == sections[0][axis]);
                for s in sections {
                    let w = number(&s[width])?;
                    let center = number(&s[axis])?;
                    let f = (number(&s["y"])? - base) / height;
                    let mut deltas = vec![];
                    for v in &views {
                        if let (Some((tw, tx)), Some((aw, ax))) = (v.target.at(f), v.actual.at(f)) {
                            let sign = if matches!(v.score.camera, Camera::Rear | Camera::PositiveX)
                            {
                                -1.
                            } else {
                                1.
                            };
                            deltas.push((tw - aw, (tx - ax) * sign));
                        }
                    }
                    if uniform {
                        // A straight profile's exact span is known. Avoid feeding raster rounding
                        // back into an already correct dimension.
                        let desired = height * views.iter().map(|v| v.target.aspect).sum::<f64>()
                            / views.len() as f64;
                        s[width] = json!(desired.clamp(w * 0.65, w * 1.5));
                    } else if (self.report.best_step == 0 && (scale - 1.).abs() > 0.02)
                        || deltas.is_empty()
                    {
                        s[width] = json!(w * scale);
                        s[axis] = json!(center * scale);
                    } else {
                        let gain = 0.65 * height / deltas.len() as f64;
                        let dw = gain * deltas.iter().map(|d| d.0).sum::<f64>();
                        let dx = gain * deltas.iter().map(|d| d.1).sum::<f64>();
                        s[width] = json!(w + dw.clamp(-w * 0.35, w * 0.5));
                        s[axis] = json!(center + dx.clamp(-height * 0.1, height * 0.1));
                    }
                }
            }
        }
        if !cylinder.is_empty() {
            part["diameter"] = json!(
                number(&part["diameter"])? * cylinder.iter().sum::<f64>() / cylinder.len() as f64
            );
        }
        serde_json::from_value(recipe).map_err(|_| "Could not revise this profile.")
    }
}
