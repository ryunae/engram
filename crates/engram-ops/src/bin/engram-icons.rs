//! `bin/engram-icons`. 로고 그림 하나에서 상태 화면의 파비콘, 홈 화면 아이콘, 매니페스트를 다시 만든다.
//!
//!   engram-icons <원본.png>     8비트 RGBA PNG, 정사각형, 512px 이상. 결과는 이 실행 파일을 만든 체크아웃의 engram/static/ 에 덮어쓴다
//!
//! 크기 바꾸기는 `sips`, 압축은 시스템 libz 를 부른다. 그래서 같은 원본이면 만든 파일이 바이트까지 같다.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use engram_core::json::{self, Value};
use engram_ops::{err, out};

const TILE: [u8; 3] = [0x19, 0x19, 0x19];
const PAGE: &str = "#ffffff";
const DOC: &str = "로고 그림 하나에서 상태 화면의 파비콘, 홈 화면 아이콘, 매니페스트를 다시 만든다. 표준 라이브러리와 sips 만 쓴다.

  engram-icons <원본.png>         8비트 RGBA PNG, 정사각형, 512px 이상. 결과는 engram/static/ 에 덮어쓴다
";

#[link(name = "z")]
unsafe extern "C" {
    fn compress2(
        dest: *mut u8,
        dest_len: *mut libc::c_ulong,
        source: *const u8,
        source_len: libc::c_ulong,
        level: libc::c_int,
    ) -> libc::c_int;
    fn compressBound(source_len: libc::c_ulong) -> libc::c_ulong;
    fn uncompress(dest: *mut u8, dest_len: *mut libc::c_ulong, source: *const u8, source_len: libc::c_ulong) -> libc::c_int;
    fn crc32(crc: libc::c_ulong, buf: *const u8, len: libc::c_uint) -> libc::c_ulong;
}

/// `zlib.compress(data, 9)`.
fn deflate(data: &[u8]) -> Result<Vec<u8>, String> {
    // SAFETY: 넘기는 길이는 각 버퍼의 실제 길이다
    unsafe {
        let mut n = compressBound(data.len() as libc::c_ulong);
        let mut buf = vec![0u8; n as usize];
        if compress2(buf.as_mut_ptr(), &mut n, data.as_ptr(), data.len() as libc::c_ulong, 9) != 0 {
            return Err("zlib.error: compress".to_owned());
        }
        buf.truncate(n as usize);
        Ok(buf)
    }
}

/// `zlib.decompress(data)`. 크기를 모르면 버퍼를 늘려 다시 푼다.
fn inflate(data: &[u8], guess: usize) -> Result<Vec<u8>, String> {
    let mut size = guess.max(64);
    loop {
        let mut buf = vec![0u8; size];
        let mut n = size as libc::c_ulong;
        // SAFETY: 넘기는 길이는 각 버퍼의 실제 길이다
        match unsafe { uncompress(buf.as_mut_ptr(), &mut n, data.as_ptr(), data.len() as libc::c_ulong) } {
            0 => {
                buf.truncate(n as usize);
                return Ok(buf);
            }
            -5 if size < 1 << 31 => size *= 2,
            code => return Err(format!("zlib.error: Error {code} while decompressing data")),
        }
    }
}

fn crc(data: &[u8]) -> u32 {
    // SAFETY: 넘기는 길이는 버퍼의 실제 길이다. PNG 덩어리는 4GiB 보다 작다
    unsafe { crc32(0, data.as_ptr(), data.len() as libc::c_uint) as u32 }
}

