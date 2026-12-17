//! MLX 배열을 소유하는 작업 스레드. 글 한 건마다 질의, 리랭커, 문서 순으로 다음 일을 고른다.
use crate::{kure::Kure, reranker::Reranker, tokens::Tokens};
use anyhow::{Result, anyhow};
use std::{collections::VecDeque, path::Path, sync::mpsc, thread, time::Duration};
use tokio::sync::oneshot;

/// 이만큼 일이 없으면 작은 질의와 리랭크를 한 번 돌린다. 16GB 맥에서 쉬는 모델은 스왑으로 밀려나
/// 다음 검색이 8초쯤 걸렸다(이어서 쓰면 2초). 가중치를 주기적으로 읽어 메모리에 붙들어 둔다.
pub const KEEP_WARM: Duration = Duration::from_secs(180);
const WARM_TEXT: &str = "깨움";
/// 리랭크는 한 걸음에 글을 이만큼 묶어 계산한다. 한 걸음이 길어지면 뒤에 온 질의가 그만큼 기다린다.
pub const RERANK_STEP: usize = 8;
/// 한 묶음의 (글 수 × 가장 긴 짝의 토큰 수) 상한. 이보다 긴 짝은 혼자 돈다. 한 건 상한(8,192)보다 작게 둬
/// 묶음 계산이 한 건 최악값보다 메모리를 더 쓰지 않게 한다.
pub const BATCH_TOKENS: usize = 4096;

/// 시험 대역을 끼우는 자리다. 실행기를 바꾸는 자리가 아니다.
pub trait Engine {
    fn document(&mut self, text: &str) -> Result<Vec<f32>>;
    fn query(&mut self, text: &str) -> Result<Vec<f32>>;
    /// 글 여러 건을 한 번에. 답은 `texts` 순서대로다.
    fn rerank(&mut self, query: &str, texts: &[String]) -> Result<Vec<f32>>;
}

/// 짧은 것부터 줄 세워 `BATCH_TOKENS` 안에서 묶는다. 길이가 비슷한 것끼리 묶여 채움 칸이 적다.
/// 돌려주는 것은 원래 자리 번호 묶음이다.
pub fn batches(lens: &[usize]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..lens.len()).collect();
    order.sort_by_key(|&i| lens[i]);
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in order {
        match out.last_mut() {
            // 짧은 것부터라 지금 것이 묶음에서 가장 길다
            Some(b) if (b.len() + 1) * lens[i] <= BATCH_TOKENS => b.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

pub struct Models {
    tokens: Tokens,
    kure: Kure,
    reranker: Reranker,
}

impl Models {
    pub fn load(dir: &Path) -> Result<Self> {
        Ok(Self {
            tokens: Tokens::load(dir)?,
            kure: Kure::load(&dir.join("kure-v3/model.safetensors"))?,
            reranker: Reranker::load(&dir.join("kure-reranker-nano/model.safetensors"))?,
        })
    }
}

impl Engine for Models {
    fn document(&mut self, text: &str) -> Result<Vec<f32>> {
        self.kure.encode(&self.tokens.document(text)?)
    }

    fn query(&mut self, text: &str) -> Result<Vec<f32>> {
        self.kure.encode(&self.tokens.query(text)?)
    }

    fn rerank(&mut self, query: &str, texts: &[String]) -> Result<Vec<f32>> {
        let pairs = texts.iter().map(|t| self.tokens.pair(query, t)).collect::<Result<Vec<_>>>()?;
        let mut out = vec![0f32; pairs.len()];
        for b in batches(&pairs.iter().map(Vec::len).collect::<Vec<_>>()) {
            let scores = self.reranker.score_batch(&b.iter().map(|&i| pairs[i].clone()).collect::<Vec<_>>())?;
            for (i, s) in b.into_iter().zip(scores) {
                out[i] = s;
            }
        }
        Ok(out)
    }
}

/// 답을 기다리는 쪽이 사라지면(클라이언트가 끊어 HTTP 처리기가 버려지면) 닫힌다.
type Reply<T> = oneshot::Sender<Result<Vec<T>>>;

struct Job<T> {
    query: String,
    texts: VecDeque<String>,
    done: Vec<T>,
    reply: Option<Reply<T>>,
}

impl<T> Job<T> {
    fn new(query: String, texts: Vec<String>, reply: Reply<T>) -> Self {
        Self { done: Vec::with_capacity(texts.len()), query, texts: texts.into(), reply: Some(reply) }
    }

    fn answer(&mut self, got: Result<Vec<T>>) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(got);
        }
    }

    /// 글을 `n` 건까지 처리하고, 이 일이 끝났으면 답한 뒤 참을 돌려준다. 기다리는 쪽이 이미 떠났으면 남은 글을
    /// 계산하지 않고 바로 끝낸다. 시간이 다 돼 끊긴 검색의 리랭크가 다음 검색 앞을 막지 않게 한다.
    fn step(&mut self, n: usize, run: impl FnOnce(&str, &[String]) -> Result<Vec<T>>) -> bool {
        if self.reply.as_ref().is_none_or(oneshot::Sender::is_closed) {
            return true;
        }
        let texts: Vec<String> = self.texts.drain(..n.min(self.texts.len())).collect();
        match run(&self.query, &texts) {
            Err(e) => {
                self.answer(Err(e));
                true
            }
            Ok(v) if v.len() != texts.len() => {
                self.answer(Err(anyhow!("답 {}개, 글 {}개", v.len(), texts.len())));
                true
            }
            Ok(v) => {
                self.done.extend(v);
                let finished = self.texts.is_empty();
                if finished {
                    let done = std::mem::take(&mut self.done);
                    self.answer(Ok(done));
                }
                finished
            }
        }
    }
}

