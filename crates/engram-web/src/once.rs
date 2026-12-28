//! 같은 양식을 두 번 보내도 한 번만 한다. 열쇠는 화면이 양식을 그릴 때마다 새로 주는 숨은 칸 `key` 다.
//!
//! API 에 열쇠(source_key)나 판(expected_version)이 없는 쓰기에만 쓴다: 회계 내역 추가(`ledger.draft`)와 영수증 붙이기.
//! 옛 화면은 저장하는 동안 단추를 막아 두 번 누름을 막았다. 새 화면 양식은 스크립트 없이 보내므로 서버가 막는다.
//!
//! - 처음 온 열쇠는 그 요청이 맡는다. 해내면 결과를 [`KEEP`] 동안 두고, 같은 열쇠가 다시 오면 다시 하지 않고 그 결과를 준다.
//! - 맡은 요청이 아직 하는 중이면 끝날 때까지 기다린다(최대 [`WAIT`]). 거절되면 열쇠를 놓아 다시 보낸 요청이 새로 한다.
//! - 이 서버 기억에만 둔다(다시 켜면 잊는다). 열쇠는 [`TOP`] 개까지, 넘치면 가장 오래된 것부터 버린다.
//!
//! 판(`v`, `cur`)을 들고 오는 고치기(노트·항목 고치기, 원고 저장, 버전 되돌리기)는 숨은 열쇠 대신 양식 그대로를 열쇠로 삼는다
//! ([`same_form`]). 같은 판에 같은 글이 두 번 오면 둘째는 어차피 판이 어긋나 「다른 곳에서 먼저 바뀌었다」로 거절되는데,
//! 실은 제 첫 저장이 먼저 된 것이라 첫째의 답을 준다. 두 번 누름만 알아보면 되니 [`AGAIN`] 동안만 둔다.
//! 주소에 판이 든 변경 되돌리기([`same_path`])와 둘째가 늘 빈 일이 되는 태그 바꾸기([`same_exact`])도 같다.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 해낸 결과를 두는 시간.
pub const KEEP: Duration = Duration::from_secs(10 * 60);
/// 먼저 온 같은 요청을 기다리는 시간. 넘기면 「하는 중」으로 거절한다.
pub const WAIT: Duration = Duration::from_secs(30);
/// 같은 판 양식(두 번 누름)의 결과를 두는 시간.
pub const AGAIN: Duration = Duration::from_secs(60);
/// 기억하는 열쇠 수.
pub const TOP: usize = 1024;
const STEP: Duration = Duration::from_millis(50);

type Kept = Arc<dyn Any + Send + Sync>;

/// 하는 중(맡은 때), 해냄(버릴 때, 결과).
enum Slot {
    Busy(Instant),
    Done(Instant, Kept),
}

