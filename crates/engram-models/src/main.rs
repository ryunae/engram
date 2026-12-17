use anyhow::{Context, Result};
use clap::Parser;
use engram_models::{
    http, ops,
    worker::{Engine, KEEP_WARM, Models, Worker},
};
use std::{env, path::PathBuf};
use tokio::net::TcpListener;

#[derive(Parser)]
#[command(name = "engram-models")]
struct Args {
    #[arg(long, default_value_t = 8768)]
    port: u16,
    #[arg(long)]
    models_dir: Option<PathBuf>,
}

/// 첫 호출의 지연을 시작 때 끝낸다. 묶기 전이라 다 읽을 때까지 연결이 거부되고, API 는 그동안 기다린다.
fn warm(dir: PathBuf) -> Result<Models> {
    ops::limit_memory()?;
    let mut m = Models::load(&dir)?;
    m.document("시작 점검")?;
    m.query("시작 점검")?;
    m.rerank("시작 점검", &["시작 점검".to_owned()])?;
    Ok(m)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let dir = match args.models_dir {
        Some(d) => d,
        None => PathBuf::from(env::var("HOME").context("HOME 이 없습니다")?).join("engram/models"),
    };
    let worker = Worker::spawn_warm(move || warm(dir), Some(KEEP_WARM))?;
    let listener = TcpListener::bind(("127.0.0.1", args.port)).await?;
    println!("engram-models 준비 127.0.0.1:{}", args.port);
    axum::serve(listener, http::router(worker)).await?;
    Ok(())
}