enum Request {
    Documents(Job<Vec<f32>>),
    Query(Job<Vec<f32>>),
    Rerank(Job<f32>),
}

#[derive(Default)]
struct Queues {
    queries: VecDeque<Job<Vec<f32>>>,
    reranks: VecDeque<Job<f32>>,
    documents: VecDeque<Job<Vec<f32>>>,
}

impl Queues {
    fn is_empty(&self) -> bool {
        self.queries.is_empty() && self.reranks.is_empty() && self.documents.is_empty()
    }

    fn push(&mut self, r: Request) {
        match r {
            Request::Query(j) => self.queries.push_back(j),
            Request::Rerank(j) => self.reranks.push_back(j),
            Request::Documents(j) => self.documents.push_back(j),
        }
    }

    fn step<E: Engine>(&mut self, engine: &mut E) {
        if let Some(j) = self.queries.front_mut() {
            if j.step(1, |_, t| Ok(vec![engine.query(&t[0])?])) {
                self.queries.pop_front();
            }
        } else if let Some(j) = self.reranks.front_mut() {
            if j.step(RERANK_STEP, |q, t| engine.rerank(q, t)) {
                self.reranks.pop_front();
            }
        } else if let Some(j) = self.documents.front_mut()
            && j.step(1, |_, t| Ok(vec![engine.document(&t[0])?]))
        {
            self.documents.pop_front();
        }
    }
}

