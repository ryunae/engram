//! Host·Origin 판정이 Python 3.15.2 와 조각 조합 전체에서 같은지 본다. 기준값은 그 Python 에서 한 번 뽑아 적어 둔 것이다.

use engram_core::url::urlsplit;
use sha2::{Digest, Sha256};

const WANT: (u32, &str) = (954304, "b06f6838817f6054b241d3816bb02eacf1eab27c2b64f0acba9a223e51cc6646");
const PARTS: [&str; 31] = [
    "127.0.0.1",
    "localhost",
    "LOCALHOST",
    "evil.example",
    "[",
    "]",
    "::1",
    "1.2.3.4",
    "v1.x",
    "fe80::1",
    "%",
    "%25",
    "@",
    ":",
    "80",
    "/",
    "?",
    "#",
    "\\",
    " ",
    "\t",
    "\n",
    "\r",
    "é",
    "ª",
    "µ",
    "ß",
    "\u{2100}",
    "http://",
    "//",
    "x",
];

fn name(value: &str) -> String {
    urlsplit(value).ok().and_then(|u| u.hostname()).unwrap_or("None".to_owned())
}

fn walk(prefix: &str, left: usize, h: &mut Sha256, n: &mut u32) {
    if left == 0 {
        h.update(format!("{}|{}\n", name(&format!("//{prefix}")), name(prefix)).as_bytes());
        *n += 1;
        return;
    }
    for p in PARTS {
        walk(&format!("{prefix}{p}"), left - 1, h, n);
    }
}

#[test]
fn every_combination_matches_python() {
    let (mut h, mut n) = (Sha256::new(), 0);
    for size in 1..5 {
        walk("", size, &mut h, &mut n);
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!((n, got.as_str()), WANT);
}
