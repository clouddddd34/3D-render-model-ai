//! Rust adaptation of Tencent Hunyuan3D-2 Mini Turbo with staged, chunked inference.
//! See NOTICE.txt and HUNYUAN-LICENSE.txt.
use crate::weights::{Checkpoint, Weights};
use anyhow::Result;
use tch::{Device, Kind, Tensor};

fn heads(x: Tensor) -> Tensor {
    x.view([1, x.size()[1], -1, 64]).transpose(1, 2)
}

// Bound attention scratch space even when LibTorch falls back to its math kernel.
fn attention(q: &Tensor, k: &Tensor, v: &Tensor) -> Tensor {
    let parts: Vec<_> = q
        .split(256, 2)
        .into_iter()
        .map(|part| {
            Tensor::scaled_dot_product_attention(
                &part,
                k,
                v,
                None::<&Tensor>,
                0.,
                false,
                None,
                false,
            )
        })
        .collect();
    Tensor::cat(&parts, 2).transpose(1, 2).flatten(2, -1)
}

fn encode(w: Weights, pixels: &[u8]) -> Tensor {
    let device = Device::Cuda(0);
    let rgb = Tensor::from_slice(pixels)
        .view([1, 1022, 1022, 3])
        .to_device(device)
        .to_kind(Kind::Float)
        / 255.;
    let mean = Tensor::from_slice(&[0.485f32, 0.456, 0.406]).to_device(device);
    let std = Tensor::from_slice(&[0.229f32, 0.224, 0.225]).to_device(device);
    let image = ((rgb - mean) / std)
        .permute([0, 3, 1, 2])
        .to_kind(Kind::Half);
    let patches = image
        .conv2d(
            w.get("embeddings.patch_embeddings.projection.weight"),
            Some(w.get("embeddings.patch_embeddings.projection.bias")),
            [14, 14],
            [0, 0],
            [1, 1],
            1,
        )
        .flatten(2, 3)
        .transpose(1, 2);
    let pos = w.get("embeddings.position_embeddings");
    let grid = pos
        .narrow(1, 1, 1369)
        .transpose(1, 2)
        .reshape([1, 1536, 37, 37])
        .to_kind(Kind::Float)
        .upsample_bicubic2d([73, 73], false, None, None)
        .to_kind(Kind::Half)
        .flatten(2, 3)
        .transpose(1, 2);
    let mut x = Tensor::cat(
        &[
            w.get("embeddings.cls_token") + pos.narrow(1, 0, 1),
            patches + grid,
        ],
        1,
    );
    for i in 0..40 {
        let key = format!("encoder.layer.{i}");
        let norm = w.norm(&x, &format!("{key}.norm1"), 1e-6);
        let project = |name| heads(w.linear(&norm, &format!("{key}.attention.attention.{name}")));
        let out = attention(&project("query"), &project("key"), &project("value"));
        x += w.linear(&out, &format!("{key}.attention.output.dense"))
            * w.get(&format!("{key}.layer_scale1.lambda1"));
        let norm = w.norm(&x, &format!("{key}.norm2"), 1e-6);
        let parts = w
            .linear(&norm, &format!("{key}.mlp.weights_in"))
            .chunk(2, -1);
        x += w.linear(
            &(parts[0].silu() * &parts[1]),
            &format!("{key}.mlp.weights_out"),
        ) * w.get(&format!("{key}.layer_scale2.lambda1"));
    }
    w.norm(&x, "layernorm", 1e-6)
}

fn embedding(w: &Weights, key: &str, t: f64) -> Tensor {
    let freq = (Tensor::arange(128, (Kind::Float, Device::Cuda(0))) * (-1000f64.ln() / 128.)).exp();
    let angles = freq * (1000. * t);
    let enc = Tensor::cat(&[angles.cos(), angles.sin()], 0)
        .to_kind(Kind::Half)
        .view([1, 256]);
    let hidden = w.linear(&enc, &format!("{key}.in_layer")).silu();
    w.linear(&hidden, &format!("{key}.out_layer"))
}

fn modulate(x: &Tensor, m: &[Tensor]) -> Tensor {
    x.layer_norm([1024], None::<&Tensor>, None::<&Tensor>, 1e-6, false) * (&m[1] + 1.) + &m[0]
}

