//! 연결 받기. 요청 줄을 먼저 보고 틀린 줄을 거절한 뒤 hyper 에 넘기고, 요청마다 스레드 하나에서 `Asked` 를 돌린다.
//! `http.rs` 와 같은 보안 경계다. 검사하는 줄 순서가 곧 어떤 거절이 먼저 나는지라 순서를 바꾸지 않는다.

use super::*;

/// `ThreadingHTTPServer` 처럼 요청마다 스레드 하나, 상한 없음. 공용 `spawn_blocking` 풀(512)을 쓰면
/// 본문을 보내지 않는 tailnet 손님들이 풀을 채워 127.0.0.1 화면까지 멈춘다.
/// 손님이 끊겨 이 미래가 버려져도 스레드는 끝까지 돈다.
async fn serve(site: Arc<Site>, peer: String, head: Head, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, &'static str> {
    let rt = Handle::current();
    let raw = head.lock().map(|h| h.clone()).unwrap_or_default();
    let (tx, rx) = tokio::sync::oneshot::channel();
    // 스레드를 못 만들면 그 연결만 닫는다. `thread::spawn` 은 패닉이라 쓰지 않는다
    std::thread::Builder::new()
        .spawn(move || {
            let asked = Asked::new(site, rt, peer, raw, req);
            // 기기 시간대(화면의 「오늘」과 시각). 이 스레드는 이 요청만 맡는다
            crate::zone::set_device(asked.header("cookie").as_deref());
            let _ = tx.send(asked.handle());
        })
        .map_err(|_| "스레드")?;
    match rx.await {
        Ok(Ok(reply)) => reply.response().map_err(|_| "답 머리"),
        Ok(Err(stop)) => {
            say!(
                "{}",
                match &stop {
                    Stop::Input(s) | Stop::Say(s) | Stop::Crash(s) => s.clone(),
                    Stop::Api(status, _) => format!("ApiError: {}", status.text()),
                }
            );
            Err("예외")
        }
        Err(_) => Err("작업이 죽음"),
    }
}

/// `is_tchar`. hyper 가 메서드로 받는 글자다.
fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// `parse_request` 의 버전 검사. 없으면 틀린 줄이다.
fn version_major(word: &str) -> Option<u64> {
    let (major, minor) = word.strip_prefix("HTTP/")?.split_once('.')?;
    let ok = |n: &str| !n.is_empty() && n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit());
    (ok(major) && ok(minor)).then(|| major.parse().ok())?
}

/// `parse_request` 가 머리글을 읽기 전에 내는 오류.
pub(super) fn line_error(words: &[&str]) -> Option<u16> {
    if let [.., _, _, last] = words {
        match version_major(last) {
            None => return Some(400),
            Some(major) if major >= 2 => return Some(505),
            _ => {}
        }
    }
    (!(2..=3).contains(&words.len()) || (words.len() == 2 && words[0] != "GET")).then_some(400)
}

/// hyper 가 읽을 수 있는 요청 줄. hyper 가 안 받는 메서드 글자, 낱말 사이 공백, 버전도 받도록 바꿔 쓴다.
pub(super) fn plain_line(words: &[&str]) -> Vec<u8> {
    let method = if words[0].bytes().all(is_token) { words[0] } else { ODD_METHOD };
    let version = if matches!(words[2], "HTTP/1.0" | "HTTP/1.1") { words[2] } else { "HTTP/1.0" };
    format!("{method} {} {version}\r\n", words[1]).chars().map(|c| c as u8).collect()
}

/// hyper 에 넘긴 머리 부분 원문. 연결 하나에 요청 하나다.
type Head = Arc<Mutex<Vec<u8>>>;

/// 앞에 다시 읽힐 글자를 붙인 연결. 빈 줄까지 hyper 에 넘긴 글자를 `head` 에 남긴다.
struct Opened {
    front: Vec<u8>,
    at: usize,
    stream: TcpStream,
    head: Head,
    kept: bool,
}

impl Opened {
    fn keep(&mut self, got: &[u8]) {
        if self.kept || got.is_empty() {
            return;
        }
        let Ok(mut head) = self.head.lock() else { return };
        let from = head.len().saturating_sub(2);
        head.extend_from_slice(got);
        let ended = head.get(from..).is_some_and(|t| t.windows(2).any(|w| w == b"\n\n") || t.windows(3).any(|w| w == b"\n\r\n"));
        self.kept = ended || head.len() > HEAD_MAX;
    }
}

impl AsyncRead for Opened {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let me = self.get_mut();
        let before = buf.filled().len();
        let left = me.front.get(me.at..).unwrap_or(&[]);
        let done = if left.is_empty() {
            Pin::new(&mut me.stream).poll_read(cx, buf)
        } else {
            let n = left.len().min(buf.remaining());
            buf.put_slice(left.get(..n).unwrap_or(&[]));
            me.at += n;
            Poll::Ready(Ok(()))
        };
        if let Poll::Ready(Ok(())) = done {
            me.keep(buf.filled().get(before..).unwrap_or(&[]));
        }
        done
    }
}

