//! 같은 양식을 두 번 보내도 한 번만 한다. 열쇠는 화면이 양식을 그릴 때마다 새로 주는 숨은 칸 `key` 다.
//!
//! API 에 열쇠(source_key)나 판(expected_version)이 없는 쓰기에만 쓴다: 회계 내역 추가(`ledger.draft`)와 영수증 붙이기.
//! 옛 화면은 저장하는 동안 단추를 막아 두 번 누름을 막았다. 새 화면 양식은 스크립트 없이 보내므로 서버가 막는다.
//!
//! - 처음 온 열쇠는 그 요청이 맡는다. 해내면 결과를 [`KEEP`] 동안 두고, 같은 열쇠가 다시 오면 다시 하지 않고 그 결과를 준다.
//! - 맡은 요청이 아직 하는 중이면 끝날 때까지 기다린다(최대 [`WAIT`]). 거절되면 열쇠를 놓아 다시 보낸 요청이 새로 한다.
//! - 이 서버 기억에만 둔다(다시 켜면 잊는다). 열쇠는 [`TOP`] 개까지, 넘치면 가장 오래된 것부터 버린다.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 해낸 결과를 두는 시간.
pub const KEEP: Duration = Duration::from_secs(10 * 60);
/// 먼저 온 같은 요청을 기다리는 시간. 넘기면 「하는 중」으로 거절한다.
pub const WAIT: Duration = Duration::from_secs(30);
/// 기억하는 열쇠 수.
pub const TOP: usize = 1024;
const STEP: Duration = Duration::from_millis(50);

type Kept = Arc<dyn Any + Send + Sync>;

enum Slot {
    Busy(Instant),
    Done(Instant, Kept),
}

impl Slot {
    fn at(&self) -> Instant {
        match self {
            Slot::Busy(t) | Slot::Done(t, _) => *t,
        }
    }
}

#[derive(Default)]
pub struct Once {
    seen: Mutex<HashMap<String, Slot>>,
}

/// 양식 열쇠 모양: 글자와 숫자 8~64자(화면은 uuid 32자를 준다).
pub fn key_ok(k: &str) -> bool {
    (8..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// 새 양식 열쇠.
pub fn new_key() -> String {
    engram_cli::ids::uuid4().replace('-', "")
}

enum Claim {
    Mine,
    Done(Kept),
    Busy,
}

impl Once {
    fn claim(&self, key: &str) -> Claim {
        let now = Instant::now();
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        // 하는 중으로 남은 것은 기다리는 시간의 두 배가 지나면 버린다(처리기가 멈춰 끝을 적지 못한 경우)
        seen.retain(|_, s| match s {
            Slot::Busy(t) => now.duration_since(*t) < WAIT * 2,
            Slot::Done(t, _) => now.duration_since(*t) < KEEP,
        });
        match seen.get(key) {
            Some(Slot::Done(_, v)) => return Claim::Done(v.clone()),
            Some(Slot::Busy(_)) => return Claim::Busy,
            None => {}
        }
        while seen.len() >= TOP {
            let Some(old) = seen.iter().min_by_key(|(_, s)| s.at()).map(|(k, _)| k.clone()) else { break };
            seen.remove(&old);
        }
        seen.insert(key.to_owned(), Slot::Busy(now));
        Claim::Mine
    }

    fn end(&self, key: &str, kept: Option<Kept>) {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        match kept {
            Some(v) => {
                seen.insert(key.to_owned(), Slot::Done(Instant::now(), v));
            }
            None => {
                seen.remove(key);
            }
        }
    }

    /// `key` 로 `work` 를 한 번만 한다. 같은 열쇠가 이미 해냈으면 그 결과(`Ok`)를 그대로 준다.
    /// `busy` 는 먼저 온 요청을 [`WAIT`] 동안 기다려도 끝나지 않았을 때의 거절이다.
    pub async fn run<T, E, F, W>(&self, key: &str, busy: E, work: W) -> Result<T, E>
    where
        T: Clone + Send + Sync + 'static,
        W: Fn() -> F,
        F: Future<Output = Result<T, E>>,
    {
        let start = Instant::now();
        loop {
            match self.claim(key) {
                Claim::Done(v) => {
                    if let Some(t) = v.downcast_ref::<T>() {
                        return Ok(t.clone());
                    }
                    return Err(busy);
                }
                Claim::Busy if start.elapsed() < WAIT => tokio::time::sleep(STEP).await,
                Claim::Busy => return Err(busy),
                Claim::Mine => {
                    let got = work().await;
                    self.end(key, got.as_ref().ok().map(|t| Arc::new(t.clone()) as Kept));
                    return got;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
    }

    #[test]
    fn same_key_runs_once_and_gives_the_first_result() {
        rt().block_on(async {
            let once = Arc::new(Once::default());
            let n = Arc::new(AtomicUsize::new(0));
            let work = |n: Arc<AtomicUsize>| async move {
                tokio::time::sleep(Duration::from_millis(200)).await;
                Ok::<usize, &str>(n.fetch_add(1, Ordering::SeqCst) + 1)
            };
            // 두 번 누름: 둘째는 첫째가 끝나길 기다려 같은 답을 받는다
            let (a, b) =
                tokio::join!(once.run("k1abcdefgh", "busy", || work(n.clone())), once.run("k1abcdefgh", "busy", || work(n.clone())));
            assert_eq!((a, b), (Ok(1), Ok(1)));
            assert_eq!(once.run("k1abcdefgh", "busy", || work(n.clone())).await, Ok(1), "끝난 뒤에 다시 보내도 한 번");
            assert_eq!(n.load(Ordering::SeqCst), 1);
            // 다른 열쇠는 따로 한다
            assert_eq!(once.run("k2abcdefgh", "busy", || work(n.clone())).await, Ok(2));
        });
    }

    #[test]
    fn refused_work_lets_the_key_go() {
        rt().block_on(async {
            let once = Once::default();
            let n = AtomicUsize::new(0);
            let fail = || async {
                n.fetch_add(1, Ordering::SeqCst);
                Err::<usize, &str>("refused")
            };
            assert_eq!(once.run("k3abcdefgh", "busy", fail).await, Err("refused"));
            assert_eq!(once.run("k3abcdefgh", "busy", fail).await, Err("refused"), "거절된 것은 다시 보내면 다시 한다");
            assert_eq!(n.load(Ordering::SeqCst), 2);
        });
    }

    #[test]
    fn keys_are_plain_and_bounded() {
        assert!(key_ok(&new_key()));
        assert!(!key_ok("short") && !key_ok("abc-defgh-123") && !key_ok(&"a".repeat(65)));
        let once = Once::default();
        for i in 0..TOP + 5 {
            assert!(matches!(once.claim(&format!("key{i:08}")), Claim::Mine));
        }
        assert!(once.seen.lock().unwrap().len() <= TOP);
    }
}
