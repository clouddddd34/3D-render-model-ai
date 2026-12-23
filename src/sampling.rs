//! Nested occupancy grids. The GPU only sees a bounded batch of query points.
use anyhow::{Result, ensure};

pub const BATCH: usize = 97 * 97;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Quality {
    #[default]
    Standard,
    High,
    Ultra,
}

impl Quality {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "standard" => Ok(Self::Standard),
            "high" => Ok(Self::High),
            "ultra" => Ok(Self::Ultra),
            _ => anyhow::bail!("Choose standard, high or ultra quality"),
        }
    }

    pub fn side(self) -> usize {
        match self {
            Self::Standard => 97,
            Self::High => 193,
            Self::Ultra => 257,
        }
    }
}

// Mark all eight corners of sign-changing cells. Evaluating each marked
// vertex's neighborhood also covers one coarse cell beyond the crossing.
// This keeps the smoothing and normal stencils away from estimated samples.
fn surface_band(grid: &[f32], n: usize) -> Vec<bool> {
    let plane = n * n;
    let corners = [0, 1, n, n + 1, plane, plane + 1, plane + n, plane + n + 1];
    let mut band = vec![false; grid.len()];
    for z in 0..n - 1 {
        for y in 0..n - 1 {
            let start = (z * n + y) * n;
            for i in start..start + n - 1 {
                let sign = grid[i].is_sign_negative();
                if corners
                    .iter()
                    .any(|&k| grid[i + k].is_sign_negative() != sign || grid[i + k] == 0.)
                {
                    for k in corners {
                        band[i + k] = true;
                    }
                }
            }
        }
    }
    band
}

// Insert midpoints along each axis. Same-sign cells outside the band
// remain same-sign, with no discontinuity from a constant fill value.
fn refine(coarse: &[f32], n: usize) -> (Vec<f32>, Vec<usize>) {
    let side = 2 * n - 1;
    let band = surface_band(coarse, n);
    let mut field = vec![0.; side.pow(3)];
    let mut queries = Vec::new();
    for z in 0..side {
        for y in 0..side {
            for x in 0..side {
                let index = (z * side + y) * side + x;
                let c = (z / 2 * n + y / 2) * n + x / 2;
                if (x | y | z) & 1 == 0 {
                    field[index] = coarse[c];
                    continue;
                }
                let dx = x % 2;
                let dy = (y % 2) * n;
                let dz = (z % 2) * n * n;
                let corners = [
                    c,
                    c + dx,
                    c + dy,
                    c + dy + dx,
                    c + dz,
                    c + dz + dx,
                    c + dz + dy,
                    c + dz + dy + dx,
                ];
                if corners.iter().any(|&i| band[i]) {
                    queries.push(index);
                } else {
                    field[index] = corners.iter().map(|&i| coarse[i]).sum::<f32>() * 0.125;
                }
            }
        }
    }
    (field, queries)
}

pub fn sample(
    quality: Quality,
    mut query: impl FnMut(&[f32]) -> Result<Vec<f32>>,
) -> Result<Vec<f32>> {
    let side = quality.side();
    let n = if quality == Quality::Standard {
        side
    } else {
        side.div_ceil(2)
    };
    let mut coords = Vec::with_capacity(BATCH * 3);
    let mut evaluate = |size: usize, indices: &[usize]| -> Result<Vec<f32>> {
        coords.clear();
        for &i in indices {
            coords.extend(
                [i % size, i / size % size, i / (size * size)]
                    .map(|v| (v as f32 / (size - 1) as f32 - 0.5) * 2.02),
            );
        }
        let values = query(&coords)?;
        ensure!(
            values.len() == indices.len() && values.iter().all(|x| x.is_finite()),
            "Invalid occupancy values"
        );
        Ok(values)
    };
    let mut coarse = Vec::with_capacity(n.pow(3));
    let mut batch = Vec::with_capacity(BATCH);
    for start in (0..n.pow(3)).step_by(BATCH) {
        if start % (BATCH * 16) == 0 {
            println!(
                "Evaluating surface slice {}/{}",
                start / (n * n),
                if n == side { n } else { 2 * n }
            );
        }
        batch.clear();
        batch.extend(start..(start + BATCH).min(n.pow(3)));
        coarse.extend(evaluate(n, &batch)?);
    }
    if n == side {
        return Ok(coarse);
    }
    let (mut field, indices) = refine(&coarse, n);
    ensure!(
        !indices.is_empty(),
        "No surface in the first pass. Try another seed or reference."
    );
    println!(
        "Adaptive grid: {n} -> {side}, {} of {} samples evaluated",
        coarse.len() + indices.len(),
        field.len()
    );
    for (i, chunk) in indices.chunks(BATCH).enumerate() {
        if i % 8 == 0 {
            println!("Refining surface {}/{}", i * BATCH, indices.len());
        }
        for (&index, value) in chunk.iter().zip(evaluate(side, chunk)?) {
            field[index] = value;
        }
    }
    Ok(field)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_grid_preserves_nodes_and_matches_dense_surface() {
        let n = 17usize;
        let sphere = |x: f32, y: f32, z: f32| {
            ((x - 8.).powi(2) + (y - 8.).powi(2) + (z - 8.).powi(2)).sqrt() - 4.3
        };
        let grid: Vec<_> = (0..n.pow(3))
            .map(|i| sphere((i % n) as f32, (i / n % n) as f32, (i / n / n) as f32))
            .collect();
        let (mut field, queries) = refine(&grid, n);
        let s = 2 * n - 1;
        let dense = |i: usize| {
            sphere(
                (i % s) as f32 / 2.,
                (i / s % s) as f32 / 2.,
                (i / s / s) as f32 / 2.,
            )
        };
        assert!(queries.len() + grid.len() < field.len() / 2);
        for i in queries {
            field[i] = dense(i);
        }
        for (i, &value) in field.iter().enumerate() {
            assert_eq!(value.is_sign_negative(), dense(i).is_sign_negative());
            if dense(i).abs() < 1. || ((i % s) | (i / s % s) | (i / s / s)) & 1 == 0 {
                assert_eq!(value, dense(i));
            }
        }
    }
    #[test]
    fn no_surface_or_bad_predictions_fail_cleanly() {
        assert!(sample(Quality::Standard, |_| Ok(vec![])).is_err());
        assert!(sample(Quality::Standard, |p| Ok(vec![f32::NAN; p.len() / 3])).is_err());
        let (fine, indices) = refine(&[1.; 27], 3);
        assert!(indices.is_empty() && fine == vec![1.; 125]);
    }
}
