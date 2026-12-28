//! 두 모델이 함께 쓰는 계산.
use anyhow::{Result, anyhow};
use mlx_rs::{Array, Device, Dtype, ops as mx};
use std::{collections::HashMap, path::Path};

pub type Weights = HashMap<String, Array>;
pub const F32: Dtype = Dtype::Float32;
const NORM_EPS: f32 = 1e-5;
/// 16GB 맥에서 운영과 함께 돈다. MLX 의 메모리 제한은 안내값이다. 넘으면 캐시를 비우고 GPU 작업을 기다릴 뿐
/// 할당을 막지는 않는다. 실제 상한은 토큰 8,192개 자르기이고, 최악값은 시험으로 잰다.
pub const MEMORY_LIMIT: usize = 6 << 30;
/// 다 쓴 버퍼를 다시 쓰려고 쥐고 있는 양. 512MB 일 때 가중치 2.9GB 위에 0.5GB 가 늘 얹혀 있었다(11/17 3.4GB).
/// 16GB 맥이 스왑으로 넘쳐서 줄인다. 검색이 느려지면 다시 올린다.
pub const CACHE_LIMIT: usize = 64 << 20;

pub fn limit_memory() -> Result<()> {
    mlx_rs::memory::set_memory_limit(MEMORY_LIMIT)?;
    mlx_rs::memory::set_cache_limit(CACHE_LIMIT)?;
    Ok(())
}

/// GPU 스트림에서는 Load 가 돌지 않아 CPU 스트림에서 읽는다.
pub fn load(path: &Path) -> Result<Weights> {
    Ok(mlx_rs::with_device(Device::cpu(), || Array::load_safetensors(path))?)
}

pub fn weight(w: &Weights, key: &str, dt: Dtype) -> Result<Array> {
    let a = w.get(key).ok_or_else(|| anyhow!("없는 가중치 {key}"))?.as_dtype(dt)?;
    a.eval()?;
    Ok(a)
}

pub struct Linear(Array);

impl Linear {
    pub fn new(w: &Weights, key: &str, dt: Dtype) -> Result<Self> {
        let a = weight(w, &format!("{key}.weight"), dt)?.swap_axes(0, 1)?;
        a.eval()?;
        Ok(Self(a))
    }

    pub fn call(&self, x: &Array) -> Result<Array> {
        Ok(x.matmul(&self.0)?)
    }
}

pub fn rope_tables(inv: &[f32], t: i32, dt: Dtype) -> Result<(Array, Array)> {
    let n = t as usize * inv.len() * 2;
    let (mut cos, mut sin) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for p in 0..t {
        for _ in 0..2 {
            for f in inv {
                let a = p as f32 * f;
                cos.push(a.cos());
                sin.push(a.sin());
            }
        }
    }
    let shape = [1, 1, t, inv.len() as i32 * 2];
    Ok((Array::from_slice(&cos, &shape).as_dtype(dt)?, Array::from_slice(&sin, &shape).as_dtype(dt)?))
}

pub fn rotate(x: &Array, cos: &Array, sin: &Array) -> Result<Array> {
    let half = x.split_equal(2, -1)?;
    let turned = mx::concatenate(&[&half[1].negative()?, &half[0]], -1)?;
    Ok(x.multiply(cos)?.add(&turned.multiply(sin)?)?)
}

/// 분산은 32비트로 재고 결과만 모델 자료형으로 되돌린다.
pub fn rms_norm(x: &Array, weight: &Array, dt: Dtype) -> Result<Array> {
    let f = x.as_dtype(F32)?;
    let var = f.square()?.mean_axis(-1, true)?;
    let out = f.divide(&var.add(Array::from_f32(NORM_EPS))?.sqrt()?)?;
    Ok(out.as_dtype(dt)?.multiply(weight)?)
}

pub fn layer_norm(x: &Array, weight: &Array) -> Result<Array> {
    let d = x.subtract(&x.mean_axis(-1, true)?)?;
    let var = d.square()?.mean_axis(-1, true)?;
    Ok(d.divide(&var.add(Array::from_f32(NORM_EPS))?.sqrt()?)?.multiply(weight)?)
}

pub fn ids_array(ids: &[u32]) -> Array {
    Array::from_slice(&ids.iter().map(|x| *x as i32).collect::<Vec<_>>(), &[ids.len() as i32])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_limit_is_set() {
        limit_memory().unwrap();
        assert_eq!(mlx_rs::memory::memory_limit().unwrap(), MEMORY_LIMIT);
    }

    /// 버린 배열의 메모리는 캐시를 비우면 돌아간다. 쉬는 모델 내려놓기(`worker::SLEEP_AFTER`)가 이것에 기댄다.
    #[test]
    fn dropped_arrays_give_memory_back() {
        use mlx_rs::memory::{active_memory, cache_memory, clear_cache};
        let size = 256 << 20;
        let a = Array::ones::<f32>(&[(size / 4) as i32]).unwrap().multiply(Array::from_f32(2.0)).unwrap();
        a.eval().unwrap();
        let held = active_memory().unwrap();
        assert!(held >= size, "{held}");
        drop(a);
        // GPU 작업이 끝났다는 알림이 버퍼를 몇 ms 늦게 놓아 준다(12/28 6ms)
        let t = std::time::Instant::now();
        while active_memory().unwrap() + size / 2 > held && t.elapsed() < std::time::Duration::from_secs(2) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        clear_cache().unwrap();
        let (after, cached) = (active_memory().unwrap(), cache_memory().unwrap());
        assert!(held.saturating_sub(after) >= size * 9 / 10, "쥐고 있음 {held} → 버린 뒤 {after}");
        assert!(cached < size / 2, "캐시에 남음 {cached}");
    }
}
