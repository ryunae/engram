//! tailnet 쪽 듣기. Tailscale 명령은 부르지 않는다. 부팅 중 앱이 터널을 잡기 전에 `Tailscale ip -4` 를 부르면 Tailscale 이 꺼진 채 남는다.

use std::net::IpAddr;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engram_core::json::Value;
use engram_core::{proc, py};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::date;
use crate::http::{self, Site};
use crate::ops::{Ops, status_of};
use crate::v::{R, truthy};

const LOOK_EVERY: Duration = Duration::from_secs(60);
/// 듣지 못하는 동안에는 이 간격으로 본다. 재부팅하면 이 서비스가 Tailscale 보다 먼저 떠서, 1분을 기다리면 그동안 바깥 기기가 못 들어온다.
const LOOK_SOON: Duration = Duration::from_secs(2);
/// 짧게 보는 시간. Tailscale 을 꺼 둔 기기에서 2초마다 ifconfig 를 끝없이 부르지 않는다.
const SOON_FOR: Duration = Duration::from_secs(300);

/// 다음에 볼 때까지. 듣고 있으면 1분, 못 들은 지 5분 안이면 2초, 그 뒤로는 1분.
fn look_after(listening: bool, deaf_for: Duration) -> Duration {
    if !listening && deaf_for < SOON_FOR { LOOK_SOON } else { LOOK_EVERY }
}
const IFCONFIG_TIMEOUT: Duration = Duration::from_secs(10);

/// `\s+inet (\S+) --> (\S+) netmask 0xffffffff.*` 전체 일치의 두 값.
fn tunnel_inet(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start_matches(py::is_space);
    if rest.len() == line.len() {
        return None;
    }
    let rest = rest.strip_prefix("inet ")?;
    let (a, rest) = rest.split_at(rest.find(py::is_space)?);
    let rest = rest.strip_prefix(" --> ")?;
    let (b, rest) = rest.split_at(rest.find(py::is_space)?);
    rest.strip_prefix(" netmask 0xffffffff")?;
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

/// `ipaddress.ip_address(s) in 100.64.0.0/10`. 주소가 아니면 `ValueError` 다.
pub fn in_tailnet(s: &str) -> Result<bool, ()> {
    match s.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => Ok(u32::from(ip) & 0xFFC0_0000 == 0x6440_0000),
        Ok(IpAddr::V6(_)) => Ok(false),
        Err(_) => Err(()),
    }
}

/// utun 에서 자기 자신을 가리키는 100.64.0.0/10 주소. 통신사 NAT 나 다른 VPN 도 이 대역을 쓸 수 있어 모양까지 본다.
pub fn utun_ip(ifconfig: &str) -> Result<Option<String>, ()> {
    let mut name = "";
    for line in py::splitlines(ifconfig, false) {
        if !line.chars().next().is_some_and(py::is_space) {
            name = line.split(':').next().unwrap_or("");
        }
        if let Some((a, b)) = tunnel_inet(line)
            && name.starts_with("utun")
            && a == b
            && in_tailnet(a)?
        {
            return Ok(Some(a.to_owned()));
        }
    }
    Ok(None)
}

pub fn tailscale_ip(raw: &Value) -> R<Option<String>> {
    if !status_of(raw, "tailscale_bin")?.is_some_and(truthy) {
        return Ok(None);
    }
    let Ok(r) = proc::run(&mut Command::new("/sbin/ifconfig"), IFCONFIG_TIMEOUT) else { return Ok(None) };
    let (Some(stdout), Some(_)) = (proc::text(&r.stdout), proc::text(&r.stderr)) else { return Ok(None) };
    Ok(if r.status.success() { utun_ip(&stdout).unwrap_or(None) } else { None })
}

/// `OSError.strerror`. Rust 글자는 뒤에 " (os error N)" 을 붙인다.
fn strerror(ex: &std::io::Error) -> String {
    let text = ex.to_string();
    text.split(" (os error").next().unwrap_or("").to_owned()
}