impl Slot {
    /// 넘칠 때 버릴 차례: 하는 중은 맡은 때, 해낸 것은 버릴 때.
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

/// 만들기 양식(계정·개인/사업 추가, 시작 세트, 새 틀, 스냅샷 저장)에 숨은 열쇠 칸 `key` 를 단다. 받는 쪽은 [`Once::made`].
pub fn keyed(mut a: crate::doc::Act) -> crate::doc::Act {
    a.fields.push(("key", new_key()));
    a
}

/// 판을 들고 온 양식의 열쇠: 누가, 어느 동작, 어느 주소에 보낸 어떤 칸들인지. 판(`v` 나 `cur`)이 없으면 없다
/// (판 없는 양식은 두 번째도 해낼 수 있어 같은 양식이라도 두 번 누름인지 알 수 없다).
pub fn same_form(who: &crate::guard::Caller, action: &str, path: &str, form: &[(String, String)]) -> Option<String> {
    if !form.iter().any(|(k, v)| matches!(k.as_str(), "v" | "cur") && !v.is_empty()) {
        return None;
    }
    Some(key_of(who, action, path, form))
}

/// 주소가 판을 가리키는 동작의 열쇠(변경 되돌리기 `/changes/<항목>-<판>/revert`): 누가, 어느 동작, 어느 주소인지.
/// 같은 변경을 두 번 되돌리면 둘째는 「그 뒤에 다른 변경이 있다」로 거절되는데, 실은 제 첫째가 먼저 된 것이다.
pub fn same_path(who: &crate::guard::Caller, action: &str, path: &str) -> String {
    key_of(who, action, path, &[])
}

/// 판이 없어도 둘째가 늘 빈 일이 되는 양식의 열쇠(태그 바꾸기: 첫째가 고른 태그를 이미 합치거나 바꾸거나 지웠다).
/// 둘째를 그대로 하면 「항목 0개」 빈 작업이 남고, 알림의 되돌리기가 첫째가 아니라 그 빈 작업을 가리킨다.
pub fn same_exact(who: &crate::guard::Caller, action: &str, path: &str, form: &[(String, String)]) -> String {
    key_of(who, action, path, form)
}

fn key_of(who: &crate::guard::Caller, action: &str, path: &str, form: &[(String, String)]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (format!("{who:?}"), path, form).hash(&mut h);
    format!("{action}:{:016x}", h.finish())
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
            Slot::Done(until, _) => now < *until,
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

    fn end(&self, key: &str, keep: Duration, kept: Option<Kept>) {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        match kept {
            Some(v) => {
                seen.insert(key.to_owned(), Slot::Done(Instant::now() + keep, v));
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
        self.run_for(key, KEEP, busy, work).await
    }

    /// 만들기 양식([`keyed`])을 숨은 칸 `key` 로 한 번만 한다([`Once::run`]). 열쇠가 없거나 모양이 틀리면(.json 으로 보낸 것 등)
    /// 그대로 한다.
    pub async fn made<T, E, F, W>(&self, action: &str, form: &[(String, String)], busy: E, work: W) -> Result<T, E>
    where
        T: Clone + Send + Sync + 'static,
        W: Fn() -> F,
        F: Future<Output = Result<T, E>>,
    {
        match form.iter().find(|(k, _)| k == "key").map(|(_, v)| v.as_str()).filter(|k| key_ok(k)) {
            Some(k) => self.run(&format!("{action}:{k}"), busy, work).await,
            None => work().await,
        }
    }

    /// 판(`v`, `cur`)을 든 양식은 [`same_form`] 열쇠로 [`Once::again`] 하고, 판이 없으면 그대로 한다.
    pub async fn same<T, E, F, W>(
        &self,
        who: &crate::guard::Caller,
        action: &str,
        path: &str,
        form: &[(String, String)],
        busy: E,
        work: W,
    ) -> Result<T, E>
    where
        T: Clone + Send + Sync + 'static,
        W: Fn() -> F,
        F: Future<Output = Result<T, E>>,
    {
        match same_form(who, action, path, form) {
            Some(k) => self.again(&k, busy, work).await,
            None => work().await,
        }
    }

    /// [`Once::run`] 과 같고, 해낸 결과를 [`AGAIN`] 동안만 둔다. 열쇠는 [`same_form`] 이다.
    pub async fn again<T, E, F, W>(&self, key: &str, busy: E, work: W) -> Result<T, E>
    where
        T: Clone + Send + Sync + 'static,
        W: Fn() -> F,
        F: Future<Output = Result<T, E>>,
    {
        self.run_for(key, AGAIN, busy, work).await
    }

    async fn run_for<T, E, F, W>(&self, key: &str, keep: Duration, busy: E, work: W) -> Result<T, E>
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
                    self.end(key, keep, got.as_ref().ok().map(|t| Arc::new(t.clone()) as Kept));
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
    fn same_form_needs_a_version_and_tells_callers_apart() {
        use crate::guard::Caller;
        let f = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let phone = Caller::Human { device: "phone".into() };
        let mac = Caller::Human { device: "mac".into() };
        let a = f(&[("v", "3"), ("body", "글")]);
        let k = same_form(&phone, "edit", "/items/1", &a).unwrap();
        assert_eq!(same_form(&phone, "edit", "/items/1", &a).as_deref(), Some(k.as_str()), "같은 양식은 같은 열쇠");
        assert_ne!(same_form(&mac, "edit", "/items/1", &a).as_deref(), Some(k.as_str()), "다른 기기");
        assert_ne!(same_form(&phone, "edit", "/items/2", &a).as_deref(), Some(k.as_str()), "다른 항목");
        assert_ne!(same_form(&phone, "edit", "/items/1", &f(&[("v", "3"), ("body", "글!")])).as_deref(), Some(k.as_str()), "다른 글");
        assert!(same_form(&phone, "edit", "/items/1", &f(&[("body", "글")])).is_none(), "판이 없으면 알아보지 않는다");
        assert!(same_form(&phone, "version_restore", "/items/1/versions/2/restore", &f(&[("cur", "5")])).is_some());
        let r = same_path(&phone, "revert_change", "/changes/1-4/revert");
        assert_eq!(same_path(&phone, "revert_change", "/changes/1-4/revert"), r, "같은 변경은 같은 열쇠");
        assert_ne!(same_path(&mac, "revert_change", "/changes/1-4/revert"), r, "다른 기기");
        assert_ne!(same_path(&phone, "revert_change", "/changes/1-5/revert"), r, "다른 판");
        let t = f(&[("op", "rename"), ("t", "가"), ("to", "나")]);
        let k = same_exact(&phone, "tag_change", "/tags/change", &t);
        assert_eq!(same_exact(&phone, "tag_change", "/tags/change", &t), k);
        assert_ne!(same_exact(&phone, "tag_change", "/tags/change", &f(&[("op", "rename"), ("t", "가"), ("to", "다")])), k);
    }

    #[test]
    fn again_forgets_sooner() {
        let once = Once::default();
        rt().block_on(async {
            assert_eq!(once.again("edit:1", "busy", || async { Ok::<u8, &str>(1) }).await, Ok(1));
            assert_eq!(once.again("edit:1", "busy", || async { Ok::<u8, &str>(2) }).await, Ok(1));
        });
        let seen = once.seen.lock().unwrap();
        let Some(Slot::Done(until, _)) = seen.get("edit:1") else { panic!("해낸 것으로 남아야 한다") };
        assert!(*until <= Instant::now() + AGAIN);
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
