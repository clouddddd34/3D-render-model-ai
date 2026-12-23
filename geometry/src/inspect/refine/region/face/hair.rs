//! A fitted scalp and tapered, solid locks for a saved Skeuos expression rig.
//! Work in eye spacings around a level head looking along +Z.
use super::*;
use serde_json::json;
use std::f64::consts::{FRAC_PI_2, TAU};
mod pack;
#[cfg(test)]
mod tests {
    use super::*;

    fn preset() -> Hair {
        serde_json::from_str(include_str!("../../../../../examples/hair.json")).unwrap()
    }

    #[test]
    fn hair_settings_are_bounded() {
        let mut style = preset();
        style.validate().unwrap();
        style.bangs[6] = 1.01;
        assert!(style.validate().is_err());
        for value in [f64::NAN, -1.2, 1.2] {
            assert!(
                Hair {
                    sweep: value,
                    ..preset()
                }
                .validate()
                .is_err()
            );
        }
        let mut invalid = json!(preset());
        invalid["bangs"] = json!([0.; 3].to_vec());
        assert!(serde_json::from_value::<Hair>(invalid).is_err());
        assert!(Scalp::fit(&[], &json!({"eyeSpacing":1,"faceCenter":[0,0,0]}), preset()).is_err());
    }

    #[test]
    fn closed_locks_at_both_limits() {
        let scalp = Scalp {
            origin: [0.; 3],
            spacing: 0.112,
            width: 1.51,
            height: 1.63,
            depth: 1.36,
        };
        for t in [0., 1.] {
            let style = Hair {
                length: t,
                sweep: 2. * t - 1.,
                volume: t,
                flare: t,
                bangs: [t; 7],
                ..preset()
            };
            let hair = style.build(&scalp);
            let qa = crate::topology::analyze(&hair.points, &hair.faces);
            assert_eq!(
                (qa.degenerate, qa.winding, qa.non_manifold, qa.boundary),
                (0, 0, 0, 0)
            );
            assert_eq!(qa.components, 50);
            let mut volume = vec![0.; qa.components];
            // Accumulate signed volumes by connected component.
            let mut parts = HashMap::new();
            for (&tri, &label) in hair.faces.iter().zip(&qa.labels) {
                let next = parts.len();
                let index = *parts.entry(label).or_insert(next);
                let [a, b, c] = tri.map(|id| hair.points[id as usize].map(f64::from));
                volume[index] += dot(a, cross(b, c));
            }
            assert!(volume.iter().all(|&v| v > 0.));
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hair {
    color: [u8; 3],
    highlight: [u8; 3],
    shine: f64,
    volume: f64,
    length: f64,
    sweep: f64,
    flare: f64,
    // Seven independently editable tip lengths, in front-view order.
    bangs: [f64; 7],
}

const ROWS: u32 = 320;
const FIT: &str = "Hair needs a level, upright expression rig with a visible crown.";
const RIG: &str = "Choose a saved Skeuos expression rig for hair editing.";
const SIDES: usize = 12;
const STEPS: usize = 26;
type Tri = [u32; 3];

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn smooth(t: f64) -> f64 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
fn unit(v: V) -> V {
    let d = len(v).max(1e-14);
    v.map(|x| x / d)
}
fn offset(p: V, d: V, scale: f64) -> V {
    std::array::from_fn(|i| p[i] + scale * d[i])
}

struct Scalp {
    origin: V,
    spacing: f64,
    width: f64,
    depth: f64,
    height: f64,
}

impl Scalp {
    fn fit(points: &[[f32; 3]], extra: &serde_json::Value, style: Hair) -> Check<Self> {
        let mut origin: V = serde_json::from_value(extra["faceCenter"].clone()).map_err(|_| RIG)?;
        let s = extra["eyeSpacing"].as_f64().ok_or(RIG)?;
        if !(1e-6..=1e4).contains(&s) {
            return Err(FIT);
        }
        origin[1] += 0.35 * s;
        let (mut top, mut back, mut front, mut width) = (0_f64, 0_f64, 0_f64, 0_f64);
        for point in points {
            let [x, y, z] = sub(point.map(f64::from), origin).map(|n| n / s);
            if x.abs() < 1.65 && z.abs() < 4.6 {
                top = top.max(y);
            }
            if (-0.10..0.94).contains(&y) && x.abs() < 2.1 && (-4.6..0.65).contains(&z) {
                width = width.max(x.abs());
                back = back.min(z);
                front = front.max(z);
            }
        }
        if !(0.95..=3.1).contains(&top) || width < 0.9 || back > -1.1 {
            return Err(FIT);
        }
        let padding = 0.045 + 0.115 * style.volume;
        origin[2] += s * (back + front) * 0.5;
        origin[1] += 0.095 * s;
        Ok(Self {
            origin,
            spacing: s,
            width: width + padding,
            height: top - 0.095 + padding,
            depth: (front - back) * 0.5 + padding,
        })
    }
    // Continue down from the equator; don't draw long locks back into the jaw.
    fn point(&self, a: f64, theta: f64) -> V {
        let r = theta.min(FRAC_PI_2).sin();
        [
            self.width * r * a.sin(),
            self.height * (theta.min(FRAC_PI_2).cos() - (theta - FRAC_PI_2).max(0.)),
            self.depth * r * a.cos(),
        ]
    }
    fn angle(&self, y: f64) -> f64 {
        let h = (y - 0.095) / self.height;
        if h > 0. {
            h.min(1.).acos()
        } else {
            FRAC_PI_2 - h
        }
    }
    fn world(&self, p: V) -> [f32; 3] {
        offset(self.origin, p, self.spacing).map(|v| v as f32)
    }
}

#[derive(Default)]
struct Strands {
    points: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    faces: Vec<Tri>,
    parts: usize,
}

impl Strands {
    fn vertex(&mut self, scalp: &Scalp, p: V, chart: usize, u: f64, t: f64) -> u32 {
        let i = self.points.len();
        self.points.push(scalp.world(p));
        // Pixel coordinates on eight padded strips.
        self.uv.push([
            (chart as f64 * 64. + 32. + 27. * u) as f32,
            (12. + 296. * t) as f32,
        ]);
        i as u32
    }

    // Rings share indexed vertices. Each end terminates at a single pole.
    fn seal(&mut self, root: u32, tip: u32, sides: u32, reverse: bool) {
        self.parts += 1;
        for start in (root + 1..tip).step_by(sides as usize) {
            for j in 0..sides {
                let a = start + j;
                let b = start + (j + 1) % sides;
                let mut add =
                    |[u, v, w]: Tri| self.faces.push(if reverse { [u, w, v] } else { [u, v, w] });
                if start == root + 1 {
                    add([root, b, a]);
                }
                if start + sides == tip {
                    add([a, b, tip]);
                } else {
                    add([a, b, b + sides]);
                    add([a, b + sides, a + sides]);
                }
            }
        }
    }

    fn cap(&mut self, scalp: &Scalp, length: f64) {
        let root = self.vertex(scalp, [0., scalp.height, 0.], 7, 0., 0.);
        for i in 1..=20 {
            let t = i as f64 / 20.;
            for j in 0..80 {
                let a = TAU * j as f64 / 80.;
                let back = smooth((0.84 - a.cos()) / 1.28);
                let hairline = mix(0.80, -0.71 - 0.81 * length, back) + 0.07 * (a * 13.).cos();
                let mut p = scalp.point(a, t * scalp.angle(hairline));
                let tuck = 1. - back * 0.22 * t.powi(7);
                p[0] *= tuck;
                p[2] *= tuck;
                self.vertex(scalp, p, 7, 0., t);
            }
        }
        let tip = self.vertex(scalp, [0., -0.10, 0.], 7, 0., 1.);
        self.seal(root, tip, 80, true);
    }

    // Flattened elliptical cross sections follow a curved guide on the
    // scalp. The broad axis twists around the guide toward the tapered tip.
    fn lock(
        &mut self,
        scalp: &Scalp,
        chart: usize,
        width: f64,
        twist: f64,
        path: impl Fn(f64) -> (V, V),
    ) {
        let root = self.vertex(scalp, path(0.).0, chart, 0., 0.);
        for i in 1..STEPS {
            let t = i as f64 / STEPS as f64;
            let (p, across) = path(t);
            let tangent = unit(sub(path(t + 0.001).0, path(t - 0.001).0));
            let facing = unit(cross(tangent, across));
            let side = unit(cross(facing, tangent));
            let (s, c) = (twist * t * t).sin_cos();
            let broad = offset(side.map(|x| x * c), facing, s);
            let out = unit(cross(tangent, broad));
            let taper = (1. - t.powf(4.1)).powf(0.84) * (0.15 + 0.85 * smooth(t / 0.43));
            for j in 0..SIDES {
                let (v, u) = (TAU * j as f64 / SIDES as f64).sin_cos();
                let q = offset(
                    offset(p, broad, width * u * taper),
                    out,
                    width * 0.33 * v * taper.sqrt(),
                );
                self.vertex(scalp, q, chart, u, t);
            }
        }
        let tip = self.vertex(scalp, path(1.).0, chart, 0., 1.);
        self.seal(root, tip, SIDES as u32, false);
    }
}

impl Hair {
    fn validate(&self) -> Check<()> {
        if !(-1.0..=1.).contains(&self.sweep)
            || self
                .bangs
                .iter()
                .copied()
                .chain([self.shine, self.length, self.volume, self.flare])
                .any(|v| !(0.0..=1.).contains(&v))
        {
            return Err(
                "Use seven bang lengths and hair settings from 0 to 1, with sweep from -1 to 1.",
            );
        }
        Ok(())
    }

    fn build(self, scalp: &Scalp) -> Strands {
        let mut strands = Strands::default();
        strands.cap(scalp, self.length);
        // Two staggered layers cover the back and temples. The shorter
        // layer kicks outward and the longer layer curls toward the neck.
        for layer in 0..2 {
            let count = if layer == 0 { 17 } else { 14 };
            for i in 0..count {
                let k = i as f64;
                let outer = layer == 1;
                let seed = k * 7.13 + layer as f64 * 3.2;
                let a = mix(0.78, TAU - 0.78, (k + 0.5) / count as f64);
                let bottom =
                    -0.42 - 1.36 * self.length + 0.20 * seed.sin() + if outer { 0.58 } else { 0. };
                let end = scalp.angle(bottom);
                let start = 0.045 + 0.095 * (seed.cos() + 1.);
                let width = scalp.width * (if outer { 0.25 } else { 0.235 });
                strands.lock(scalp, (i + layer * 3) % 7, width, 0.48 * seed.sin(), |t| {
                    let angle = a
                        + 0.27 * (1. - t) * self.sweep
                        + 0.17 * (5.3 * t + seed).sin() * t
                        + seed.cos() * self.flare * 0.41 * t.powi(5);
                    let theta = mix(start, end, t);
                    let mut p = scalp.point(angle, theta);
                    let radial = [angle.sin(), 0., angle.cos()];
                    let lift = if outer { 0.126 } else { 0.018 };
                    let curl = if outer {
                        self.flare * (0.46 + 0.34 * seed.sin())
                    } else {
                        -0.34 + self.flare * 0.43 * seed.cos()
                    };
                    p = offset(p, radial, lift * smooth(t * 2.) + curl * t.powi(6));
                    p[1] += lift * (1. - t);
                    (p, [angle.cos(), 0., -angle.sin()])
                });
            }
        }
        // Longer pieces frame the cheeks, outside the marked eye corners.
        for sign in [-1., 1.] {
            for i in 0..2 {
                let outer = i == 1;
                let a = if outer { 0.97 } else { 0.77 };
                let end = scalp
                    .angle(-0.25 - self.length * if outer { 1.52 } else { 1.08 } + sign * 0.045);
                strands.lock(
                    scalp,
                    if outer { 2 } else { 4 },
                    scalp.width * 0.145,
                    sign * 0.38,
                    |t| {
                        let theta = mix(0.1, end, t);
                        // Sweep the inner locks away from the brow at eye
                        // level, independent of the chosen length below it.
                        let clearance = if outer {
                            0.
                        } else {
                            0.12 * (-((theta - FRAC_PI_2) / 0.36).powi(2)).exp()
                        };
                        let angle =
                            sign * (a + 0.09 * (6.1 * t).sin() - 0.26 * t.powi(5) + clearance);
                        let mut p = scalp.point(angle, theta);
                        let lift = if outer { 0.23 } else { 0.115 };
                        p = offset(
                            p,
                            [angle.sin(), 0., angle.cos()],
                            lift * smooth(2.7 * t) + self.flare * 0.43 * t.powi(7),
                        );
                        p[1] += lift * 0.63 * (1. - t);
                        p[2] += 0.24 * t.powi(4);
                        (p, [angle.cos(), 0., -angle.sin()])
                    },
                );
            }
        }
        for (i, length) in self.bangs.into_iter().enumerate() {
            let k = i as f64 - 3.;
            let tip = k * 0.229;
            let y = 0.54 - 0.46 * length - 0.19 * smooth(k.abs() - 2.);
            let end = scalp.angle(y);
            let seed = k * 1.79;
            strands.lock(
                scalp,
                i,
                scalp.width * (0.171 + 0.029 * seed.cos()),
                0.42 * seed.sin(),
                |t| {
                    let arch = (std::f64::consts::PI * t).sin();
                    let a = tip + (0.41 * self.sweep + 0.122 * seed.sin()) * arch
                        - 0.105 * self.sweep * t.powi(4)
                        + 0.075 * seed.cos() * t.powi(5);
                    let theta = mix(0.04 + 0.035 * (k + 3.), end, t);
                    let mut p = scalp.point(a, theta);
                    let lift = 0.064 + 0.088 * arch + 0.043 * seed.cos();
                    p = offset(
                        p,
                        [a.sin() * theta.sin(), theta.cos(), a.cos() * theta.sin()],
                        lift,
                    );
                    p[0] -= 0.53 * self.sweep * (1. - t).powi(2);
                    p[2] += 0.075 * t.powi(5);
                    (p, [a.cos(), 0., -a.sin()])
                },
            );
        }
        // Fine flyaways have their own arc and tips. Their roots start
        // inside the crown, and their ends turn out from the side locks.
        for sign in [-1., 1.] {
            for j in 0..3 {
                let k = j as f64;
                strands.lock(scalp, j, 0.058 + k * 0.015, sign * 0.55, |t| {
                    let a = sign * (0.55 + 0.33 * k + 0.18 * (4.5 * t + k).sin());
                    let theta = mix(0.16, scalp.angle(0.25 - 0.49 * k), t);
                    let mut p = scalp.point(a, theta);
                    let lift = -0.09 + 0.33 * smooth(t * 2.) + self.flare * 0.83 * t.powi(7);
                    p = offset(
                        p,
                        [a.sin() * theta.sin(), theta.cos(), a.cos() * theta.sin()],
                        lift,
                    );
                    p[1] += self.flare * 0.46 * t.powi(10);
                    (p, [a.cos(), 0., -a.sin()])
                });
            }
        }
        strands.lock(scalp, 1, 0.045, -0.7, |t| {
            let x = 0.48 * t - 0.91 * t * t + 0.65 * self.sweep * (t - 0.5);
            (
                [
                    x,
                    scalp.height - 0.045 + 1.64 * t * (1. - 0.88 * t),
                    0.09 + 0.38 * t,
                ],
                [1., 0., 0.],
            )
        });
        strands
    }
}