fn run<E: Engine>(mut engine: E, rx: mpsc::Receiver<Request>, idle: Option<Duration>) {
    let mut queues = Queues::default();
    loop {
        if queues.is_empty() {
            let got = match idle {
                Some(d) => rx.recv_timeout(d),
                None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            match got {
                Ok(r) => queues.push(r),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // 깨우기가 실패해도 다음 요청은 받는다
                    let _ = engine.query(WARM_TEXT);
                    let _ = engine.rerank(WARM_TEXT, &[WARM_TEXT.to_owned()]);
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        while let Ok(r) = rx.try_recv() {
            queues.push(r);
        }
        queues.step(&mut engine);
    }
}

#[derive(Clone)]
pub struct Worker {
    tx: mpsc::Sender<Request>,
}

impl Worker {
    /// MLX 배열은 스레드를 넘지 못하므로 모델을 작업 스레드 안에서 만든다. 다 읽을 때까지 기다린다.
    pub fn spawn<E: Engine + 'static>(make: impl FnOnce() -> Result<E> + Send + 'static) -> Result<Self> {
        Self::spawn_warm(make, None)
    }

    /// `idle` 이 있으면 그만큼 일이 없을 때마다 모델을 깨운다.
    pub fn spawn_warm<E: Engine + 'static>(make: impl FnOnce() -> Result<E> + Send + 'static, idle: Option<Duration>) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        thread::spawn(move || match make() {
            Ok(engine) => {
                let _ = ready.send(Ok(()));
                run(engine, rx, idle);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        });
        started.recv().map_err(|_| anyhow!("모델 스레드가 시작하지 못했습니다"))??;
        Ok(Self { tx })
    }

    /// 이 future 를 버리면 답 통로가 닫히고, 작업 스레드는 남은 글을 건너뛴다.
    async fn call<T>(&self, empty: bool, make: impl FnOnce(Reply<T>) -> Request) -> Result<Vec<T>> {
        if empty {
            return Ok(vec![]);
        }
        let (reply, answer) = oneshot::channel();
        self.tx.send(make(reply)).map_err(|_| anyhow!("모델 스레드가 끝났습니다"))?;
        answer.await.map_err(|_| anyhow!("모델 스레드가 끝났습니다"))?
    }

    pub async fn documents(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        self.call(texts.is_empty(), |r| Request::Documents(Job::new(String::new(), texts, r))).await
    }

    pub async fn query(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        self.call(texts.is_empty(), |r| Request::Query(Job::new(String::new(), texts, r))).await
    }

    pub async fn rerank(&self, query: String, texts: Vec<String>) -> Result<Vec<f32>> {
        self.call(texts.is_empty(), |r| Request::Rerank(Job::new(query, texts, r))).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;
    use std::{
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<String>>>);
    impl Log {
        fn push(&self, s: &str) {
            self.0.lock().unwrap().push(s.into());
        }
        fn items(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
        fn position(&self, s: &str) -> usize {
            self.items().iter().position(|x| x == s).unwrap()
        }
    }

    struct Fake {
        log: Log,
        each: Duration,
    }
    impl Engine for Fake {
        fn document(&mut self, text: &str) -> Result<Vec<f32>> {
            thread::sleep(self.each);
            if text == "깨짐" {
                bail!("계산 실패");
            }
            self.log.push("document");
            Ok(vec![1.0])
        }
        fn query(&mut self, _text: &str) -> Result<Vec<f32>> {
            self.log.push("query");
            Ok(vec![2.0])
        }
        fn rerank(&mut self, _query: &str, texts: &[String]) -> Result<Vec<f32>> {
            self.log.push("rerank");
            Ok(texts.iter().map(|t| t.len() as f32).collect())
        }
    }

    /// 시험은 스레드에서 부르므로 작은 런타임으로 기다린다.
    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(f)
    }

    fn worker(each: Duration) -> (Worker, Log) {
        let log = Log::default();
        let l = log.clone();
        (Worker::spawn(move || Ok(Fake { log: l, each })).unwrap(), log)
    }

    fn bundle(w: &Worker, n: usize) -> thread::JoinHandle<Result<Vec<Vec<f32>>>> {
        let w = w.clone();
        thread::spawn(move || block(w.documents(vec!["글".to_string(); n])))
    }

    fn wait_started(log: &Log) {
        let t = Instant::now();
        while log.items().is_empty() {
            assert!(t.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn query_overtakes_document_bundle() {
        let (w, log) = worker(Duration::from_millis(50));
        let job = bundle(&w, 20);
        wait_started(&log);
        assert_eq!(block(w.query(vec!["질의".into()])).unwrap(), vec![vec![2.0]]);
        assert!(log.position("query") < 3, "{:?}", log.items());
        assert_eq!(job.join().unwrap().unwrap().len(), 20);
    }

    #[test]
    fn rerank_overtakes_document_bundle() {
        let (w, log) = worker(Duration::from_millis(50));
        let job = bundle(&w, 20);
        wait_started(&log);
        assert_eq!(block(w.rerank("질의".into(), vec!["글".into(), "글".into()])).unwrap(), vec![3.0, 3.0]);
        assert!(log.position("rerank") < 3, "{:?}", log.items());
        job.join().unwrap().unwrap();
    }

    /// 리랭크는 한 걸음에 RERANK_STEP 건씩 묶어 부르고, 답은 보낸 순서 그대로 이어 붙인다.
    #[test]
    fn rerank_runs_in_steps_and_keeps_order() {
        let (w, log) = worker(Duration::ZERO);
        let texts: Vec<String> = (0..RERANK_STEP * 2 + 3).map(|i| "가".repeat(i % 5 + 1)).collect();
        let want: Vec<f32> = texts.iter().map(|t| t.len() as f32).collect();
        assert_eq!(block(w.rerank("q".into(), texts)).unwrap(), want);
        assert_eq!(log.items(), ["rerank"; 3]);
    }

    /// 묶음은 짧은 것부터, (글 수 × 가장 긴 길이) 가 BATCH_TOKENS 안. 넘는 것은 혼자. 모든 자리가 한 번씩 나온다.
    #[test]
    fn batches_group_short_pairs_within_budget() {
        let lens = [300, 10, BATCH_TOKENS + 1, 20, 1000, 15, 1000, 1000, 1000, 1000];
        let got = batches(&lens);
        assert_eq!(got[0], [1, 5, 3, 0]);
        for b in &got {
            let longest = b.iter().map(|&i| lens[i]).max().unwrap();
            assert!(b.len() == 1 || b.len() * longest <= BATCH_TOKENS, "{b:?}");
        }
        assert_eq!(got.last().unwrap(), &[2]);
        let mut all: Vec<usize> = got.concat();
        all.sort();
        assert_eq!(all, (0..lens.len()).collect::<Vec<_>>());
        assert!(batches(&[]).is_empty());
    }

    #[test]
    fn one_failure_fails_only_that_request() {
        let (w, _) = worker(Duration::ZERO);
        assert!(block(w.documents(vec!["정상".into(), "깨짐".into(), "정상".into()])).is_err());
        assert_eq!(block(w.documents(vec!["정상".into()])).unwrap().len(), 1);
    }

    #[test]
    fn empty_requests_answer_empty() {
        let (w, _) = worker(Duration::ZERO);
        assert!(block(w.documents(vec![])).unwrap().is_empty());
        assert!(block(w.rerank("q".into(), vec![])).unwrap().is_empty());
    }

    /// 기다리던 쪽이 떠나면(HTTP 처리기가 버려지면) 남은 글을 계산하지 않고, 뒤 요청은 그대로 받는다.
    #[test]
    fn abandoned_request_stops_early() {
        let (w, log) = worker(Duration::from_millis(30));
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).build().unwrap();
        let w2 = w.clone();
        let task = rt.spawn(async move { w2.documents(vec!["글".to_string(); 40]).await });
        wait_started(&log);
        task.abort();
        thread::sleep(Duration::from_millis(150));
        let stopped = log.items().len();
        thread::sleep(Duration::from_millis(150));
        assert_eq!(log.items().len(), stopped, "버린 뒤에도 계산이 이어졌다: {:?}", log.items().len());
        assert!(stopped < 40, "{stopped}");
        assert_eq!(block(w.query(vec!["질의".into()])).unwrap(), vec![vec![2.0]]);
    }

    /// 쉬는 동안 모델이 메모리에서 밀려나면 다음 검색이 몇 초 늦다. 일이 없으면 작은 질의와 리랭크를 돌려 붙들어 둔다.
    #[test]
    fn idle_worker_keeps_models_warm() {
        let log = Log::default();
        let l = log.clone();
        let _w = Worker::spawn_warm(move || Ok(Fake { log: l, each: Duration::ZERO }), Some(Duration::from_millis(20))).unwrap();
        thread::sleep(Duration::from_millis(200));
        let seen = log.items();
        assert!(seen.len() >= 4 && seen[..2] == ["query", "rerank"], "{seen:?}");
        assert!(!seen.contains(&"document".to_owned()), "문서 계산은 깨우는 데 쓰지 않는다: {seen:?}");
    }

    #[test]
    fn plain_spawn_does_nothing_while_idle() {
        let (_w, log) = worker(Duration::ZERO);
        thread::sleep(Duration::from_millis(100));
        assert!(log.items().is_empty(), "{:?}", log.items());
    }

    #[test]
    fn load_failure_is_reported() {
        assert!(Worker::spawn(|| -> Result<Fake> { bail!("모델 없음") }).is_err());
    }
}