fn normalize_qkv(w: &Weights, key: &str, packed: Tensor) -> [Tensor; 3] {
    let mut qkv = packed.chunk(3, -1);
    let v = heads(qkv.pop().unwrap());
    let normalize = |x: Tensor, name: &str| {
        let x = heads(x).to_kind(Kind::Float);
        let scale = (x.square().mean_dim(-1, true, Kind::Float) + 1e-6).rsqrt();
        (x * scale).to_kind(Kind::Half) * w.get(&format!("{key}.norm.{name}_norm.scale"))
    };
    let k = normalize(qkv.pop().unwrap(), "key");
    let q = normalize(qkv.pop().unwrap(), "query");
    [q, k, v]
}

fn predict(w: &Weights, latent: &Tensor, context: &Tensor, t: f64) -> Tensor {
    let mut img = w.linear(latent, "latent_in");
    let mut txt = w.linear(context, "cond_in");
    let vec = (embedding(w, "time_in", t) + embedding(w, "guidance_in", 5.)).silu();
    for i in 0..8 {
        let key = format!("double_blocks.{i}");
        let stream = |x: &Tensor, name: &str| {
            let m = w
                .linear(&vec, &format!("{key}.{name}_mod.lin"))
                .chunk(6, -1);
            let prefix = format!("{key}.{name}_attn");
            let qkv = w.linear(&modulate(x, &m), &format!("{prefix}.qkv"));
            (m, normalize_qkv(w, &prefix, qkv))
        };
        let (tm, tq) = stream(&txt, "txt");
        let (im, iq) = stream(&img, "img");
        let join = |j: usize| Tensor::cat(&[&tq[j], &iq[j]], 2);
        let out = attention(&join(0), &join(1), &join(2));
        let update = |x: &Tensor, m: &[Tensor], name: &str, start| {
            let attn = out.narrow(1, start, x.size()[1]);
            let y = x + &m[2] * w.linear(&attn, &format!("{key}.{name}_attn.proj"));
            let hidden = w
                .linear(&modulate(&y, &m[3..]), &format!("{key}.{name}_mlp.0"))
                .gelu("tanh");
            y + &m[5] * w.linear(&hidden, &format!("{key}.{name}_mlp.2"))
        };
        img = update(&img, &im, "img", txt.size()[1]);
        txt = update(&txt, &tm, "txt", 0);
    }
    let mut x = Tensor::cat(&[txt, img], 1);
    for i in 0..16 {
        let key = format!("single_blocks.{i}");
        let m = w
            .linear(&vec, &format!("{key}.modulation.lin"))
            .chunk(3, -1);
        let projected = w.linear(&modulate(&x, &m), &format!("{key}.linear1"));
        let [q, k, v] = normalize_qkv(w, &key, projected.narrow(-1, 0, 3072));
        let mlp = projected.narrow(-1, 3072, 4096).gelu("tanh");
        let result = Tensor::cat(&[attention(&q, &k, &v), mlp], 2);
        x += &m[2] * w.linear(&result, &format!("{key}.linear2"));
    }
    let m = w
        .linear(&vec, "final_layer.adaLN_modulation.1")
        .chunk(2, -1);
    w.linear(
        &modulate(&x.narrow(1, context.size()[1], 3072), &m),
        "final_layer.linear",
    )
}

fn diffuse(w: Weights, context: Tensor) -> Tensor {
    tch::manual_seed(42);
    let mut x = Tensor::randn([1, 3072, 64], (Kind::Half, Device::Cuda(0)));
    let sigma = |step: i32| match step {
        0 => 0.,
        5 => 1.,
        _ => (200 * step - 1) as f64 / 999.,
    };
    for i in 0..5 {
        println!("Generating shape {}/5", i + 1);
        x += predict(&w, &x, &context, sigma(i)) * (sigma(i + 1) - sigma(i));
    }
    x / 1.0188137142395404
}

fn residual_mlp(w: &Weights, key: &str, x: Tensor, norm: &str) -> Tensor {
    let normalized = w.norm(&x, &format!("{key}.{norm}"), 1e-6);
    let hidden = w
        .linear(&normalized, &format!("{key}.mlp.c_fc"))
        .gelu("none");
    x + w.linear(&hidden, &format!("{key}.mlp.c_proj"))
}

