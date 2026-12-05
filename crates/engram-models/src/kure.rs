//! KURE-v3. 양방향 주의를 쓰는 Ministral3, 평균 풀링, 앞 1,024칸. 16비트로 돈다.
use crate::ops::{self, F32, Linear};
use anyhow::Result;
use mlx_rs::{
    Array, Dtype,
    fast::{ScaledDotProductAttentionMask as Mask, scaled_dot_product_attention},
    nn,
};
use std::path::Path;

const DTYPE: Dtype = Dtype::Bfloat16;
const LAYERS: usize = 16;
const HIDDEN: i32 = 2048;
const HEAD: i32 = 128;
const HEADS: i32 = 24;
const KV_HEADS: i32 = 8;
const DIM: usize = 1024;

struct Layer {
    q: Linear,
    k: Linear,
    v: Linear,
    o: Linear,
    gate: Linear,
    up: Linear,
    down: Linear,
    input_norm: Array,
    mlp_norm: Array,
}

pub struct Kure {
    embed: Array,
    layers: Vec<Layer>,
    norm: Array,
    inv_freq: Vec<f32>,
}

/// transformers 의 yarn 위치표와 같다. 계수는 모델 설정값이다.
fn yarn() -> Vec<f32> {
    let (dim, base, factor, original) = (HEAD as usize, 1_000_000f64, 16f32, 16384f64);
    let correct = |rot: f64| dim as f64 * (original / (rot * 2.0 * std::f64::consts::PI)).ln() / (2.0 * base.ln());
    let low = correct(32.0).floor().max(0.0) as f32;
    let high = correct(1.0).ceil().min(dim as f64 - 1.0) as f32;
    (0..dim / 2)
        .map(|i| {
            let pos = (base as f32).powf((2 * i) as f32 / dim as f32);
            let extrapolate = 1.0 - ((i as f32 - low) / (high - low)).clamp(0.0, 1.0);
            (1.0 / (factor * pos)) * (1.0 - extrapolate) + (1.0 / pos) * extrapolate
        })
        .collect()
}

impl Kure {
    pub fn load(path: &Path) -> Result<Self> {
        let w = ops::load(path)?;
        let mut layers = Vec::with_capacity(LAYERS);
        for i in 0..LAYERS {
            let key = |k: &str| format!("layers.{i}.{k}");
            let line = |k: &str| Linear::new(&w, &key(k), DTYPE);
            layers.push(Layer {
                q: line("self_attn.q_proj")?,
                k: line("self_attn.k_proj")?,
                v: line("self_attn.v_proj")?,
                o: line("self_attn.o_proj")?,
                gate: line("mlp.gate_proj")?,
                up: line("mlp.up_proj")?,
                down: line("mlp.down_proj")?,
                input_norm: ops::weight(&w, &key("input_layernorm.weight"), DTYPE)?,
                mlp_norm: ops::weight(&w, &key("post_attention_layernorm.weight"), DTYPE)?,
            });
        }
        Ok(Self {
            embed: ops::weight(&w, "embed_tokens.weight", DTYPE)?,
            layers,
            norm: ops::weight(&w, "norm.weight", DTYPE)?,
            inv_freq: yarn(),
        })
    }

    pub fn encode(&self, ids: &[u32]) -> Result<Vec<f32>> {
        let t = ids.len() as i32;
        let mut x = self.embed.take_axis(ops::ids_array(ids), 0)?.reshape(&[1, t, HIDDEN])?;
        let (cos, sin) = ops::rope_tables(&self.inv_freq, t, DTYPE)?;
        for l in &self.layers {
            let y = ops::rms_norm(&x, &l.input_norm, DTYPE)?;
            let heads = |p: &Linear, n: i32| -> Result<Array> { Ok(p.call(&y)?.reshape(&[1, t, n, HEAD])?.transpose_axes(&[0, 2, 1, 3])?) };
            let q = ops::rotate(&heads(&l.q, HEADS)?, &cos, &sin)?;
            let k = ops::rotate(&heads(&l.k, KV_HEADS)?, &cos, &sin)?;
            let v = heads(&l.v, KV_HEADS)?;
            let a = scaled_dot_product_attention(&q, &k, &v, 1.0 / (HEAD as f32).sqrt(), None::<Mask>, None)?;
            x = x.add(&l.o.call(&a.transpose_axes(&[0, 2, 1, 3])?.reshape(&[1, t, HEADS * HEAD])?)?)?;
            let y = ops::rms_norm(&x, &l.mlp_norm, DTYPE)?;
            x = x.add(&l.down.call(&nn::silu(&l.gate.call(&y)?)?.multiply(&l.up.call(&y)?)?)?)?;
        }
        let pooled = ops::rms_norm(&x, &self.norm, DTYPE)?.mean_axis(1, false)?.as_dtype(F32)?;
        pooled.eval()?;
        Ok(pooled.as_slice::<f32>()[..DIM].to_vec())
    }
}