type Rows = Vec<Vec<u8>>;

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// `read_png(path)`. `(가로, 세로, 줄들)`. 줄마다 RGBA 바이트다.
fn read_png(path: &Path) -> Result<(usize, usize, Rows), String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(format!("AssertionError: {} 는 PNG가 아니에요", path.display()));
    }
    let (mut pos, mut idat, mut head) = (8, Vec::new(), None);
    while pos < data.len() {
        let n = be32(&data, pos).ok_or("struct.error: unpack")? as usize;
        let kind = data.get(pos + 4..pos + 8).ok_or("struct.error: unpack")?;
        let body = data.get(pos + 8..(pos + 8 + n).min(data.len())).unwrap_or(&[]);
        if kind == b"IHDR" {
            if body.len() != 13 {
                return Err("struct.error: IHDR".to_owned());
            }
            head = Some((be32(body, 0).unwrap_or(0) as usize, be32(body, 4).unwrap_or(0) as usize, body[8], body[9], body[12]));
        } else if kind == b"IDAT" {
            idat.extend_from_slice(body);
        }
        pos += n + 12;
    }
    let (w, h, depth, color, interlace) = head.ok_or("TypeError: IHDR 없음")?;
    if (depth, color, interlace) != (8, 6, 0) {
        return Err(format!("AssertionError: {} 는 8비트 RGBA, 인터레이스 없음이어야 해요", path.display()));
    }
    let stride = w * 4;
    let raw = inflate(&idat, h * (stride + 1))?;
    let (mut rows, mut prev) = (Vec::with_capacity(h), vec![0u8; stride]);
    for y in 0..h {
        let start = y * (stride + 1);
        let f = *raw.get(start).ok_or("IndexError: index out of range")?;
        let mut line = raw.get(start + 1..start + 1 + stride).ok_or("IndexError")?.to_vec();
        for i in 0..stride {
            let a = if i >= 4 { line[i - 4] as i32 } else { 0 };
            let b = prev[i] as i32;
            let c = if i >= 4 { prev[i - 4] as i32 } else { 0 };
            let add = match f {
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => 0,
            };
            line[i] = (line[i] as i32 + add) as u8;
        }
        prev = line.clone();
        rows.push(line);
    }
    Ok((w, h, rows))
}

fn png_bytes(w: usize, h: usize, rows: &[Vec<u8>], channels: usize) -> Result<Vec<u8>, String> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut both = kind.to_vec();
        both.extend_from_slice(body);
        out.extend_from_slice(&both);
        out.extend_from_slice(&crc(&both).to_be_bytes());
    }
    let mut raw = Vec::new();
    for r in rows {
        raw.push(0);
        raw.extend_from_slice(r);
    }
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, if channels == 4 { 6 } else { 2 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &deflate(&raw)?);
    chunk(&mut out, b"IEND", b"");
    Ok(out)
}

/// 불투명한 곳을 감싸는 정사각형. `(잘라 낸 줄들, 한 변)`.
fn face_box(w: usize, h: usize, rows: &[Vec<u8>]) -> Result<(Rows, usize), String> {
    let ys: Vec<usize> = (0..h).filter(|&y| rows[y].iter().skip(3).step_by(4).any(|a| *a != 0)).collect();
    let xs: Vec<usize> = (0..w).filter(|&x| ys.iter().any(|&y| rows[y][x * 4 + 3] != 0)).collect();
    let (Some(&x0), Some(&x1), Some(&y0), Some(&y1)) = (xs.first(), xs.last(), ys.first(), ys.last()) else {
        return Err("IndexError: list index out of range".to_owned());
    };
    let side = (x1 - x0).max(y1 - y0) + 1;
    let (cx, cy) = ((x0 + x1).div_ceil(2), (y0 + y1).div_ceil(2));
    let place = |len: usize, c: usize| (c as i64 - (side / 2) as i64).min(len as i64 - side as i64).max(0) as usize;
    let (bx, by) = (place(w, cx), place(h, cy));
    let face = rows.iter().skip(by).take(side).map(|r| r.get(bx * 4..((bx + side) * 4).min(r.len())).unwrap_or(&[]).to_vec()).collect();
    Ok((face, side))
}

fn resized(src: &Path, n: usize, tmp: &Path) -> Result<Rows, String> {
    let stem = src.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
    let dst = tmp.join(format!("{stem}-{n}.png"));
    let got = Command::new("sips")
        .args(["-z", &n.to_string(), &n.to_string()])
        .arg(src)
        .arg("--out")
        .arg(&dst)
        .output()
        .map_err(|e| e.to_string())?;
    if !got.status.success() {
        return Err(format!("CalledProcessError: sips 종료 {}", got.status.code().unwrap_or(-1)));
    }
    Ok(read_png(&dst)?.2)
}

fn on_tile(face: &[Vec<u8>], inner: usize, size: usize) -> Rows {
    let off = (size - inner) / 2;
    let mut rows: Rows = (0..size).map(|_| TILE.repeat(size)).collect();
    for (y, line) in face.iter().enumerate() {
        let Some(out) = rows.get_mut(off + y) else { continue };
        for x in 0..inner {
            let Some(px) = line.get(x * 4..x * 4 + 4) else { continue };
            let a = u32::from(px[3]);
            for k in 0..3 {
                let v = (u32::from(px[k]) * a + u32::from(TILE[k]) * (255 - a) + 127) / 255;
                out[(off + x) * 3 + k] = v as u8;
            }
        }
    }
    rows
}

