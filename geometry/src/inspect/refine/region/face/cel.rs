//! Store Studio's live shading settings separately from the standard GLB material.
use super::*;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cel {
    pub light: f64,
    pub threshold: f64,
    pub softness: f64,
    pub outline: f64,
}

impl Cel {
    fn validate(&self) -> Check<()> {
        if !(-90.0..=90.).contains(&self.light)
            || !(0.05..=0.85).contains(&self.threshold)
            || !(0.01..=0.32).contains(&self.softness)
            || !(0.0..=3.).contains(&self.outline)
        {
            return Err(
                "Use light from -90 to 90 degrees, threshold 0.05–0.85, softness 0.01–0.32 and outline 0–3 pixels.",
            );
        }
        Ok(())
    }

    pub fn apply(&self, bytes: &[u8]) -> Check<Vec<u8>> {
        self.validate()?;
        let src = read(bytes)?;
        let mut doc = src.doc;
        let mesh = &mut doc["meshes"][0];
        if !mesh["extras"]["eyeSpacing"].is_number()
            || !mesh["extras"]["targetNames"]
                .as_array()
                .is_some_and(|v| v.iter().any(|s| s == "jawOpen"))
            || !mesh["primitives"][0]["targets"].is_array()
        {
            return Err("Choose a Skeuos expression rig for cel shading.");
        }
        mesh["extras"]["skeuosCel"] = serde_json::json!(self);
        cleanup::encode(doc, src.bin.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cel_bounds_and_input_type() {
        let base: Cel =
            serde_json::from_str(include_str!("../../../../../examples/cel.json")).unwrap();
        base.validate().unwrap();
        for invalid in [
            Cel {
                light: f64::NAN,
                ..base
            },
            Cel {
                threshold: 0.86,
                ..base
            },
            Cel {
                softness: 0.,
                ..base
            },
            Cel {
                outline: -0.1,
                ..base
            },
        ] {
            assert!(invalid.validate().is_err());
        }
        assert!(base.apply(b"invalid").is_err());
    }
}
