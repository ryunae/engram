//! 합성 문장으로 적어 둔 기준값과 맞춘다. ENGRAM_MODELS_DIR 이 없으면 실패한다.
use engram_models::{kure::Kure, reranker::Reranker, tokens::Tokens};
use serde::Deserialize;
use std::{env, fs, path::PathBuf, sync::Mutex};

#[allow(dead_code)]
#[derive(Deserialize)]
struct Item {
    name: String,
    text: String,
    ids: Vec<u32>,
    vector: Vec<f32>,
}
#[allow(dead_code)]
#[derive(Deserialize)]
struct Pair {
    name: String,
    query: String,
    text: String,
    ids: Vec<u32>,
    score: f32,
}
#[derive(Deserialize)]
struct Golden {
    documents: Vec<Item>,
    queries: Vec<Item>,
    pairs: Vec<Pair>,
}

/// MLX 배열은 운영에서 작업 스레드 하나가 쓴다. 16GB 맥에서 두 모델을 동시에 올리지도 않는다.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn golden() -> Golden {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden.json");
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}

fn models_dir() -> PathBuf {
    PathBuf::from(env::var("ENGRAM_MODELS_DIR").expect("ENGRAM_MODELS_DIR 가 필요합니다"))
}

#[test]
fn tokens_match_python() {
    let g = golden();
    let t = Tokens::load(&models_dir()).unwrap();
    for d in &g.documents {
        assert_eq!(t.document(&d.text).unwrap(), d.ids, "{}", d.name);
    }
    for q in &g.queries {
        assert_eq!(t.query(&q.text).unwrap(), q.ids, "{}", q.name);
    }
    for p in &g.pairs {
        assert_eq!(t.pair(&p.query, &p.text).unwrap(), p.ids, "{}", p.name);
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    let (mut d, mut x, mut y) = (0f64, 0f64, 0f64);
    for (p, q) in a.iter().zip(b) {
        d += *p as f64 * *q as f64;
        x += (*p as f64).powi(2);
        y += (*q as f64).powi(2);
    }
    d / (x.sqrt() * y.sqrt())
}

#[test]
fn kure_matches_python() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let g = golden();
    let m = Kure::load(&models_dir().join("kure-v3/model.safetensors")).unwrap();
    for d in g.documents.iter().chain(g.queries.iter()) {
        let v = m.encode(&d.ids).unwrap();
        assert_eq!(v.len(), 1024);
        assert!(cosine(&v, &d.vector) >= 0.999, "{}: {}", d.name, cosine(&v, &d.vector));
    }
}

#[test]
fn reranker_matches_python() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let g = golden();
    let m = Reranker::load(&models_dir().join("kure-reranker-nano/model.safetensors")).unwrap();
    for p in &g.pairs {
        let s = m.score(&p.ids).unwrap();
        assert!((s - p.score).abs() <= 0.002, "{}: {s} {}", p.name, p.score);
    }
}

/// 길이가 다른 짝을 채워 한 번에 계산해도 한 건씩과 같은 점수여야 한다(채움 칸 마스크와 평균).
#[test]
fn reranker_batch_matches_python() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let g = golden();
    let m = Reranker::load(&models_dir().join("kure-reranker-nano/model.safetensors")).unwrap();
    let scores = m.score_batch(&g.pairs.iter().map(|p| p.ids.clone()).collect::<Vec<_>>()).unwrap();
    for (p, s) in g.pairs.iter().zip(scores) {
        assert!((s - p.score).abs() <= 0.002, "{}: {s} {}", p.name, p.score);
    }
}
