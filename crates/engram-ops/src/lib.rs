//! 운영 도구들이 함께 쓰는 것. 출력, argparse 입구, `realpath`, KST 시계, `strptime`.

#[cfg(feature = "work")]
pub mod inbox;
pub mod pg;

use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use engram_cli::args::{Act, Arg, Halt, Nargs, Ns, Parser};
pub use engram_core::pyos::{PyErr, pure_path, repr_path, strerror};

/// 이 실행 파일을 만든 체크아웃. 코드 옆의 파일(`engram/migrations`, `engram/static`)을 여기서 찾는다.
pub fn root() -> &'static str {
    env!("CARGO_MANIFEST_DIR").trim_end_matches("/crates/engram-ops")
}

/// `print(line)`. 쓰기 실패는 버린다. 릴리스는 패닉이 프로세스를 끝낸다.
pub fn out(line: &str) {
    let mut o = io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

/// `print(line, file=sys.stderr)`.
pub fn err(line: &str) {
    let _ = writeln!(io::stderr(), "{line}");
}

pub fn help_arg() -> Arg {
    Arg { flags: vec!["-h", "--help"], nargs: Nargs::Zero, act: Act::Help, ..Arg::pos("help").nargs(Nargs::Zero) }
        .help("show this help message and exit")
}

/// `ap.parse_args(argv)`. 멈추면 종료 코드다. 도움말은 0, 오류는 2.
pub fn parse(p: &Parser, argv: &[String]) -> Result<Ns, i32> {
    p.parse(argv).map_err(halt)
}

/// `ap.error(msg)` 와 `--help` 의 끝.
pub fn halt(h: Halt) -> i32 {
    match h {
        Halt::Help(text) => {
            let mut o = io::stdout().lock();
            let _ = write!(o, "{text}");
            let _ = o.flush();
            0
        }
        Halt::Usage(text) => {
            err(&text);
            2
        }
    }
}

pub fn args() -> Vec<String> {
    std::env::args().skip(1).collect()
}

/// `os.path.realpath(p, strict=True)`. 실패 글의 경로도 같다.
pub fn realpath(p: &str) -> Result<std::path::PathBuf, PyErr> {
    use std::collections::HashMap;
    use std::os::unix::ffi::OsStrExt;
    let sep = '/';
    let mut rest: Vec<Option<String>> = p.trim_end_matches(sep).split(sep).rev().map(|s| Some(s.to_owned())).collect();
    let mut count = rest.len();
    let mut path = if p.starts_with(sep) {
        "/".to_owned()
    } else {
        std::env::current_dir().map_err(|e| PyErr::os_paths(&e, None, None))?.to_string_lossy().into_owned()
    };
    let trailing = p.ends_with(sep);
    let mut seen: HashMap<String, Option<String>> = HashMap::new();
    let errno = |n: i32, at: &str| PyErr::os(&io::Error::from_raw_os_error(n), Path::new(at));
    while count > 0 {
        let Some(name) = rest.pop() else { break };
        let Some(name) = name else {
            if let Some(Some(link)) = rest.pop() {
                seen.insert(link, Some(path.clone()));
            }
            continue;
        };
        count -= 1;
        if name.is_empty() || name == "." {
            continue;
        }
        if name == ".." {
            path = match path.rfind(sep) {
                Some(0) | None => "/".to_owned(),
                Some(i) => path[..i].to_owned(),
            };
            continue;
        }
        let newpath = if path == "/" { format!("/{name}") } else { format!("{path}/{name}") };
        let meta = std::fs::symlink_metadata(&newpath).map_err(|e| PyErr::os(&e, Path::new(&newpath)))?;
        if !meta.file_type().is_symlink() {
            if (count > 0 || trailing) && !meta.is_dir() {
                return Err(errno(libc::ENOTDIR, &newpath));
            }
            path = newpath;
            continue;
        }
        if let Some(done) = seen.get(&newpath) {
            match done {
                Some(done) => {
                    path = done.clone();
                    continue;
                }
                None => return Err(errno(libc::ELOOP, &newpath)),
            }
        }
        let target = std::fs::read_link(&newpath).map_err(|e| PyErr::os(&e, Path::new(&newpath)))?;
        let target = String::from_utf8_lossy(target.as_os_str().as_bytes()).into_owned();
        if target.starts_with(sep) {
            path = "/".to_owned();
        }
        seen.insert(newpath.clone(), None);
        rest.push(Some(newpath));
        rest.push(None);
        let parts: Vec<&str> = target.split(sep).collect();
        count += parts.len();
        rest.extend(parts.into_iter().rev().map(|s| Some(s.to_owned())));
    }
    Ok(path.into())
}

pub const KST_SECS: i64 = 9 * 3600;

pub fn now_micros() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m as u32, d as u32)
}

