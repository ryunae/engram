//! 글자 처리가 Python 3.15.2(Unicode 17.0.0)와 전 코드포인트에서 같은지 본다. 기준값은 그 Python 에서 한 번 뽑아 적어 둔 것이다.

use std::fmt::Write;

use engram_core::py::{is_space, re_iscased, re_lower};
use engram_core::{decimal, hidden, lnps, nfc, printable};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

const WANT: &str = "75809266c180c5c2054bf54558d4423dab7e05b19bd2b39d0ccdc262ddf5de80";

fn cps(s: &str) -> String {
    s.chars().map(|c| format!("{:x}", c as u32)).collect::<Vec<_>>().join(",")
}

#[test]
fn every_code_point_matches_python() {
    let mut h = Sha256::new();
    let mut line = String::new();
    for c in (0..0x110000).filter_map(char::from_u32) {
        line.clear();
        let s = c.to_string();
        let d = decimal(c).map_or(String::new(), |d| d.to_string());
        let nfd: String = s.nfd().collect();
        writeln!(
            line,
            "{:x} {} {} {} {d} {} {} {} {} {:x} {}",
            c as u32,
            hidden(c) as u8,
            printable(c) as u8,
            is_space(c) as u8,
            cps(&nfc(&s)),
            cps(&nfc(&nfd)),
            cps(&s.to_lowercase()),
            lnps(c) as u8,
            re_lower(c) as u32,
            re_iscased(c) as u8
        )
        .unwrap();
        h.update(line.as_bytes());
    }
    for s in [
        "ΑΣ",
        "Σ",
        "ΑΣ Β",
        "A.Σ",
        "ΣΣ",
        "İI",
        "ß",
        "ǅ",
        "각\u{11a8}",
        "e\u{301}\u{323}",
        "\u{1100}\u{1161}\u{11a8}",
        "\u{344}",
        "\u{958}",
        "\u{fb1d}",
    ] {
        h.update(format!("{} {}\n", cps(&nfc(s)), cps(&s.to_lowercase())).as_bytes());
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(got, WANT);
}
