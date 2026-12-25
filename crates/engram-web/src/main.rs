//! `engram-web --config CONFIG`. 127.0.0.1 의 `[web] url` 에 듣고, `[web] serve_port` 가 있으면 그 문도 연다.

use std::net::SocketAddr;

use engram_web::{Clock, Config, Door, Web, app};

const USAGE: &str = "usage: engram-web [-h] --config CONFIG";

fn config_path() -> Result<String, String> {
    let mut args = std::env::args().skip(1);
    let mut config = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--config" => config = Some(args.next().ok_or("argument --config: expected one argument")?),
            _ if a.starts_with("--config=") => config = Some(a["--config=".len()..].to_owned()),
            _ => return Err(format!("unrecognized arguments: {a}")),
        }
    }
    config.ok_or_else(|| "the following arguments are required: --config".to_owned())
}

async fn listen(web: std::sync::Arc<Web>, door: Door, port: u16) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
    eprintln!("engram-web: {door:?} 127.0.0.1:{port}");
    axum::serve(listener, app(web, door).into_make_service_with_connect_info::<SocketAddr>()).await.map_err(|e| e.to_string())
}

#[tokio::main]
async fn main() {
    let run = async {
        let path = config_path()?;
        let cfg = Config::from_table(&engram_core::config::load_config(&path)?)?;
        let (port, serve) = (cfg.port, cfg.serve_port);
        let web = Web::new(cfg, Clock::System);
        match serve {
            Some(p) => {
                let (a, b) = tokio::join!(listen(web.clone(), Door::Local, port), listen(web, Door::Served, p));
                a.and(b)
            }
            None => listen(web, Door::Local, port).await,
        }
    };
    if let Err(e) = run.await {
        eprintln!("{USAGE}\nengram-web: error: {e}");
        std::process::exit(2);
    }
}