pub fn month_days(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 시스템 시간대의 지금. `datetime.now()`. CLI 와 내보내기만 KST 고정이 아니다.
pub struct Local {
    tm: libc::tm,
}

impl Local {
    pub fn now() -> Local {
        // SAFETY: localtime_r 은 넘긴 칸에만 쓴다
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&now, &mut tm);
            Local { tm }
        }
    }

    /// `%Y%m%d-%H%M%S`.
    pub fn stamp(&self) -> String {
        let t = &self.tm;
        format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec)
    }

    /// `datetime.now().astimezone().isoformat(timespec="seconds")`.
    pub fn iso(&self) -> String {
        let t = &self.tm;
        let off = t.tm_gmtoff;
        let (sign, a) = (if off < 0 { '-' } else { '+' }, off.abs());
        let zone = if a % 60 == 0 {
            format!("{sign}{:02}:{:02}", a / 3600, a / 60 % 60)
        } else {
            format!("{sign}{:02}:{:02}:{:02}", a / 3600, a / 60 % 60, a % 60)
        };
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{zone}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec)
    }
}

/// KST 벽시계.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wall {
    pub y: i64,
    pub mo: u32,
    pub d: u32,
    pub h: u32,
    pub mi: u32,
    pub s: u32,
}

impl Wall {
    /// UTC 마이크로초를 KST 로.
    pub fn of(micros: i64) -> Wall {
        let secs = micros.div_euclid(1_000_000) + KST_SECS;
        let (day, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400) as u32);
        let (y, mo, d) = civil_from_days(day);
        Wall { y, mo, d, h: rest / 3600, mi: rest / 60 % 60, s: rest % 60 }
    }

    pub fn now() -> Wall {
        Wall::of(now_micros())
    }

    /// `%Y%m%d`.
    pub fn ymd(&self) -> String {
        format!("{:04}{:02}{:02}", self.y, self.mo, self.d)
    }

    /// `%Y-%m-%d`.
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.mo, self.d)
    }

    /// `%H%M`.
    pub fn hm(&self) -> String {
        format!("{:02}{:02}", self.h, self.mi)
    }

    /// `%Y-%m-%d %H:%M`.
    pub fn minute(&self) -> String {
        format!("{} {:02}:{:02}", self.date(), self.h, self.mi)
    }

    /// `%Y-%m-%d %H:%M:%S`.
    pub fn second(&self) -> String {
        format!("{} {:02}:{:02}:{:02}", self.date(), self.h, self.mi, self.s)
    }

    pub fn day_number(&self) -> i64 {
        days_from_civil(self.y, i64::from(self.mo), i64::from(self.d))
    }
}

/// 정규식 `\d`. 유니코드 십진 숫자다.
pub fn is_digit(c: char) -> bool {
    engram_core::decimal(c).is_some()
}

/// `int(s)` 의 값. 십진 숫자만 든 글이어야 한다. 넘치면 None.
pub fn int_value(s: &str) -> Option<i64> {
    let mut n: i64 = 0;
    for c in s.chars() {
        n = n.checked_mul(10)?.checked_add(i64::from(engram_core::decimal(c)?))?;
    }
    (!s.is_empty()).then_some(n)
}

#[derive(Clone, Copy)]
enum Pick {
    Digit,
    Range(char, char),
    Space,
}

impl Pick {
    fn hit(self, c: char) -> bool {
        match self {
            Pick::Digit => is_digit(c),
            Pick::Range(a, b) => (a..=b).contains(&c),
            Pick::Space => c == ' ',
        }
    }
}