impl AsyncWrite for Opened {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}

/// 첫 줄이 다 올 때까지 엿본다. 조용한 손님과 그냥 닫는 손님은 `None` 이다.
async fn peek_line(stream: &TcpStream) -> Option<Vec<u8>> {
    let (mut buf, until) = (vec![0; LINE_MAX], Instant::now() + REQUEST_TIMEOUT);
    loop {
        let n = tokio::time::timeout_at(until, stream.peek(&mut buf)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        if let Some(end) = buf.iter().take(n).position(|b| *b == b'\n') {
            buf.truncate(end + 1);
            return Some(buf);
        }
        if n == LINE_MAX {
            return Some(buf);
        }
        if Instant::now() >= until {
            return None;
        }
        tokio::time::sleep(LINE_WAIT).await;
    }
}

/// 소켓에 온 글자를 `n` 바이트까지 버린다. `n` 을 넘어 읽지 않는다.
fn drop_bytes(stream: &TcpStream, mut n: usize) {
    let mut buf = [0; 4096];
    while n > 0 {
        let want = n.min(buf.len());
        match stream.try_read(buf.get_mut(..want).unwrap_or(&mut [])) {
            Ok(got) if got > 0 => n -= got,
            _ => return,
        }
    }
}

/// `send_error`. 읽지 않은 글자를 두고 닫으면 TCP 가 RST 를 보내 답이 사라질 수 있어 온 만큼 비운다.
async fn refuse_line(stream: &TcpStream, code: u16) {
    say!("{} http {code} -", date::now_kst().iso());
    drop_bytes(stream, usize::MAX);
    let reason = if code == 505 { "HTTP Version Not Supported" } else { "Bad Request" };
    let body = format!("{code}\n");
    let raw = format!(
        "HTTP/1.1 {code} {reason}\r\nServer: engram-status/0\r\nConnection: close\r\nContent-Type: {TEXT}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    if stream.writable().await.is_ok() {
        let _ = stream.try_write(raw.as_bytes());
    }
}

/// 요청 줄을 `parse_request` 처럼 먼저 본다. hyper 는 토큰이 아닌 메서드나 낱말 수가 틀린 줄을 스스로 막아 로그를 지나지 않는다.
/// 답을 끝냈거나 닫을 때는 `None`, 아니면 hyper 앞에 붙일 글자다.
async fn opening(stream: &TcpStream) -> Option<Vec<u8>> {
    let line = peek_line(stream).await?;
    if line.last() != Some(&b'\n') {
        return Some(Vec::new()); // 너무 긴 줄은 hyper 가 막는다
    }
    let text = latin1(&line);
    let words = py::split(&text);
    if words.is_empty() {
        drop_bytes(stream, usize::MAX);
        return None;
    }
    if let Some(code) = line_error(&words) {
        refuse_line(stream, code).await;
        return None;
    }
    // ponytail: `GET /x` 꼴 HTTP/0.9 는 머리 없이 답하지 않고 hyper 의 400 으로 남는다. 쓰는 손님이 없다
    if words.len() < 3 {
        return Some(Vec::new());
    }
    let plain = plain_line(&words);
    if plain == line || plain.strip_suffix(b"\r\n").is_some_and(|p| line.strip_suffix(b"\n") == Some(p)) {
        return Some(Vec::new());
    }
    drop_bytes(stream, line.len());
    Some(plain)
}

pub async fn listen(listener: TcpListener, site: Arc<Site>) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            // 파일 수가 바닥나면 잠깐 쉰다. 멈추면 launchd 도 살리지 못한다
            tokio::time::sleep(ACCEPT_WAIT).await;
            continue;
        };
        let (site, peer) = (site.clone(), peer.ip().to_string());
        if !admits(site.tailnet_only, &peer) || (site.serve && peer != "127.0.0.1") {
            continue;
        }
        tokio::spawn(async move {
            let Some(front) = opening(&stream).await else { return };
            let head = Head::default();
            let kept = head.clone();
            let service = hyper::service::service_fn(move |req| serve(site.clone(), peer.clone(), kept.clone(), req));
            // half_close 가 없으면 다 보내고 바로 닫은 손님의 쓰기를 본문을 읽기 전에 잃는다.
            // keep_alive 끄기는 요청 하나에 연결 하나, 대문자는 머리글 이름 바이트다
            let mut conn = hyper::server::conn::http1::Builder::new();
            conn.half_close(true).keep_alive(false).title_case_headers(true).timer(TokioTimer::new()).header_read_timeout(REQUEST_TIMEOUT);
            let _ = conn.serve_connection(TokioIo::new(Opened { front, at: 0, stream, head, kept: false }), service).await;
        });
    }
}
