//! KURE-Reranker-nano. ModernBERT, 평균 풀링, 활성화 없는 점수. 32비트로 돈다.
use crate::ops::{self, F32, Linear};
use anyhow::Result;
use mlx_rs::{
    Array,
    fast::{ScaledDotProductAttentionMask as Mask, scaled_dot_product_attention},
    nn,
};
use std::path::Path;

const LAYERS: usize = 22;
const GLOBAL_EVERY: usize = 3;
const WINDOW: i32 = 64;
const HIDDEN: i32 = 768;
const HEADS: i32 = 12;
const HEAD: i32 = 64;
const GLOBAL_THETA: f32 = 160_000.0;
const LOCAL_THETA: f32 = 10_000.0;

struct Layer {
    attn_norm: Option<Array>,
    qkv: Linear,
    wo: Linear,
    mlp_norm: Array,
    wi: Linear,
    mlp_out: Linear,
    global: bool,
}

pub struct Reranker {
    tok: Array,
    embed_norm: Array,
    layers: Vec<Layer>,
    final_norm: Array,
    dense: Linear,
    head_norm: Array,
    classifier: Linear,
    bias: Array,
    global_freq: Vec<f32>,
    local_freq: Vec<f32>,
}

fn inv_freq(theta: f32) -> Vec<f32> {
    (0..HEAD / 2).map(|i| 1.0 / theta.powf((2 * i) as f32 / HEAD as f32)).collect()
}

/// 덧셈 마스크 [B, 1, T, T]. 채움 칸 열쇠는 가리고, 자기 자신은 늘 본다(채움 칸 줄이 모두 가려져 NaN 이 되면
/// 다음 층에서 값으로 섞인다). `window` 면 거리 WINDOW 밖도 가린다.
fn mask(lens: &[usize], t: i32, window: bool) -> Array {
    let tu = t as usize;
    let mut m = vec![0f32; lens.len() * tu * tu];
    for (b, &len) in lens.iter().enumerate() {
        for i in 0..tu {
            for j in 0..tu {
                let hidden = (j >= len && i != j) || (window && i.abs_diff(j) > WINDOW as usize);
                if hidden {
                    m[(b * tu + i) * tu + j] = f32::NEG_INFINITY;
                }
            }
        }
    }
    Array::from_slice(&m, &[lens.len() as i32, 1, t, t])
}

impl Reranker {
    pub fn load(path: &Path) -> Result<Self> {
        let w = ops::load(path)?;
        let mut layers = Vec::with_capacity(LAYERS);
        for i in 0..LAYERS {
            let key = |k: &str| format!("model.layers.{i}.{k}");
            layers.push(Layer {
                attn_norm: if i == 0 { None } else { Some(ops::weight(&w, &key("attn_norm.weight"), F32)?) },
                qkv: Linear::new(&w, &key("attn.Wqkv"), F32)?,
                wo: Linear::new(&w, &key("attn.Wo"), F32)?,
                mlp_norm: ops::weight(&w, &key("mlp_norm.weight"), F32)?,
                wi: Linear::new(&w, &key("mlp.Wi"), F32)?,
                mlp_out: Linear::new(&w, &key("mlp.Wo"), F32)?,
                global: i % GLOBAL_EVERY == 0,
            });
        }
        Ok(Self {
            tok: ops::weight(&w, "model.embeddings.tok_embeddings.weight", F32)?,
            embed_norm: ops::weight(&w, "model.embeddings.norm.weight", F32)?,
            layers,
            final_norm: ops::weight(&w, "model.final_norm.weight", F32)?,
            dense: Linear::new(&w, "head.dense", F32)?,
            head_norm: ops::weight(&w, "head.norm.weight", F32)?,
            classifier: Linear::new(&w, "classifier", F32)?,
            bias: ops::weight(&w, "classifier.bias", F32)?,
            global_freq: inv_freq(GLOBAL_THETA),
            local_freq: inv_freq(LOCAL_THETA),
        })
    }

    pub fn score(&self, ids: &[u32]) -> Result<f32> {
        Ok(self.score_batch(&[ids.to_vec()])?[0])
    }

    /// 짝 여러 개를 가장 긴 것에 맞춰 0 으로 채워 한 번에 계산한다. 채움 칸은 마스크로 가리고 평균에서 뺀다.
    /// 채움이 없으면(한 건) 예전 한 건 계산과 같은 길을 탄다.
    pub fn score_batch(&self, batch: &[Vec<u32>]) -> Result<Vec<f32>> {
        let n = batch.len() as i32;
        let lens: Vec<usize> = batch.iter().map(Vec::len).collect();
        let t = *lens.iter().max().unwrap_or(&0) as i32;
        let padded = lens.iter().any(|&l| l < t as usize);
        let flat: Vec<u32> =
            batch.iter().flat_map(|ids| ids.iter().copied().chain(std::iter::repeat_n(0, t as usize - ids.len()))).collect();
        let mut x = ops::layer_norm(&self.tok.take_axis(ops::ids_array(&flat), 0)?.reshape(&[n, t, HIDDEN])?, &self.embed_norm)?;
        let (gc, gs) = ops::rope_tables(&self.global_freq, t, F32)?;
        let (lc, ls) = ops::rope_tables(&self.local_freq, t, F32)?;
        let local = mask(&lens, t, true);
        let global = padded.then(|| mask(&lens, t, false));
        let scale = 1.0 / (HEAD as f32).sqrt();
        for l in &self.layers {
            let y = match &l.attn_norm {
                Some(w) => ops::layer_norm(&x, w)?,
                None => x.clone(),
            };
            let parts = l.qkv.call(&y)?.reshape(&[n, t, 3, HEADS, HEAD])?.split_equal(3, 2)?;
            let part = |i: usize| -> Result<Array> { Ok(parts[i].reshape(&[n, t, HEADS, HEAD])?.transpose_axes(&[0, 2, 1, 3])?) };
            let (cos, sin) = if l.global { (&gc, &gs) } else { (&lc, &ls) };
            let (q, k, v) = (ops::rotate(&part(0)?, cos, sin)?, ops::rotate(&part(1)?, cos, sin)?, part(2)?);
            let a = match (l.global, &global) {
                (true, None) => scaled_dot_product_attention(&q, &k, &v, scale, None::<Mask>, None)?,
                (true, Some(m)) => scaled_dot_product_attention(&q, &k, &v, scale, m, None)?,
                (false, _) => scaled_dot_product_attention(&q, &k, &v, scale, &local, None)?,
            };
            x = x.add(&l.wo.call(&a.transpose_axes(&[0, 2, 1, 3])?.reshape(&[n, t, HIDDEN])?)?)?;
            let w = l.wi.call(&ops::layer_norm(&x, &l.mlp_norm)?)?.split_equal(2, -1)?;
            x = x.add(&l.mlp_out.call(&nn::gelu(&w[0])?.multiply(&w[1])?)?)?;
        }
        let x = ops::layer_norm(&x, &self.final_norm)?;
        let pooled = if padded {
            let keep: Vec<f32> =
                lens.iter().flat_map(|&len| (0..t as usize).map(move |i| if i < len { 1.0 / len as f32 } else { 0.0 })).collect();
            x.multiply(Array::from_slice(&keep, &[n, t, 1]))?.sum_axis(1, false)?
        } else {
            x.mean_axis(1, false)?
        };
        let h = ops::layer_norm(&nn::gelu(&self.dense.call(&pooled)?)?, &self.head_norm)?;
        let out = self.classifier.call(&h)?.add(&self.bias)?;
        out.eval()?;
        Ok(out.as_slice::<f32>().to_vec())
    }
}