/// `_strptime.TimeRE` 의 갈래. 앞에서부터 시도한다.
fn alternatives(directive: char) -> &'static [&'static [Pick]] {
    use Pick::{Digit as D, Range as R, Space as S};
    match directive {
        'Y' => &[&[D, D, D, D]],
        'm' => &[&[R('1', '1'), R('0', '2')], &[R('0', '0'), R('1', '9')], &[R('1', '9')]],
        'd' => &[&[R('3', '3'), R('0', '1')], &[R('1', '2'), D], &[R('0', '0'), R('1', '9')], &[R('1', '9')], &[S, R('1', '9')]],
        'H' => &[&[R('2', '2'), R('0', '3')], &[R('0', '1'), D], &[D], &[S, D]],
        'M' => &[&[R('0', '5'), D], &[D]],
        _ => &[],
    }
}

/// 정규식 `match` 처럼 첫 성공을 찾는다. 돌려주는 값은 칸마다 쓴 글자다.
fn first_match(s: &[char], at: usize, rest: &[char]) -> Option<(usize, Vec<String>)> {
    let Some((&d, more)) = rest.split_first() else { return Some((at, Vec::new())) };
    for alt in alternatives(d) {
        let end = at + alt.len();
        if s.get(at..end).is_some_and(|got| got.iter().zip(alt.iter()).all(|(c, p)| p.hit(*c)))
            && let Some((stop, mut found)) = first_match(s, end, more)
        {
            found.insert(0, s[at..end].iter().filter(|c| **c != ' ').collect());
            return Some((stop, found));
        }
    }
    None
}

/// `datetime.strptime(s, fmt)`. `fmt` 는 `%Y%m%d%H%M` 처럼 이 칸들만 잇는다. `(년, 월, 일, 시, 분)`.
pub fn strptime(s: &str, fmt: &str) -> Option<(i64, u32, u32, u32, u32)> {
    let order: Vec<char> = fmt.split('%').filter_map(|p| p.chars().next()).collect();
    let chars: Vec<char> = s.chars().collect();
    let (end, found) = first_match(&chars, 0, &order)?;
    if end != chars.len() {
        return None;
    }
    let (mut y, mut mo, mut d, mut h, mut mi) = (None, 1, 1, 0, 0);
    for (k, text) in order.iter().zip(&found) {
        let v = int_value(text)?;
        match k {
            'Y' => y = Some(v),
            'm' => mo = v as u32,
            'd' => d = v as u32,
            'H' => h = v as u32,
            _ => mi = v as u32,
        }
    }
    let y = y?;
    ((1..=9999).contains(&y) && (1..=12).contains(&mo) && d >= 1 && d <= month_days(y, mo) && h < 24 && mi < 60)
        .then_some((y, mo, d, h, mi))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strptime_like_python() {
        assert_eq!(strptime("202610280007", "%Y%m%d%H%M"), Some((2026, 10, 28, 0, 7)));
        assert_eq!(strptime("20261028", "%Y%m%d"), Some((2026, 10, 28, 0, 0)));
        assert_eq!(strptime("202602", "%Y%m"), Some((2026, 2, 1, 0, 0)));
        for bad in ["20261301", "20260230", "00001010", "202610281", "", "2026-10-28"] {
            assert_eq!(strptime(bad, "%Y%m%d"), None, "{bad}");
        }
        assert_eq!(strptime("202610282400", "%Y%m%d%H%M"), None);
        assert_eq!(strptime("٢٠٢٦1028", "%Y%m%d"), Some((2026, 10, 28, 0, 0)));
        assert_eq!(strptime("2026101", "%Y%m%d"), Some((2026, 10, 1, 0, 0)));
        assert_eq!(strptime("2026102٨", "%Y%m%d"), Some((2026, 10, 28, 0, 0)));
        assert_eq!(strptime("2026101٨", "%Y%m%d"), Some((2026, 10, 18, 0, 0)));
    }

    #[test]
    fn walls() {
        let w = Wall::of(1_793_000_000 * 1_000_000);
        assert_eq!((w.ymd(), w.second()), ("20261026".to_owned(), "2026-10-26 16:33:20".to_owned()));
        assert_eq!(Wall::of(0).day_number(), 0);
    }
}