fn ico(frames: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut head = Vec::new();
    for v in [0u16, 1, frames.len() as u16] {
        head.extend_from_slice(&v.to_le_bytes());
    }
    let mut at = 6 + 16 * frames.len();
    for (n, data) in frames {
        head.extend_from_slice(&[(n % 256) as u8, (n % 256) as u8, 0, 0]);
        head.extend_from_slice(&1u16.to_le_bytes());
        head.extend_from_slice(&32u16.to_le_bytes());
        head.extend_from_slice(&(data.len() as u32).to_le_bytes());
        head.extend_from_slice(&(at as u32).to_le_bytes());
        at += data.len();
    }
    for (_, data) in frames {
        head.extend_from_slice(data);
    }
    head
}

fn manifest() -> Vec<u8> {
    let icon = |src: &str, sizes: &str, purpose: Option<&str>| {
        let mut v = Value::dict([("src", Value::str(src)), ("sizes", Value::str(sizes)), ("type", Value::str("image/png"))]);
        if let (Some(p), Value::Dict(m)) = (purpose, &mut v) {
            m.insert("purpose".to_owned(), Value::str(p));
        }
        v
    };
    let m = Value::dict([
        ("name", Value::str("Engram")),
        ("short_name", Value::str("Engram")),
        ("start_url", Value::str("/")),
        ("display", Value::str("standalone")),
        ("background_color", Value::str(PAGE)),
        ("theme_color", Value::str(PAGE)),
        (
            "icons",
            Value::List(vec![
                icon("/icon-192.png", "192x192", None),
                icon("/icon-512.png", "512x512", None),
                icon("/icon-maskable-512.png", "512x512", Some("maskable")),
            ]),
        ),
    ]);
    (json::dumps_indent(&m) + "\n").into_bytes()
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make(src: &Path) -> Result<(), String> {
    let (w, h, rows) = read_png(src)?;
    if !(w == h && h >= 512) {
        return Err("AssertionError: 정사각형 512px 이상이어야 해요".to_owned());
    }
    let dir = PathBuf::from(engram_ops::root()).join("engram/static");
    match std::fs::create_dir(&dir) {
        Err(e) if !dir.is_dir() => return Err(e.to_string()),
        _ => {}
    }
    let tmp = TempDir(std::env::temp_dir().join(format!("engram-icons-{}", std::process::id())));
    std::fs::create_dir_all(&tmp.0).map_err(|e| e.to_string())?;
    let (face, side) = face_box(w, h, &rows)?;
    let crop = tmp.0.join("face.png");
    std::fs::write(&crop, png_bytes(side, side, &face, 4)?).map_err(|e| e.to_string())?;
    let t = &tmp.0;
    let mut files: Vec<(&str, Vec<u8>)> = vec![
        ("icon-512.png", png_bytes(512, 512, &resized(src, 512, t)?, 4)?),
        ("icon-192.png", png_bytes(192, 192, &resized(src, 192, t)?, 4)?),
        ("apple-touch-icon.png", png_bytes(180, 180, &on_tile(&resized(&crop, 148, t)?, 148, 180), 3)?),
        ("icon-maskable-512.png", png_bytes(512, 512, &on_tile(&resized(&crop, 320, t)?, 320, 512), 3)?),
        ("logo.png", png_bytes(56, 56, &resized(&crop, 56, t)?, 4)?),
    ];
    let mut small = Vec::new();
    for n in [16, 32, 48] {
        small.push((n, png_bytes(n, n, &resized(&crop, n, t)?, 4)?));
    }
    drop(tmp);
    files.push(("favicon-16.png", small[0].1.clone()));
    files.push(("favicon-32.png", small[1].1.clone()));
    files.push(("favicon.ico", ico(&small)));
    files.push(("manifest.webmanifest", manifest()));
    for (name, data) in &files {
        std::fs::write(dir.join(name), data).map_err(|e| e.to_string())?;
        out(&format!("{name}\t{}", data.len()));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = engram_ops::args();
    let [src] = args.as_slice() else {
        err(DOC);
        return ExitCode::from(1);
    };
    match make(Path::new(src)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            err(&format!("engram-icons: {e}"));
            ExitCode::from(1)
        }
    }
}