/// 주소를 다시 본다(`look_after`). 주소가 바뀌면 듣기를 내리고 새 주소로 올린다. 듣는 주소는 `utun_ip` 가 고른 값뿐이다.
pub async fn tailnet_loop(ops: Arc<Ops>, port: u16) {
    let (mut cur_ip, mut srv, mut said_none): (Option<String>, Option<JoinHandle<()>>, bool) = (None, None, false);
    let mut deaf_since = Instant::now();
    loop {
        let found = ops.clone();
        let ip = tokio::task::spawn_blocking(move || tailscale_ip(&found.cfg.v)).await;
        let ip = ip.ok().and_then(Result::ok).flatten();
        if ip.is_none() && !said_none {
            say!("{} tailnet IP 못 얻음(tailscale 꺼짐?) - 127.0.0.1 만, 5분은 2초마다 그 뒤 1분마다 다시 봄", date::now_kst().iso());
        }
        said_none = ip.is_none();
        if ip != cur_ip {
            if let Some(old) = srv.take() {
                old.abort();
                let _ = old.await;
                deaf_since = Instant::now();
                say!("{} tailnet 내림 {}", date::now_kst().iso(), cur_ip.as_deref().unwrap_or("None"));
            }
            cur_ip = None;
            if let Some(ip) = ip {
                // 설정이 틀리면 tailnet 을 열지 않는다
                let site = match Site::new(ops.clone(), false, &ip) {
                    Ok(site) => Arc::new(site),
                    Err(_) => {
                        say!("{} tailnet 설정이 틀려서 듣지 않아요", date::now_kst().iso());
                        return;
                    }
                };
                match TcpListener::bind((ip.as_str(), port)).await {
                    Ok(listener) => {
                        srv = Some(tokio::spawn(http::listen(listener, site)));
                        say!("{} tailnet 듣기 {ip}:{port} (고치기는 edit_devices 의 기기만)", date::now_kst().iso());
                        cur_ip = Some(ip);
                    }
                    Err(ex) => say!("{} tailnet 묶기 실패 {ip}:{port} {}", date::now_kst().iso(), strerror(&ex)),
                }
            }
        }
        tokio::time::sleep(look_after(cur_ip.is_some(), deaf_since.elapsed())).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 대역의 n 번째 주소. 저장소에 기기 주소처럼 보이는 글자를 두지 않는다.
    fn at(n: u32) -> String {
        std::net::Ipv4Addr::from(0x6440_0000 + n).to_string()
    }

    fn tailscale() -> String {
        let mine = at(9);
        format!(
            "lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384\n\tinet 127.0.0.1 netmask 0xff000000\nen1: flags=8863<UP> mtu 1500\n\tinet 192.168.0.10 netmask 0xffffff00 broadcast 192.168.0.255\nutun0: flags=8051<UP,POINTOPOINT,RUNNING,MULTICAST> mtu 1380\n\tinet6 fe80::1%utun0 prefixlen 64 scopeid 0x10\nutun2: flags=8051<UP> mtu 1280\n\tinet {mine} --> {mine} netmask 0xffffffff\n\tinet6 fd7a:115c:a1e0::1 prefixlen 48\n"
        )
    }

    #[test]
    fn reads_the_tailnet_address_like_python() {
        let (mine, other, peer) = (at(9), at(10), at(11));
        assert_eq!(utun_ip(&tailscale()), Ok(Some(mine.clone())));
        assert_eq!(utun_ip(&tailscale().replace(&format!("\tinet {mine} --> {mine} netmask 0xffffffff\n"), "")), Ok(None));
        assert_eq!(
            utun_ip(&format!("en0: flags=8863<UP> mtu 1500\n\tinet {other} netmask 0xffc00000 broadcast {}\n", at(0x3F_FFFF))),
            Ok(None)
        );
        assert_eq!(utun_ip(&format!("utun3: flags=8051<UP> mtu 1400\n\tinet {other} --> {peer} netmask 0xffffffff\n")), Ok(None));
        assert_eq!(utun_ip("utun3: flags=8051<UP> mtu 1400\n\tinet 10.8.0.2 --> 10.8.0.2 netmask 0xffffffff\n"), Ok(None));
        assert_eq!(utun_ip(&format!("en0: x\n\tinet {mine} --> {mine} netmask 0xffffffff\n")), Ok(None));
        assert_eq!(utun_ip("utun3: x\n\tinet 0.0.0.0 --> 0.0.0.0 netmask 0xffffffff\n"), Ok(None));
        assert_eq!(utun_ip("utun3: x\n\tinet nope --> nope netmask 0xffffffff\n"), Err(()));
    }

    #[test]
    fn looks_soon_only_while_newly_deaf() {
        let s = Duration::from_secs;
        assert_eq!(look_after(false, s(0)), s(2));
        assert_eq!(look_after(false, s(299)), s(2));
        assert_eq!(look_after(false, s(300)), s(60));
        assert_eq!(look_after(true, s(0)), s(60));
    }

    #[test]
    fn range_edges() {
        for (ip, want) in [(at(0), true), (at(0x3F_FFFF), true), ("100.63.255.255".to_owned(), false), ("100.128.0.0".to_owned(), false)] {
            assert_eq!(in_tailnet(&ip), Ok(want), "{ip}");
        }
    }
}