fn decode(w: Weights, latent: Tensor, side: usize) -> Result<Vec<f32>> {
    let mut x = w.linear(&latent, "post_kl");
    for i in 0..16 {
        let key = format!("transformer.resblocks.{i}");
        let norm = w.norm(&x, &format!("{key}.ln_1"), 1e-6);
        // This decoder packs q/k/v inside each head, unlike the denoiser.
        let qkv = w
            .linear(&norm, &format!("{key}.attn.c_qkv"))
            .view([1, 3072, 16, 192])
            .chunk(3, -1);
        let q = w.norm(&qkv[0], &format!("{key}.attn.attention.q_norm"), 1e-6);
        let k = w.norm(&qkv[1], &format!("{key}.attn.attention.k_norm"), 1e-6);
        let attn = attention(
            &q.transpose(1, 2),
            &k.transpose(1, 2),
            &qkv[2].transpose(1, 2),
        );
        x += w.linear(&attn, &format!("{key}.attn.c_proj"));
        x = residual_mlp(&w, &key, x, "ln_2");
    }
    let key = "geo_decoder.cross_attn_decoder";
    let data = w.norm(&x, &format!("{key}.ln_2"), 1e-6);
    let kv = w
        .linear(&data, &format!("{key}.attn.c_kv"))
        .view([1, 3072, 16, 128])
        .chunk(2, -1);
    let k = w
        .norm(&kv[0], &format!("{key}.attn.attention.k_norm"), 1e-6)
        .transpose(1, 2);
    let v = kv[1].transpose(1, 2);
    let frequencies =
        Tensor::from_slice(&[1f32, 2., 4., 8., 16., 32., 64., 128.]).to_device(x.device());
    let mut field = Vec::with_capacity(side.pow(3));
    let plane = side * side;
    for z in 0..side {
        if z % 16 == 0 {
            println!("Evaluating surface slice {z}/{side}");
        }
        let mut coords = Vec::with_capacity(plane * 3);
        for y in 0..side {
            for x in 0..side {
                coords.extend([x, y, z].map(|i| (i as f32 / (side - 1) as f32 - 0.5) * 2.02));
            }
        }
        let xyz = Tensor::from_slice(&coords)
            .view([1, plane as i64, 3])
            .to_device(x.device());
        let angles = (xyz.unsqueeze(-1) * &frequencies).flatten(2, 3);
        let query = Tensor::cat(&[xyz, angles.sin(), angles.cos()], 2).to_kind(Kind::Half);
        let features = w.linear(&query, "geo_decoder.query_proj");
        let norm = w.norm(&features, &format!("{key}.ln_1"), 1e-6);
        let q = w
            .linear(&norm, &format!("{key}.attn.c_q"))
            .view([1, -1, 16, 64]);
        let q = w.norm(&q, &format!("{key}.attn.attention.q_norm"), 1e-6);
        let out = attention(&q.transpose(1, 2), &k, &v);
        let features = features + w.linear(&out, &format!("{key}.attn.c_proj"));
        let features = residual_mlp(&w, key, features, "ln_3");
        let norm = w.norm(&features, "geo_decoder.ln_post", 1e-5);
        let logits = w
            .linear(&norm, "geo_decoder.output_proj")
            .to_kind(Kind::Float)
            .view([-1]);
        field.extend(Vec::<f32>::try_from(&logits.neg())?);
    }
    anyhow::ensure!(
        field.iter().all(|x| x.is_finite()),
        "Non-finite occupancy detected"
    );
    Ok(field)
}

pub fn reconstruct(checkpoint: &mut Checkpoint, pixels: &[u8], side: usize) -> Result<Vec<f32>> {
    let _guard = tch::no_grad_guard();
    println!("Encoding image");
    let context = encode(
        checkpoint.stage("conditioner.main_image_encoder.model.")?,
        pixels,
    );
    let latent = diffuse(checkpoint.stage("model.")?, context);
    println!("Decoding shape");
    decode(checkpoint.stage("vae.")?, latent, side)
}
