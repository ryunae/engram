use anyhow::{Result, anyhow};
use std::path::Path;
use tokenizers::{Tokenizer, TruncationDirection, TruncationParams, TruncationStrategy};

const MAX_TOKENS: usize = 8192;

pub struct Tokens {
    kure: Tokenizer,
    rerank: Tokenizer,
}

fn load(path: &Path) -> Result<Tokenizer> {
    let mut t = Tokenizer::from_file(path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
    t.with_padding(None);
    t.with_truncation(Some(TruncationParams {
        max_length: MAX_TOKENS,
        strategy: TruncationStrategy::LongestFirst,
        stride: 0,
        direction: TruncationDirection::Right,
    }))
    .map_err(|e| anyhow!("{e}"))?;
    Ok(t)
}

impl Tokens {
    pub fn load(dir: &Path) -> Result<Self> {
        Ok(Self { kure: load(&dir.join("kure-v3/tokenizer.json"))?, rerank: load(&dir.join("kure-reranker-nano/tokenizer.json"))? })
    }

    fn kure(&self, text: String) -> Result<Vec<u32>> {
        Ok(self.kure.encode(text, true).map_err(|e| anyhow!("{e}"))?.get_ids().to_vec())
    }

    pub fn document(&self, text: &str) -> Result<Vec<u32>> {
        self.kure(format!("passage: {text}"))
    }

    pub fn query(&self, text: &str) -> Result<Vec<u32>> {
        self.kure(format!("query: {text}"))
    }

    pub fn pair(&self, query: &str, text: &str) -> Result<Vec<u32>> {
        Ok(self.rerank.encode((query, text), true).map_err(|e| anyhow!("{e}"))?.get_ids().to_vec())
    }
}
