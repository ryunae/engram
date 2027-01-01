//! 바깥 모듈과 엔그램이 주고받는 약속. 봉투와 종류마다의 칸, 검사만 있다. 연결 등록부, 저장, HTTP 는 쓰는 쪽이 한다.
//!
//! # 봉투
//! 모든 메시지는 [CloudEvents 1.0](https://github.com/cloudevents/spec/blob/v1.0.2/cloudevents/spec.md) 의 JSON 한 덩어리다.
//! `specversion`("1.0"), `id`, `source`, `type`, `time` 이 모두 있어야 하고 내용은 `data` 에 든다. CloudEvents 에서는 `time` 과
//! `data` 가 선택이지만 아는 종류에는 꼭 있어야 한다. 보낸 곳은 토큰으로 정하고 `source` 는 그것과 같은지만 본다.
//!
//! # 종류([`Kind`])
//! | 이름 | 방향 | 내용 |
//! |---|---|---|
//! | `context.read.v1` | 론도가 엔그램에서 읽음 | [`ContextRead`] |
//! | `work.result.v1` | 론도가 엔그램으로 보냄 | [`WorkResult`] |
//! | `draft.put.v1` | 엔그램이 리베레토로 보냄 | [`DraftPut`] |
//! | `posts.read.v1` | 엔그램이 리베레토에서 읽음 | [`PostsRead`] |
//! | `board.read.v1` | 엔그램이 론도 작업실에서 읽음 | [`BoardRead`] |
//!
//! 읽기는 봉투를 쓰지 않는다. `context.read.v1` 은 지금 운영 중인 `GET /brief`(물음 `repo=주인/이름`, 없어도 됨)의 답이 그대로
//! v1 이다. 그래서 론도는 고치지 않아도 된다. `posts.read.v1` 은 보내기와 같은 연결 주소의 `GET` 이고 묻는 법과 답의 칸은
//! `src/posts.rs` 머리말에 있다([`PostsRead`]). `board.read.v1` 은 작업실의 토큰 없는 `GET` 이고 칸은 `src/board.rs` 머리말에 있다
//! ([`BoardRead`]). 론도는 이것으로 작업 목록을 내놓고 엔그램에 보내지 않는다(`work.result.v1` 은 쓰지 않지만 지우지 않는다).
//! 읽기의 이름은 연결마다 무엇을 허락했는지 적는 데 쓴다.
//!
//! PM 의 길(`/pm/projects`, `/pm/project`, `/pm/timeline`, `/pm/record`)은 종류로 세지 않는다. PM 이 엔그램의 HTTP 를 바로 부르는 것이고 모양은
//! `src/pm.rs` 머리말과 `contract/pm/` 에 있다([`PmRecord`]).
//!
//! # 판
//! 꼭 있지 않아도 되는 칸을 더하거나 검사를 느슨하게 하는 것은 같은 판이다. 칸을 빼거나, 뜻을 바꾸거나, 꼭 있어야 하는 칸을
//! 더하거나, 검사를 조이면 새 판(`v2`)이고 옮기는 동안 둘 다 받는다. 나중에 조일 수 없으니 처음 검사는 좁게 잡았다.
//!
//! # 받는 쪽의 답
//! | 답 | 언제 |
//! |---|---|
//! | 200 `{"state":"accepted"}` | 처리함 |
//! | 200 `{"state":"same"}` | 같은 `source` 와 `id`, 같은 내용이 또 옴. 다시 처리하지 않음 |
//! | 200 `{"state":"old"}` | `draft.put` 의 `rev` 가 이미 받은 것보다 크지 않음. 덮어쓰지 않음 |
//! | 200 `{"state":"held"}` | `draft.put` 을 받았지만 그쪽에서 사람이 고친 글이 있어, 덮지 않고 곁에 둠 |
//! | 202 `{"state":"parked"}` | 모르는 종류. 원문만 보관 |
//! | 404 `connection_off` | 연결이 꺼짐. 메시지를 읽기 전에 답한다 |
//! | 그 밖 | [`Code`] 마다의 상태와 `{"error","field","detail"}` |
//!
//! `draft.put` 의 200 답에는 `url` 을 더할 수 있다. 사람이 초안을 마무리할 화면의 https 주소다. 앞의 답을 놓치고 다시 보냈을 때도
//! 알 수 있게 `same`, `old`, `held` 에도 싣는다. 보낸 쪽은 [`Answer`] 로 읽는다. 등록해 둔 주소 밖의 `url` 은 버린다.
//!
//! 읽기에 401·403 을 답하면 론도는 일을 멈추고 사용자에게 묻는다. 꺼진 연결은 꼭 404 로 답한다.
//!
//! 보낸 쪽은 [`next`] 로 다음 할 일을 정한다. 보관함의 글은 처리기가 생길 때까지 실행하지 않고, 검색과 봇 읽기에도 내지 않는다.
//!
//! # 새 종류 더하기
//! [`Kind`] 에 하나, [`Body`] 에 하나를 더하고 빌드가 멈추는 자리를 채운 뒤 `contract/` 에 예시를 둔다. 쓸 모듈이 생길 때만 더한다.

mod board;
mod cells;
mod kinds;
mod pm;
mod posts;
mod receive;
mod send;

pub use board::{BOARD_MAX, BOARD_TYPE, BoardJob, BoardRead, JOBS_MOST, JobGroup, is_job, is_pr};
pub use kinds::{Body, ContextRead, DraftPut, Kind, Memory, Way, WorkResult};
pub use pm::{PmRecord, PmWaiting, RECORD_BODY, RECORD_KEY, RECORD_MAX, RECORD_TITLE, RecordKind, WAITING_MAX};
pub use posts::{POSTS_MAX, POSTS_MOST, Post, PostState, PostsRead};
pub use receive::{Code, KEEP_MAX, MAX, Received, Refusal, What, receive, repeat};
pub use send::{Answer, Message, Next, State, WAITS, next};
