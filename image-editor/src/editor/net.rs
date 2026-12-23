use crate::weights::Weights;
use tch::{Kind, Tensor};

fn residual(w: &Weights, x: &Tensor, key: &str, time: Option<&Tensor>, eps: f64) -> Tensor {
    let norm = w.group_norm(x, &format!("{key}.norm1"), eps).silu();
    let mut h = w.conv(&norm, &format!("{key}.conv1"), 1, 1);
    if let Some(time) = time {
        h += w
            .linear(time, &format!("{key}.time_emb_proj"))
            .unsqueeze(-1)
            .unsqueeze(-1);
    }
    let h = w.group_norm(&h, &format!("{key}.norm2"), eps).silu();
    let skip = format!("{key}.conv_shortcut");
    let residual = if w.contains(&format!("{skip}.weight")) {
        w.conv(x, &skip, 1, 0)
    } else {
        x.shallow_clone()
    };
    residual + w.conv(&h, &format!("{key}.conv2"), 1, 1)
}

fn attend(q: Tensor, k: Tensor, v: Tensor, heads: i64) -> Tensor {
    let shape = |x: Tensor| {
        let [batch, length, width] = <[i64; 3]>::try_from(x.size()).unwrap();
        x.reshape([batch, length, heads, width / heads])
            .transpose(1, 2)
    };
    let (q, k, v) = (shape(q), shape(k), shape(v));
    let pieces: Vec<_> = q
        .split(256, 2)
        .into_iter()
        .map(|part| {
            Tensor::scaled_dot_product_attention(
                &part,
                &k,
                &v,
                None::<&Tensor>,
                0.,
                false,
                None,
                false,
            )
        })
        .collect();
    Tensor::cat(&pieces, 2).transpose(1, 2).flatten(2, 3)
}

fn spatial_attention(w: &Weights, x: &Tensor, text: &Tensor, key: &str) -> Tensor {
    let dims = x.size();
    let norm = w.group_norm(x, &format!("{key}.norm"), 1e-6);
    let mut a = w
        .conv(&norm, &format!("{key}.proj_in"), 1, 0)
        .flatten(2, 3)
        .transpose(1, 2);
    let block = format!("{key}.transformer_blocks.0");
    for (index, context) in [(1, None), (2, Some(text))] {
        let norm = w.norm(&a, &format!("{block}.norm{index}"), 1e-5);
        let context = context.unwrap_or(&norm);
        let p = format!("{block}.attn{index}");
        let attended = attend(
            w.linear(&norm, &format!("{p}.to_q")),
            w.linear(context, &format!("{p}.to_k")),
            w.linear(context, &format!("{p}.to_v")),
            8,
        );
        a += w.linear(&attended, &format!("{p}.to_out.0"));
    }
    let norm = w.norm(&a, &format!("{block}.norm3"), 1e-5);
    let gate = w
        .linear(&norm, &format!("{block}.ff.net.0.proj"))
        .chunk(2, -1);
    a += w.linear(
        &(&gate[0] * gate[1].gelu("none")),
        &format!("{block}.ff.net.2"),
    );
    x + w.conv(
        &a.transpose(1, 2).reshape(dims.as_slice()),
        &format!("{key}.proj_out"),
        1,
        0,
    )
}

fn double_size(x: &Tensor) -> Tensor {
    let dims = x.size();
    x.upsample_nearest2d([dims[2] * 2, dims[3] * 2], None, None)
}

