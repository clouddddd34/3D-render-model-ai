use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use anyhow::{Result, ensure};
use serde::Deserialize;
use tch::{Device, Kind, Tensor};

#[derive(Deserialize)]
struct Entry {
    dtype: String,
    shape: Vec<i64>,
    data_offsets: [u64; 2],
}

pub struct Checkpoint {
    file: File,
    start: u64,
    entries: HashMap<String, Entry>,
}

pub struct Weights(HashMap<String, Tensor>);

impl Checkpoint {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_sized(path, 3822584202)
    }

    pub fn open_sized(path: &Path, expected_bytes: u64) -> Result<Self> {
        let mut file = File::open(path)?;
        ensure!(
            file.metadata()?.len() == expected_bytes,
            "Unexpected checkpoint size at {}",
            path.display()
        );
        let mut size = [0; 8];
        file.read_exact(&mut size)?;
        let size = u64::from_le_bytes(size);
        ensure!(size < 4_000_000, "Invalid SafeTensors header length");
        let mut header = vec![0; size as usize];
        file.read_exact(&mut header)?;
        let mut values: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(&header)?;
        values.remove("__metadata__");
        let entries = serde_json::from_value(serde_json::Value::Object(values))?;
        Ok(Self {
            file,
            start: size + 8,
            entries,
        })
    }

    // Read one stage in file order, without holding the whole checkpoint in system RAM.
    pub fn stage(&mut self, prefix: &str) -> Result<Weights> {
        let mut entries: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(k, v)| Some((k.strip_prefix(prefix)?, v)))
            .collect();
        ensure!(!entries.is_empty(), "Missing stage {prefix}");
        entries.sort_by_key(|(_, e)| e.data_offsets[0]);
        let mut tensors = HashMap::new();
        let mut buffer = Vec::new();
        for (name, entry) in entries {
            let [start, end] = entry.data_offsets;
            ensure!(
                end >= start && end - start <= 100_000_000,
                "Invalid tensor size for {name}"
            );
            let kind = match entry.dtype.as_str() {
                "F16" => Kind::Half,
                "F32" => Kind::Float,
                "I64" => Kind::Int64,
                dtype => anyhow::bail!("Unsupported {dtype} for {name}"),
            };
            let bytes = entry
                .shape
                .iter()
                .try_fold(kind.elt_size_in_bytes(), |n, &d| {
                    n.checked_mul(usize::try_from(d).ok()?)
                });
            ensure!(
                bytes == Some((end - start) as usize),
                "Invalid shape for {name}"
            );
            buffer.resize((end - start) as usize, 0);
            self.file.seek(SeekFrom::Start(self.start + start))?;
            self.file.read_exact(&mut buffer)?;
            let tensor = Tensor::f_from_data_size(&buffer, &entry.shape, kind)?
                .f_to_device(Device::Cuda(0))?
                .to_kind(Kind::Half);
            tensors.insert(name.to_owned(), tensor);
        }
        Ok(Weights(tensors))
    }
}

impl Weights {
    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn conv(&self, input: &Tensor, key: &str, stride: i64, padding: i64) -> Tensor {
        input.conv2d(
            self.get(&format!("{key}.weight")),
            self.0.get(&format!("{key}.bias")),
            [stride; 2],
            [padding; 2],
            [1; 2],
            1,
        )
    }

    pub fn group_norm(&self, input: &Tensor, key: &str, epsilon: f64) -> Tensor {
        input.group_norm(
            32,
            Some(self.get(&format!("{key}.weight"))),
            Some(self.get(&format!("{key}.bias"))),
            epsilon,
            true,
        )
    }

    pub fn get(&self, key: &str) -> &Tensor {
        self.0
            .get(key)
            .unwrap_or_else(|| panic!("Missing tensor {key}"))
    }

    pub fn linear(&self, input: &Tensor, key: &str) -> Tensor {
        input.linear(
            self.get(&format!("{key}.weight")),
            self.0.get(&format!("{key}.bias")),
        )
    }

    pub fn norm(&self, x: &Tensor, key: &str, epsilon: f64) -> Tensor {
        x.layer_norm(
            [*x.size().last().unwrap()],
            Some(self.get(&format!("{key}.weight"))),
            Some(self.get(&format!("{key}.bias"))),
            epsilon,
            false,
        )
    }
}
