use crate::weights::Weights;
use anyhow::{Context, Result, ensure};
use std::{collections::HashMap, fs, path::Path};
use tch::{Device, Kind, Tensor};

pub struct Tokenizer {
    vocab: HashMap<String, i64>,
    ranks: HashMap<(String, String), usize>,
    bytes: [char; 256],
}

impl Tokenizer {
    pub fn open(path: &Path) -> Result<Self> {
        let vocab = serde_json::from_reader(fs::File::open(path.join("vocab.json"))?)?;
        let merges = fs::read_to_string(path.join("merges.txt"))?;
        let ranks = merges
            .lines()
            .skip(1)
            .filter_map(|line| {
                let (a, b) = line.split_once(' ')?;
                Some((a.to_owned(), b.to_owned()))
            })
            .enumerate()
            .map(|(rank, pair)| (pair, rank))
            .collect();
        let mut extra = 256;
        let bytes = std::array::from_fn(|i| {
            let code = match i {
                33..=126 | 161..=172 | 174..=255 => i as u32,
                _ => {
                    let code = extra;
                    extra += 1;
                    code
                }
            };
            char::from_u32(code).unwrap()
        });
        Ok(Self {
            vocab,
            ranks,
            bytes,
        })
    }

    fn word(&self, text: &str, output: &mut Vec<i64>) -> Result<()> {
        let mut symbols: Vec<_> = text
            .bytes()
            .map(|b| self.bytes[b as usize].to_string())
            .collect();
        if let Some(last) = symbols.last_mut() {
            last.push_str("</w>");
        }
        while let Some(index) = symbols
            .windows(2)
            .enumerate()
            .filter_map(|(i, pair)| {
                self.ranks
                    .get(&(pair[0].clone(), pair[1].clone()))
                    .map(|rank| (rank, i))
            })
            .min()
            .map(|(_, i)| i)
        {
            let a = symbols[index].clone();
            let b = symbols[index + 1].clone();
            let mut i = 0;
            while i + 1 < symbols.len() {
                if symbols[i] == a && symbols[i + 1] == b {
                    let tail = symbols.remove(i + 1);
                    symbols[i].push_str(&tail);
                }
                i += 1;
            }
        }
        for symbol in symbols {
            output.push(*self.vocab.get(&symbol).context("Unknown CLIP token")?);
        }
        Ok(())
    }

    pub fn encode(&self, prompt: &str) -> Result<Vec<i64>> {
        let text = prompt.to_lowercase();
        let mut rest = text.as_str();
        let mut tokens = vec![49406];
        while let Some(c) = rest.chars().next() {
            let len = if c.is_whitespace() {
                rest = &rest[c.len_utf8()..];
                continue;
            } else if let Some(suffix) = ["'re", "'ve", "'ll", "'s", "'t", "'m", "'d"]
                .iter()
                .find(|suffix| rest.starts_with(**suffix))
            {
                suffix.len()
            } else if c.is_numeric() {
                c.len_utf8()
            } else {
                let letters = c.is_alphabetic();
                rest.char_indices()
                    .skip(1)
                    .find(|(_, next)| {
                        next.is_whitespace() || next.is_numeric() || next.is_alphabetic() != letters
                    })
                    .map_or(rest.len(), |(offset, _)| offset)
            };
            self.word(&rest[..len], &mut tokens)?;
            ensure!(
                tokens.len() < 77,
                "Instruction is too long. Use one or two short sentences."
            );
            rest = &rest[len..];
        }
        tokens.resize(77, 49407);
        Ok(tokens)
    }
}

pub fn encode_text(w: &Weights, tokens: &[i64]) -> Tensor {
    let device = Device::Cuda(0);
    let indices = Tensor::from_slice(tokens).to_device(device);
    let mut x = (w
        .get("embeddings.token_embedding.weight")
        .index_select(0, &indices)
        + w.get("embeddings.position_embedding.weight"))
    .unsqueeze(0);
    let heads = |tensor: Tensor| tensor.view([1, 77, 12, 64]).transpose(1, 2);
    for layer in 0..12 {
        let key = format!("encoder.layers.{layer}");
        let a = w.norm(&x, &format!("{key}.layer_norm1"), 1e-5);
        let q = heads(w.linear(&a, &format!("{key}.self_attn.q_proj")));
        let k = heads(w.linear(&a, &format!("{key}.self_attn.k_proj")));
        let v = heads(w.linear(&a, &format!("{key}.self_attn.v_proj")));
        let attention = Tensor::scaled_dot_product_attention(
            &q,
            &k,
            &v,
            None::<&Tensor>,
            0.,
            true,
            None,
            false,
        )
        .transpose(1, 2)
        .reshape([1, 77, 768]);
        x += w.linear(&attention, &format!("{key}.self_attn.out_proj"));
        let a = w.norm(&x, &format!("{key}.layer_norm2"), 1e-5);
        let a = w.linear(&a, &format!("{key}.mlp.fc1"));
        x += w.linear(&(&a * (&a * 1.702).sigmoid()), &format!("{key}.mlp.fc2"));
    }
    w.norm(&x, "final_layer_norm", 1e-5).to_kind(Kind::Half)
}
