//! tailnet 주소는 인터페이스에서 읽는다. Tailscale 명령은 부르지 않는다.
//! 부팅 중 앱이 터널을 잡기 전에 `Tailscale ip -4` 를 부르면 Tailscale 이 꺼진 채 남았다(2026-11-05).
//!
//! `/sbin/ifconfig` 는 절대 경로로 부르고 결과를 바꿀 입구가 없어, ifconfig 를 부르는 쪽 시험은 여기 없다.

mod common;

use std::net::Ipv4Addr;

use common::{Calls, executable};
use engram_testkit::{Tmp, Value, json};

/// `ipaddress.ip_network("100.64.0.0/10")[n]`. 주소를 글로 적지 않는다(공개 저장소 경계 검사).
fn tailnet(n: u32) -> String {
    Ipv4Addr::from(u32::from(Ipv4Addr::new(100, 64, 0, 0)) + n).to_string()
}

fn mine() -> String {
    tailnet(9)
}

fn tailscale() -> String {
    let mine = mine();
    format!(
        "lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384
\tinet 127.0.0.1 netmask 0xff000000
en1: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500
\tinet 192.168.0.10 netmask 0xffffff00 broadcast 192.168.0.255
utun0: flags=8051<UP,POINTOPOINT,RUNNING,MULTICAST> mtu 1380
\tinet6 fe80::1%utun0 prefixlen 64 scopeid 0x10
utun2: flags=8051<UP,POINTOPOINT,RUNNING,MULTICAST> mtu 1280
\tinet6 fe80::aaaa:bbff:fecc:dd01%utun2 prefixlen 64 scopeid 0x1d
\tinet {mine} --> {mine} netmask 0xffffffff
\tinet6 fd7a:115c:a1e0::1 prefixlen 48
"
    )
}

fn utun_ip(text: &str) -> Value {
    Calls::new().ok("statuspage.utun_ip", json!([text]))
}

/// 시험의 `cfg(bin_)`. `tailscale_ip` 는 설정의 raw 를 받는다.
fn tailscale_ip(c: &mut Calls, bin: &str) -> Value {
    c.ok("statuspage.tailscale_ip", json!([{"status": {"tailscale_bin": bin}}]))
}

#[test]
fn test_finds_the_tailscale_address() {
    assert_eq!(utun_ip(&tailscale()), json!(mine()));
}

#[test]
fn test_no_address_while_tailscale_is_off() {
    let mine = mine();
    assert_eq!(utun_ip(&tailscale().replace(&format!("\tinet {mine} --> {mine} netmask 0xffffffff\n"), "")), Value::Null);
}

#[test]
fn test_carrier_nat_on_a_real_interface_is_not_tailnet() {
    let (other, last) = (tailnet(10), tailnet((1 << 22) - 1));
    assert_eq!(utun_ip(&format!("en0: flags=8863<UP> mtu 1500\n\tinet {other} netmask 0xffc00000 broadcast {last}\n")), Value::Null);
}

#[test]
fn test_other_vpn_with_a_peer_address_is_not_tailnet() {
    let (other, peer) = (tailnet(10), tailnet(11));
    assert_eq!(utun_ip(&format!("utun3: flags=8051<UP> mtu 1400\n\tinet {other} --> {peer} netmask 0xffffffff\n")), Value::Null);
}

#[test]
fn test_utun_outside_the_tailnet_range_is_not_tailnet() {
    assert_eq!(utun_ip("utun3: flags=8051<UP> mtu 1400\n\tinet 10.8.0.2 --> 10.8.0.2 netmask 0xffffffff\n"), Value::Null);
}

#[test]
fn test_never_runs_the_tailscale_command() {
    let d = Tmp::new("tailnet");
    let (ran, fake) = (d.join("ran"), d.join("fake-tailscale"));
    std::fs::write(&fake, format!("#!/bin/sh\ntouch {}\n", ran.display())).unwrap();
    executable(&fake);
    tailscale_ip(&mut Calls::new(), &fake.to_string_lossy());
    assert!(!ran.exists());
}

#[test]
fn test_stays_off_without_tailscale_bin() {
    assert_eq!(tailscale_ip(&mut Calls::new(), ""), Value::Null);
}
