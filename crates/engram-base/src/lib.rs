//! 화면(`engram-statuspage`)과 곁 서비스(복원 점검 `engram-restore`, 일정 구독 `engram-ics`)가 함께 쓰는 조각.
//! 옛 화면 크레이트를 지워도 남아야 하는 것만 둔다: 값 다루기(`v`), 날짜(`date`), 시간대(`zone`), 설정(`cfg`), 장애 기록(`incidents`),
//! 본문의 그림·파일을 내는 규칙(`media`, 새 화면 `engram-web` 도 쓴다).

pub mod cfg;
pub mod date;
pub mod incidents;
pub mod media;
pub mod v;
pub mod zone;