pub fn denoise(w: &Weights, input: &Tensor, text: &Tensor, timestep: f64) -> Tensor {
    let frequency =
        (Tensor::arange(160, (Kind::Float, input.device())) * (-10000f64.ln() / 160.)).exp();
    let angles = frequency * timestep;
    let time = Tensor::cat(&[angles.cos(), angles.sin()], 0)
        .to_kind(Kind::Half)
        .unsqueeze(0);
    let time = w
        .linear(
            &w.linear(&time, "time_embedding.linear_1").silu(),
            "time_embedding.linear_2",
        )
        .silu();
    let res = |x: &Tensor, key: &str| residual(w, x, key, Some(&time), 1e-5);
    let mut h = w.conv(input, "conv_in", 1, 1);
    let mut skips = vec![h.shallow_clone()];
    for block in 0..4 {
        for layer in 0..2 {
            h = res(&h, &format!("down_blocks.{block}.resnets.{layer}"));
            if block < 3 {
                h = spatial_attention(
                    w,
                    &h,
                    text,
                    &format!("down_blocks.{block}.attentions.{layer}"),
                );
            }
            skips.push(h.shallow_clone());
        }
        if block < 3 {
            h = w.conv(
                &h,
                &format!("down_blocks.{block}.downsamplers.0.conv"),
                2,
                1,
            );
            skips.push(h.shallow_clone());
        }
    }
    h = res(&h, "mid_block.resnets.0");
    h = spatial_attention(w, &h, text, "mid_block.attentions.0");
    h = res(&h, "mid_block.resnets.1");
    for block in 0..4 {
        for layer in 0..3 {
            h = res(
                &Tensor::cat(&[h, skips.pop().unwrap()], 1),
                &format!("up_blocks.{block}.resnets.{layer}"),
            );
            if block > 0 {
                h = spatial_attention(
                    w,
                    &h,
                    text,
                    &format!("up_blocks.{block}.attentions.{layer}"),
                );
            }
        }
        if block < 3 {
            h = w.conv(
                &double_size(&h),
                &format!("up_blocks.{block}.upsamplers.0.conv"),
                1,
                1,
            );
        }
    }
    w.conv(
        &w.group_norm(&h, "conv_norm_out", 1e-5).silu(),
        "conv_out",
        1,
        1,
    )
}

fn vae_mid(w: &Weights, x: &Tensor, key: &str) -> Tensor {
    let x = residual(w, x, &format!("{key}.resnets.0"), None, 1e-6);
    let dims = x.size();
    let p = format!("{key}.attentions.0");
    let norm = w
        .group_norm(&x, &format!("{p}.group_norm"), 1e-6)
        .flatten(2, 3)
        .transpose(1, 2);
    let (q, k, v, out) = if w.contains(&format!("{p}.to_q.weight")) {
        ("to_q", "to_k", "to_v", "to_out.0")
    } else {
        ("query", "key", "value", "proj_attn")
    };
    let a = attend(
        w.linear(&norm, &format!("{p}.{q}")),
        w.linear(&norm, &format!("{p}.{k}")),
        w.linear(&norm, &format!("{p}.{v}")),
        1,
    );
    let h = x + w
        .linear(&a, &format!("{p}.{out}"))
        .transpose(1, 2)
        .reshape(dims.as_slice());
    residual(w, &h, &format!("{key}.resnets.1"), None, 1e-6)
}

pub fn encode_image(w: &Weights, input: &Tensor) -> Tensor {
    let mut h = w.conv(input, "encoder.conv_in", 1, 1);
    for block in 0..4 {
        for layer in 0..2 {
            h = residual(
                w,
                &h,
                &format!("encoder.down_blocks.{block}.resnets.{layer}"),
                None,
                1e-6,
            );
        }
        if block < 3 {
            h = w.conv(
                &h.constant_pad_nd([0, 1, 0, 1]),
                &format!("encoder.down_blocks.{block}.downsamplers.0.conv"),
                2,
                0,
            );
        }
    }
    h = vae_mid(w, &h, "encoder.mid_block");
    h = w.conv(
        &w.group_norm(&h, "encoder.conv_norm_out", 1e-6).silu(),
        "encoder.conv_out",
        1,
        1,
    );
    // The image condition uses the posterior mean without the VAE scaling factor.
    w.conv(&h, "quant_conv", 1, 0).narrow(1, 0, 4)
}

pub fn decode_image(w: &Weights, latent: &Tensor) -> Tensor {
    let mut h = w.conv(latent, "post_quant_conv", 1, 0);
    h = w.conv(&h, "decoder.conv_in", 1, 1);
    h = vae_mid(w, &h, "decoder.mid_block");
    for block in 0..4 {
        for layer in 0..3 {
            h = residual(
                w,
                &h,
                &format!("decoder.up_blocks.{block}.resnets.{layer}"),
                None,
                1e-6,
            );
        }
        if block < 3 {
            h = w.conv(
                &double_size(&h),
                &format!("decoder.up_blocks.{block}.upsamplers.0.conv"),
                1,
                1,
            );
        }
    }
    w.conv(
        &w.group_norm(&h, "decoder.conv_norm_out", 1e-6).silu(),
        "decoder.conv_out",
        1,
        1,
    )
}
