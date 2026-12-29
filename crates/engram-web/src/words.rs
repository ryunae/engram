//! 화면 글자를 한 곳에. 화면, .md, .json 의 사람이 읽는 글은 모두 여기서 온다(시험 `words_use_keyboard_chars_only`).
//! 키보드로 칠 수 있는 글자만 쓴다: 칸 구분은 ` | `, 줄임은 `...`, 화살표는 `->`, 이름을 감쌀 때는 `'이름'`.

use jiff::civil::{Date, Weekday};

pub const APP: &str = "엔그램";
/// 홈 화면 앱 이름(아이콘 아래)과 긴 이름. 옛 화면 앱(Engram)과 나란히 두어도 헷갈리지 않게 「새」를 붙인다.
pub const APP_HOME: &str = "새 엔그램";
pub const APP_HOME_NAME: &str = "엔그램 새 화면";
pub const LANG: &str = "ko";

// 탭과 위 막대
pub const TAB_NOW: &str = "지금";
pub const TAB_STARS: &str = "별자리";
pub const TAB_BOTS: &str = "봇";
pub const TAB_EVENTS: &str = "일정";
pub const TAB_NOTES: &str = "노트";
pub const SOON: &str = "준비 중";
pub const OLD_SCREEN: &str = "옛 화면";
/// 장애 띠의 「외 N건」 앞뒤. 머리 글(「시스템 확인 필요」)과 줄은 옛 화면과 같은 크레이트(`engram-band`)가 정한다.
pub const BAND_MORE_A: &str = "외 ";
pub const BAND_MORE_B: &str = "건";
/// 옛 화면에서 여는 것(`/old`).
pub const OLD_TITLE: &str = "아직 옛 화면에 있는 것";
pub const MAIN_NAV: &str = "화면";
pub const SKIP: &str = "본문으로";

// 지금 선
pub const NOW_TITLE: &str = "지금";
pub const NOW_LABEL: &str = "지금";
pub const SEC_PAST: &str = "지난 것";
pub const SEC_SCORE: &str = "오늘 흐름";
pub const SEC_WAITING: &str = "나를 기다리는 것";
pub const SEC_TODAY: &str = "오늘 안에";
pub const SEC_AHEAD: &str = "앞으로";
// 할 일 다 보기(`/tasks`)
pub const TASKS_TITLE: &str = "할 일";
pub const SEC_TASKS_LATE: &str = "밀린 일";
pub const SEC_TASKS_TODAY: &str = "오늘";
pub const SEC_TASKS_AHEAD: &str = "날짜 있는 할 일";
pub const SEC_TASKS_AHEAD_NOTE: &str = "내일부터";
pub const SEC_TASKS_UNDATED: &str = "날짜 없는 할 일";
pub const SEC_TASKS_DONE: &str = "오늘 끝낸 일";
pub const EMPTY_TASKS_LATE: &str = "밀린 일이 없습니다";
pub const EMPTY_TASKS_TODAY: &str = "오늘 할 일이 없습니다";
pub const EMPTY_TASKS_AHEAD: &str = "날짜를 정한 할 일이 없습니다";
pub const EMPTY_TASKS_UNDATED: &str = "날짜 없는 할 일이 없습니다";
pub const EMPTY_TASKS_DONE: &str = "오늘 끝낸 일이 없습니다";
// 일정(`/events`)
pub const EVENTS_TITLE: &str = "일정";
pub const CAL_MONTH: &str = "월";
pub const CAL_WEEK: &str = "주";
pub const CAL_DAYS: &str = "3일";
pub const CAL_VIEWS: &str = "보기";
pub const CAL_PREV: &str = "이전";
pub const CAL_NEXT: &str = "다음";
pub const CAL_TODAY: &str = "오늘";
pub const CAL_LIST: &str = "날짜별 일정";
pub const CAL_ADD_LABEL: &str = "일정 추가";
pub const CAL_ADD: &str = "추가";
pub const CAL_ADD_PLACEHOLDER: &str = "15:00 회의";
pub const CAL_ADD_EXAMPLE: &str = "회의";
pub const CAL_DAY_EMPTY: &str = "일정 없음";
pub const CAL_EMPTY: &str = "이 기간에 일정이 없습니다";
pub const YESTERDAY: &str = "어제";
pub const TODAY: &str = "오늘";
pub const TOMORROW: &str = "내일";
pub const LATER_TODAY: &str = "오늘 남은 일정";
pub const SOMEDAY: &str = "언젠가";
pub const EMPTY_PAST: &str = "아직 지난 일이 없습니다";
pub const EMPTY_WAITING: &str = "기다리는 것이 없습니다";
pub const EMPTY_TODAY: &str = "오늘 남은 할 일이 없습니다";
pub const EMPTY_AHEAD: &str = "다가오는 일정이 없습니다";
pub const SEC_LIVE: &str = "봇이 하는 중";
pub const EMPTY_LIVE: &str = "지금 하는 봇이 없습니다";
pub const LIVE_ENDED: &str = "한 시간 안에 끝남";

// 넓은 화면(1200 이상)의 가운데 칸
pub const DETAIL_TOP: &str = "맨 위 기다림";
pub const DETAIL_ITEM: &str = "고른 항목";
pub const DETAIL_PROPOSAL: &str = "고른 제안";
pub const DETAIL_EMPTY: &str = "왼쪽에서 줄을 누르면 여기서 보고 고칩니다";
pub const DETAIL_CLOSE: &str = "지금으로";
pub const DETAIL_NOTE: &str = "고른 노트";
pub const DETAIL_LIST: &str = "목록으로";
pub const DETAIL_TASK: &str = "고른 할 일";
pub const DETAIL_PIECE: &str = "고른 글";
pub const DETAIL_FOUND: &str = "고른 것";

// 봇 화면
pub const BOTS_TITLE: &str = "봇";
pub const BOT_LIVE: &str = "하는 중";
pub const BOT_WAITING: &str = "나를 기다림";
pub const BOT_RESTING: &str = "쉬는 중";
pub const BOT_SETS: &str = "최근 묶음";
pub const BOT_MORE: &str = "이 봇 7일 보기";
pub const BOTS_BACK: &str = "봇 모두";
pub const EMPTY_BOTS: &str = "최근 7일 동안 쓴 봇이 없습니다";
pub const EMPTY_SETS: &str = "최근 7일 동안 남긴 묶음이 없습니다";
pub const BOT_RULE: &str = "노트 본문은 고치지 않고 여백 제안으로 남깁니다. 쓴 것은 묶음으로 남고 사람은 7일 안에 묶음째 되돌릴 수 있습니다. 종류별 권한 표(바로, 물어봄, 안 됨)는 다음 판에 엽니다.";
pub const MODULES_TITLE: &str = "안쪽 모듈";
pub const MODULES_NOTE: &str = "엔그램 안에서 도는 모듈. 설정 파일의 [modules] enabled 가 정합니다";
pub const MODULE_ON: &str = "켜짐";
pub const MODULE_OFF: &str = "꺼짐";

// 연결(바깥 모듈)과 모듈 화면
pub const LINKS_TITLE: &str = "연결";
/// 폰 아래 막대에 모듈 칸이 다 들지 않을 때 연결 화면으로 가는 칸.
pub const MENU_MORE: &str = "모듈";
pub const RONDO: &str = "론도";
pub const RONDO_ROLE: &str = "개발 일을 맡아 진행";
pub const LIBRETTO: &str = "리베레토";
pub const LIBRETTO_ROLE: &str = "글을 밖으로 공개";
pub const LINK_ON: &str = "켜짐";
pub const LINK_WAITING: &str = "연결 전";
pub const LINK_OFF: &str = "꺼짐";
pub const LINK_UNKNOWN: &str = "모름";
pub const LINK_SETTINGS: &str = "연결 설정";
pub const F_OUT: &str = "나가는 것";
pub const F_OUT_IF: &str = "켜면 나갈 것";
pub const F_IN: &str = "들어오는 것";
pub const F_TOKEN: &str = "토큰";
pub const F_LAST: &str = "마지막 읽음";
pub const F_AT: &str = "바꾼 때";
pub const F_DOOR: &str = "받는 문";
pub const NONE_YET: &str = "아직 없음";
pub const NONE: &str = "없음";
pub const RONDO_OUT: &str = "론도 태그를 단 확정 기억";
pub const RONDO_IN: &str = "작업 목록";
/// 바깥 모듈 카드의 규칙 풀이를 접은 줄.
pub const LINK_RULE: &str = "연결 규칙";
pub const RONDO_RULE: &str = "론도 태그를 단 확정 기억만 갑니다(프로젝트 전용 기억은 그 저장소일 때만). 민감 태그와 숨긴 영역은 빠집니다. 끄면 다음 부름부터 막고, 이미 넘어간 글은 돌아오지 않습니다. 작업 목록은 켜져 있을 때만 작업실에서 읽고, 켠 뒤에 끝난 일만 할 일에 한 줄로 붙습니다. 승인은 작업실에서 합니다.";
pub const LIBRETTO_OUT: &str = "노트에서 직접 보낸 글만";
pub const LIBRETTO_IN: &str = "받았다는 답, 글 목록(상태, 읽음)";
pub const LIBRETTO_RULE: &str = "켜도 저절로 나가는 글은 없습니다. 노트에서 보낼 글을 확인하고 누른 글만 초안으로 가고, 보낸 뒤 글의 원본은 리베레토입니다. 민감 태그, 숨긴 영역의 노트, 엔그램 안쪽 주소는 나가지 않습니다. 끄면 기다리던 보내기도 멈추고, 다시 켜도 저절로 나가지 않습니다. 글 목록은 켜져 있을 때만 읽어 오고, 리베레토 화면이나 보낸 노트를 열 때, 노트를 보낸 뒤, 그리고 한 시간마다 읽습니다.";
pub const NOT_ENABLED: &str = "설정 파일의 [modules] enabled 에 없어 켤 수 없습니다";
pub const RONDO_MEMS: &str = "론도가 읽는 기억";
pub const F_BOARD: &str = "작업 목록";
pub const BOARD_ME: &str = "나를 기다림";
pub const BOARD_ON: &str = "하는 중";
pub const BOARD_DONE: &str = "끝남";
pub const BOARD_ME_EMPTY: &str = "기다리는 일이 없습니다";
pub const BOARD_ON_EMPTY: &str = "하는 일이 없습니다";
pub const BOARD_DONE_EMPTY: &str = "끝낸 일이 없습니다";
pub const BOARD_UNREACHABLE: &str = "작업실에 닿지 않습니다";
pub const BOARD_BLOCKED: &str = "맥이 폴더를 막아 작업실이 읽지 못합니다";
pub const BOARD_READING: &str = "작업 목록을 읽는 중입니다";
pub const BOARD_NONE: &str = "아직 작업 목록을 읽지 못했습니다";
pub const BOARD_UNSET: &str = "설정 파일에 작업실 주소([rondo] board)가 없어 작업 목록을 읽지 않습니다";
pub const SEC_TASKS_RONDO: &str = "론도가 끝낸 일";

/// 작업실 답을 받지 않은 까닭 코드가 틀린 답인가(엔그램이 약속과 달라 버림).
fn board_bad(code: &str) -> bool {
    matches!(code, "bad_data" | "bad_json" | "too_large")
}

/// 작업 목록을 못 읽은 까닭 한 마디. 503 은 맥이 폴더를 막은 것, 틀린 답은 어긋난 칸, 나머지는 닿지 않음과 상태 코드.
pub fn board_why(code: &str, status: Option<u16>, detail: Option<&str>) -> String {
    match (status, detail) {
        (Some(503), _) => BOARD_BLOCKED.to_owned(),
        _ if board_bad(code) => match detail {
            Some(d) => format!("작업실 답이 약속과 달라 받지 않았습니다({d})"),
            None => "작업실 답이 약속과 달라 받지 않았습니다".to_owned(),
        },
        (Some(n), _) if n > 0 => format!("{BOARD_UNREACHABLE}(상태 {n})"),
        _ => BOARD_UNREACHABLE.to_owned(),
    }
}

/// 「론도」 칸의 못 읽음 알림. 마지막으로 읽은 목록이 있으면 그 때를 붙인다.
pub fn board_failed(why: &str, read_at: Option<&str>) -> String {
    match read_at {
        Some(at) => format!("{why}. 아래는 마지막으로 읽은 목록입니다(읽은 때 {at})."),
        None => format!("{why}."),
    }
}

/// 연결 카드의 작업 목록 칸(`3개 | 17:30에 읽음`, 못 읽었으면 그 까닭). 론도 화면의 머리(`head`)는 아래 알림이 까닭을
/// 말하니 마지막으로 읽은 목록만 적는다.
pub fn board_field(b: &crate::doc::BoardHead, head: bool) -> String {
    match (&b.error, &b.read_at) {
        (Some(e), _) if !b.reading && !head => board_why(e, b.status, b.detail.as_deref()),
        (_, Some(at)) if b.me > 0 => format!("{}개, 나를 기다림 {}개 | {at}에 읽음", b.count, b.me),
        (_, Some(at)) => format!("{}개 | {at}에 읽음", b.count),
        _ if b.reading => BOARD_READING.to_owned(),
        _ => NONE_YET.to_owned(),
    }
}

/// 론도 일의 단계(`4단계`).
pub fn board_step(n: i64) -> String {
    format!("{n}단계")
}

/// 끝난 일의 PR 번호(`PR 32`).
pub fn board_pr(n: &str) -> String {
    format!("PR {n}")
}
pub const RONDO_MEMS_EMPTY: &str = "론도 태그를 단 확정 기억이 없습니다. 기억에 론도 태그를 달면 여기에 보입니다.";
pub const LINK_OFF_GO: &str = "연결에서 켜기";
pub const LINK_WAITING_GO: &str = "연결 화면";

/// 켜고 끄는 스위치 이름(`론도 연결`).
pub fn link_switch(title: &str) -> String {
    format!("{title} 연결")
}

/// 「연결」 화면 카드에서 그 모듈 화면으로 가는 길.
pub fn module_open(title: &str) -> String {
    format!("{title} 화면 열기")
}

/// 받는 문이 아직 없는 모듈의 받는 문 칸.
pub fn door_soon(title: &str) -> String {
    format!("아직 없음. {title} 프로젝트에서 정하는 중")
}

/// 토큰 칸(`1개, 2027년 12월 26일까지`). 없으면 `없음`.
pub fn tokens_text(n: usize, until: Option<&str>) -> String {
    match (n, until) {
        (0, _) => NONE.to_owned(),
        (n, Some(u)) => format!("{n}개, {u}까지"),
        (n, None) => format!("{n}개"),
    }
}

/// 꺼진 모듈 화면의 알림.
pub fn link_off_note(title: &str) -> String {
    format!(
        "{title} 연결이 꺼져 있습니다. 메뉴에서는 사라졌고 지금은 아무것도 오가지 않습니다. 쌓인 정보는 남아 있고 다시 켜면 이어서 보입니다."
    )
}

/// 켰지만 바깥 쪽이 아직 없는 모듈 화면의 알림. 무엇이 빠졌고 어떻게 만드는지.
pub fn link_waiting_note(name: &str, title: &str) -> String {
    format!(
        "켰지만 아직 연결되지 않았습니다. {title} 토큰이 없습니다. 맥미니에서 engram-token --config <설정 파일> --new {name} --scope {name} --days 366 --out <토큰 파일> 로 만들면 {title}가 다음에 부를 때 이어집니다."
    )
}

/// 설정에 없어 켤 수 없는 모듈 화면의 알림.
pub fn link_not_enabled(name: &str, title: &str) -> String {
    format!(
        "{title} 연결은 설정 파일의 [modules] enabled 에 {name} 가 있어야 켤 수 있습니다. 설정을 고친 뒤 화면 서버와 API 를 다시 켭니다."
    )
}

/// 받는 문이 아직 없는 모듈 화면의 알림.
pub fn link_soon_note(title: &str) -> String {
    format!(
        "{title} 연결은 준비 중입니다. 엔그램에 {title}와 주고받는 문이 아직 없습니다. {title} 프로젝트에서 화면과 주고받는 약속을 정하고 있습니다."
    )
}

// 리베레토로 보내기(노트 화면의 칸, 보내기 전 확인, 보낸 줄 하나, 리베레토 화면의 손볼 글과 보낸 글)
pub const LIB_SEND: &str = "리베레토로 보내기";
pub const LIB_CHECK: &str = "보낼 글 확인";
pub const LIB_SENT_ONE: &str = "보낸 글 하나";
pub const LIB_AGAIN: &str = "다시 보내기";
pub const LIB_CANCEL: &str = "보내기 취소";
pub const LIB_OPEN: &str = "리베레토에서 열기";
pub const LIB_BACK_NOTE: &str = "노트로";
pub const LIB_NOTE_OPEN: &str = "노트 열기";
pub const LIB_BACK_MODULE: &str = "리베레토 화면으로";
pub const LIB_BODY: &str = "나갈 본문";
pub const LIB_FIX: &str = "손볼 글";
pub const LIB_FIX_EMPTY: &str = "손볼 글이 없습니다.";
pub const LIB_SENT: &str = "보낸 글";
pub const LIB_SENT_NOTE: &str = "보낸 뒤 글의 원본은 리베레토입니다";
pub const LIB_SENT_EMPTY: &str = "아직 보낸 글이 없습니다. 노트 화면의 리베레토로 보내기에서 보냅니다.";
pub const LIB_AFTER: &str = "보내면 리베레토에 초안으로 들어가고, 그 뒤 글의 원본은 리베레토입니다. 엔그램 노트를 고쳐도 리베레토 글은 \
     저절로 바뀌지 않고, 고친 글은 달라진 곳을 보고 다시 보냅니다.";
pub const LIB_CANCEL_NOTE: &str = "취소해도 앞서 보낸 것이 이미 도착했을 수 있습니다.";
pub const LIB_ORIGIN: &str = "글의 원본은 리베레토";
pub const LIB_EDITED: &str = "보낸 뒤 노트를 고쳤습니다. 리베레토 글은 그대로입니다. 달라진 곳을 보고 고친 글을 다시 보낼 수 있습니다.";
pub const LIB_EDITED_SHORT: &str = "보낸 뒤 고침";
pub const LIB_RESEND: &str = "고친 글 다시 보내기";
pub const LIB_RESEND_GO: &str = "고친 글 보내기";
pub const LIB_SKIP: &str = "이번에는 안 보냄";
pub const LIB_SKIP_HINT: &str = "안 보내면 노트를 또 고칠 때까지 묻지 않습니다.";
pub const LIB_SKIPPED: &str = "이번 고침은 안 보내기로 했습니다. 노트를 또 고치면 다시 묻습니다. 지금 보내도 됩니다.";
pub const LIB_DIFF: &str = "달라진 곳";
pub const LIB_DIFF_GO: &str = "달라진 곳 보기";
pub const LIB_DIFF_ALL: &str = "글 전체";
pub const LIB_DIFF_TITLE: &str = "제목";
pub const LIB_DIFF_NONE: &str = "제목과 본문이 지난번에 보낸 글과 같습니다.";
/// 고친 글을 보내면 리베레토에서 일어나는 일(리베레토 쪽 시안의 「보내면 이렇게 됩니다」). 그 글의 지금 상태마다 다르고,
/// 상태를 모르면(목록을 아직 못 받음) 초안이어도 공개한 글이어도 맞는 말이다.
pub fn lib_resend_post(state: &str) -> &'static str {
    match state {
        "draft" => "리베레토의 초안이 고친 글로 바뀝니다. 리베레토에서 공개를 누르기 전에는 사이트에 나오지 않습니다.",
        "going" | "published" | "editing" => {
            "공개한 글은 그대로 있습니다. 리베레토에 고치는 글이 하나 생기고, 리베레토에서 공개를 눌러야 바뀝니다."
        }
        "dropped" => "리베레토에서 버린 글입니다. 보내면 초안으로 돌아옵니다. 리베레토에서 공개를 누르기 전에는 사이트에 나오지 않습니다.",
        _ => {
            "공개한 글은 그대로 있습니다. 아직 초안이면 초안이 고친 글로 바뀝니다. 어느 쪽이든 리베레토에서 공개를 눌러야 사이트에 나옵니다."
        }
    }
}
pub const LIB_RESEND_KEEP: &str =
    "리베레토에서 고친 것은 덮지 않습니다. 그사이 리베레토에서도 고쳤다면 두 글을 나란히 두고 리베레토에서 고르게 합니다.";
pub const LIB_NO_NAME: &str = "이름 없는 그림";
pub const F_SITE: &str = "보내는 곳";
pub const F_LAST_SENT: &str = "마지막 보냄";
pub const F_SENT_COUNT: &str = "보낸 글";
pub const F_FIX: &str = "손볼 글";
pub const F_NOTE: &str = "노트";
pub const F_CHARS: &str = "글자 수";
pub const F_PEOPLE: &str = "사람";
pub const F_IMAGES: &str = "빠진 그림";
pub const F_LINKS: &str = "푼 링크";
pub const F_HIDDEN: &str = "가린 링크";
pub const F_INNER: &str = "안쪽 주소";
pub const F_MARKS: &str = "확인 표시";
pub const F_LOWERED: &str = "내린 소제목";
pub const F_STATE: &str = "상태";
pub const F_TRIES: &str = "시도";
pub const F_TRIED: &str = "마지막 시도";
pub const F_NEXT: &str = "다음 시도";
pub const F_WHY: &str = "까닭";
pub const F_ANSWER: &str = "받은 답";
pub const F_SENT_AT: &str = "받은 때";
pub const F_REV: &str = "보낸 판";
pub const HAVE: &str = "있음";
pub const NOT_SET: &str = "설정에 없음";

/// 보낸 줄의 상태 글.
pub fn lib_state(state: &str) -> &'static str {
    match state {
        "sending" => "보내는 중",
        "retry" => "다시 보낼 차례",
        "off" => "꺼져서 멈춤",
        "stopped" => "멈춤",
        "done" => "보냄",
        "cancelled" => "취소함",
        _ => "모름",
    }
}

/// 리베레토가 준 답(200)의 글.
pub fn lib_answer(answer: &str) -> &'static str {
    match answer {
        "accepted" => "초안으로 받음",
        "held" => "리베레토에서 고친 글이 있어 새 글을 곁에 둠",
        "same" => "같은 글이 이미 있음",
        "old" => "더 새 글이 있어 받지 않음",
        _ => "받음",
    }
}

/// 보낸 줄이 멈춘 까닭(받는 쪽의 거절 코드와 닿지 못한 까닭). 모르는 코드는 코드를 함께 적는다.
pub fn lib_error(code: &str) -> String {
    match code {
        "bad_token" => "리베레토가 토큰을 받지 않았습니다. 양쪽에 같은 토큰을 넣었는지 봐 주세요.".to_owned(),
        "connection_off" => "리베레토 쪽 연결이 꺼져 있습니다(토큰을 아직 넣지 않았거나 리베레토에서 껐습니다).".to_owned(),
        "gave_up" => "75시간 동안 닿지 않아 멈췄습니다.".to_owned(),
        "dns" | "unreachable" | "transport" => "리베레토에 닿지 않았습니다.".to_owned(),
        "timeout" => "리베레토가 늦게 답해 기다리다 멈췄습니다.".to_owned(),
        "redirect" => "리베레토가 다른 주소로 보내려 해 따라가지 않았습니다. 설정의 url 끝에 / 가 있는지 봐 주세요.".to_owned(),
        "store_down" => "리베레토의 저장소가 잠깐 멈췄습니다.".to_owned(),
        "id_reused" => "같은 번호로 다른 글이 이미 갔습니다. 취소한 뒤 노트에서 다시 보내 주세요.".to_owned(),
        "too_large" | "body_too_large" => "글이 너무 커서 받지 않았습니다.".to_owned(),
        "" => String::new(),
        other => format!("리베레토가 받지 않았습니다 ({other})."),
    }
}

/// 보낸 줄 하나의 상태 풀이.
pub fn lib_state_note(state: &str) -> &'static str {
    match state {
        "sending" => "보내는 중입니다. 잠시 뒤 새로 열어 보세요.",
        "retry" => {
            "리베레토에 잠깐 닿지 않아 다시 보낼 차례입니다. 연결이 켜져 있는 동안 75시간까지 저절로 다시 보냅니다. 지금 다시 보내도 같은 글이 갑니다."
        }
        "off" => "연결을 끄거나 다시 켜서 멈췄습니다. 다시 켜도 저절로 나가지 않으니 보낼 글을 확인하고 다시 보내기를 누릅니다.",
        "stopped" => "리베레토가 받지 않아 멈췄습니다. 까닭을 고친 뒤 다시 보내거나 취소합니다.",
        "done" => "리베레토가 받았습니다. 글의 원본은 이제 리베레토입니다.",
        "cancelled" => "취소한 보내기입니다. 노트에서 다시 보낼 수 있습니다.",
        _ => "",
    }
}

/// 손볼 글 줄의 짧은 까닭.
pub fn lib_error_short(code: &str) -> &'static str {
    match code {
        "bad_token" => "토큰 거절",
        "connection_off" => "리베레토 쪽 꺼짐",
        "gave_up" => "75시간 지남",
        "dns" | "unreachable" | "transport" => "닿지 않음",
        "timeout" => "늦은 답",
        "redirect" => "주소 바뀜",
        "store_down" => "저장소 멈춤",
        "id_reused" => "번호 겹침",
        _ => "받지 않음",
    }
}

/// 노트 화면의 리베레토 칸 한 줄.
pub fn lib_sent_line(when: &str) -> String {
    format!("리베레토로 보냄 | {when} | {LIB_ORIGIN}")
}

pub fn lib_open_line(state: &str) -> String {
    format!("리베레토 보내기: {}", lib_state(state))
}

pub fn lib_tries(n: usize) -> String {
    format!("{n}번")
}

pub fn lib_chars(n: usize) -> String {
    format!("{n}자")
}

/// 리베레토는 `#` 을 글 제목으로 써서 본문 소제목을 `##` 부터 받는다. 나갈 글에서 한 단계씩 내린 수.
pub fn lib_lowered(n: usize) -> String {
    format!("{n}개. 리베레토는 소제목을 ## 부터 받아 한 단계씩 내렸습니다")
}

pub fn lib_marks(n: usize) -> String {
    format!("{n}곳. 리베레토에서 고치기 전에는 공개되지 않습니다")
}

pub fn lib_count(n: usize) -> String {
    format!("{n}개")
}

/// 달라진 곳 머리의 풀이. 늘 지난번에 보낸 글과 견준 것이다.
pub fn lib_diff_note(n: usize, title: bool) -> String {
    match (n, title) {
        (0, true) => "지난번에 보낸 글과 견줌, 제목만".to_owned(),
        (n, true) => format!("지난번에 보낸 글과 견줌, 제목과 {n}곳"),
        (n, false) => format!("지난번에 보낸 글과 견줌, {n}곳"),
    }
}

pub fn lib_diff_more(n: usize) -> String {
    format!("그 밖에 {n}곳이 더 달라졌습니다. 글 전체에서 봅니다.")
}

/// 켰지만 보낼 수 없는 리베레토 화면의 알림. 무엇이 빠졌는지.
pub fn libretto_waiting_note(site: bool, token: bool) -> String {
    let miss = match (site, token) {
        (false, false) => "받는 주소와 토큰 파일이 없습니다",
        (false, true) => "받는 주소가 없거나 맞지 않습니다",
        _ => "토큰 파일이 없거나 읽지 못했습니다",
    };
    format!(
        "켰지만 아직 보낼 수 없습니다. {miss}. 설정 파일의 [libretto] 에 url 과 token_file 을 적고, 같은 토큰을 리베레토에도 넣은 뒤 API 를 다시 켭니다. 순서는 README 의 리베레토 연결에 있습니다."
    )
}

// 묶음 화면
pub const SET_TITLE: &str = "묶음";
pub const SET_WHY: &str = "왜";
pub const SET_FROM: &str = "어디서";
pub const SET_ITEMS: &str = "바뀐 항목";
pub const SET_LINKS: &str = "바뀐 연결";
pub const SET_KEPT: &str = "되돌리지 않고 둔 것";
pub const SET_KEPT_NOTE: &str = "그 뒤 다른 쓰기가 같은 칸을 고쳐 두었습니다. 두 값을 보고 직접 고쳐 주세요";
pub const SET_MADE: &str = "새로 만듦";
pub const REVERTED: &str = "되돌림";
pub const SET_NOW: &str = "지금";
pub const SET_BEFORE: &str = "묶음 앞";
pub const SET_LIVE: &str = "봇이 아직 쓰는 중입니다. 되돌리면 그 뒤에 쓰는 것은 새 묶음이 됩니다.";
pub const SET_OLD: &str = "7일이 지나 되돌릴 수 없습니다.";
pub const LINK_ADD: &str = "연결 더함";
pub const LINK_REMOVE: &str = "연결 뗌";
pub const FIND_TITLE: &str = "찾기";
pub const SEAT_TITLE: &str = "기기 승인";
pub const ITEM_TITLE: &str = "항목";
pub const ITEM_SAVE: &str = "저장";
/// 거절 페이지의 친 글 양식(받지 못한 쓰기).
pub const KEPT_NOTE: &str = "친 글은 남겨 두었습니다. 다시 연결되면 저장해 주세요.";
pub const KEPT_SEND: &str = "다시 저장";
pub const ITEM_CANCEL: &str = "그만 고치기";
pub const ITEM_OPEN_OLD: &str = "옛 화면에서 열기";
pub const ITEM_TITLE_LABEL: &str = "제목";
pub const ITEM_BODY_LABEL: &str = "본문";
pub const ITEM_DAY_LABEL: &str = "날짜";
pub const ITEM_DAY_HINT: &str = "2026-12-28, 오늘, 내일처럼";
pub const ITEM_START_LABEL: &str = "시작 시각";
pub const ITEM_START_HINT: &str = "14:30처럼. 비우면 하루 종일";
pub const ITEM_END_LABEL: &str = "끝 시각";
pub const ITEM_END_HINT: &str = "15:30처럼";
pub const ITEM_END_DAY_LABEL: &str = "끝 날";
pub const ITEM_END_DAY_HINT: &str = "여러 날 일정의 마지막 날";
pub const ITEM_REPEAT_LABEL: &str = "반복";
pub const ITEM_REPEAT_HINT: &str = "매일, 평일, 매주 월 수, 격주 화, 매달 | 10번, 매년 | 2027-12-31까지처럼";
pub const ITEM_PROJECT_LABEL: &str = "프로젝트";
pub const ITEM_TAGS_LABEL: &str = "태그";
pub const ITEM_TAGS_HINT: &str = "띄어쓰기나 쉼표로 나눈다";
// 할 일·일정 자세히(화면 14)
pub const PLAN_STATUS: &str = "상태";
pub const PLAN_DAY: &str = "날짜";
pub const PLAN_TIME: &str = "시각";
pub const PLAN_REPEAT: &str = "반복";
pub const PLAN_PROJECT: &str = "프로젝트";
pub const PLAN_ASSIGNEE: &str = "담당";
pub const PLAN_WITH: &str = "사람과 장소";
pub const PLAN_BEFORE: &str = "앞일";
pub const PLAN_AFTER: &str = "뒷일";
pub const PLAN_DONE: &str = "끝남";
pub const PLAN_ALL_DAY: &str = "하루 종일";
/// 반복 일정을 한 회차(`?on=`)에서 열었을 때 그 날 줄과 제외한 날 줄.
pub const PLAN_FIRST: &str = "첫 날";
pub const PLAN_OCC: &str = "이 날";
pub const PLAN_SKIPPED: &str = "제외한 날";
/// 일정에 단 할 일, 할 일이 달린 일정.
pub const PLAN_TASKS: &str = "할 일";
pub const PLAN_EVENTS: &str = "일정";
pub const TASK_ATTACH_LABEL: &str = "할 일 추가";
pub const TASK_ATTACH: &str = "추가";
pub const TASK_ATTACH_EXAMPLE: &str = "자료 인쇄";
// 앞일과 사람, 장소 잇기(공용 잇기 양식)
pub const LINK_MORE: &str = "연결 추가";
pub const LINK_FIND: &str = "찾기";
pub const LINK_CLOSE: &str = "닫기";
pub const LINK_FIND_LABEL: &str = "이름으로 좁히기";
pub const LINK_BEFORE_TITLE: &str = "앞일 연결";
pub const LINK_BEFORE_NOTE: &str = "열린 할 일만 보입니다";
pub const LINK_WITH_TITLE: &str = "사람과 장소 연결";
pub const EMPTY_LINK_BEFORE: &str = "고를 할 일이 없습니다";
pub const EMPTY_LINK_WITH: &str = "고를 사람이나 장소가 없습니다";
pub const LINK_PERSON: &str = "사람";
pub const LINK_PLACE: &str = "장소";
pub const STATUS_DONE: &str = "끝냄";
pub const ITEM_EMPTY_BODY: &str = "본문이 없습니다.";
// 노트 손보기(2026-12-28 옛 화면 /notes/new, /item/N?old=, /tags 에서 옮김)
pub const NOTE_NEW: &str = "새 노트";
pub const VERSIONS: &str = "버전 관리";
pub const VERSIONS_EMPTY: &str = "본문을 바꾼 기록이 없습니다.";
pub const VERSION_NOW: &str = "지금";
pub const VERSION_READ: &str = "읽기";
pub const VERSION_COMPARE: &str = "지금 글과 비교";
pub const VERSION_SAME: &str = "지금 본문과 같습니다.";
pub const VERSION_THEN: &str = "그때 글";
pub const VERSION_BACK: &str = "버전 목록";
pub const VERSION_EMPTY_BODY: &str = "빈 본문입니다.";
pub const UPLOAD_LABEL: &str = "파일";
pub const UPLOAD_HINT: &str = "한 개 10MB까지. 본문 끝에 넣습니다";
/// 파일을 올리지 못했을 때(서버 답이 없을 때) 본문 칸 아래 알림.
pub const UPLOAD_FAIL: &str = "올리지 못했습니다. 잠시 뒤 다시 해 보세요.";
pub const UPLOAD_OPEN: &str = "파일 올리기";
pub const UPLOAD_CANCEL: &str = "그만 올리기";
/// 올린 그림의 설명 글(본문 마크다운 `![그림](/img/N)`, 옛 화면과 같다).
pub const UPLOAD_PIC: &str = "그림";
pub const UPLOAD_BUSY: &str = "올리는 중";
pub const TAGS: &str = "태그";
pub const TAGS_ALL: &str = "모두";
pub const TAGS_ONCE: &str = "한 번 쓴 태그";
pub const TAGS_FEW: &str = "4번 이하";
pub const TAGS_EMPTY: &str = "붙은 태그가 없습니다.";
pub const TAG_OP: &str = "작업";
pub const TAG_MERGE: &str = "합치기";
pub const TAG_RENAME: &str = "이름 바꾸기";
pub const TAG_DELETE: &str = "지우기";
pub const TAG_TARGET: &str = "새 이름";
pub const TAG_PREVIEW: &str = "미리 보기";
pub const TAG_PICKED: &str = "고른 태그";
pub const TAG_PICK: &str = "바꿀 태그";
pub const TAG_PROTECTED: &str = "보호";
pub const TAG_OPS: &str = "최근 작업";
pub const TAG_ALIASES: &str = "합친 이름";
pub const TAG_UNDONE: &str = "되돌림";
pub const TAG_NOTES: &str = "노트";
pub const TAG_TASKS: &str = "할 일";
pub const TAG_EVENTS: &str = "일정";
// 노트 목록(2026-12-29 옛 화면 /notes 에서 옮김)
pub const NOTES_TITLE: &str = "노트";
pub const NOTES_FIND: &str = "노트 찾기";
pub const NOTES_WHO: &str = "쓴 사람";
pub const NOTES_MINE: &str = "내 글";
pub const NOTES_BOT: &str = "봇 글";
pub const NOTES_ALL: &str = "전체";
pub const NOTES_SORT: &str = "정렬";
pub const NOTES_SORT_MADE: &str = "만든 순";
/// 찾는 중의 기본 정렬(잘 맞는 순서).
pub const NOTES_SORT_HIT: &str = "관련 순";
pub const NOTES_SORT_EDITED: &str = "최근 고친 순";
pub const NOTES_SORT_TITLE: &str = "제목순";
pub const NOTES_SORT_LINKS: &str = "연결 많은 순";
pub const NOTES_FILTER: &str = "거르기";
pub const NOTES_TAGS: &str = "태그";
pub const NOTES_AREA: &str = "별";
pub const NOTES_AREA_ALL: &str = "모든 별";
pub const NOTES_PROJECT: &str = "프로젝트";
pub const NOTES_PROJECT_ALL: &str = "모든 프로젝트";
/// 사는 곳도 영역도 없는 노트(옛 화면 나무의 「정리 안 됨」).
pub const NOTES_LOOSE: &str = "정리 안 됨";
pub const NOTES_TYPE: &str = "틀";
pub const NOTES_TYPE_ALL: &str = "모든 틀";
pub const NOTES_FROM: &str = "시작일";
pub const NOTES_TO: &str = "종료일";
pub const NOTES_CLEAR: &str = "모두 지우기";
/// 오늘 노트(그날 노트)와 최근 연 노트를 담은 묶음 이름. 둘 다 있을 때만 안에 아래 두 이름을 단다.
pub const NOTES_NEAR: &str = "최근 노트";
pub const NOTES_RECENT: &str = "최근 연 노트";
pub const NOTES_TODAY: &str = "오늘 노트";
pub const NOTES_BROKEN: &str = "끊긴 링크";
pub const NOTES_NO_DAY: &str = "날짜 없음";
pub const NOTES_EMPTY: &str = "노트가 없습니다.";
pub const NOTES_EMPTY_FOUND: &str = "맞는 노트가 없습니다.";
pub const NOTES_BAD_DAY: &str = "날짜는 2026-12-29 처럼 적어 주세요.";

// 노트 틀(/types, 2026-12-29 옛 화면에서 옮김)
pub const TY_TITLE: &str = "틀";
pub const TY_NEW: &str = "새 틀";
pub const TY_NAME: &str = "이름";
pub const TY_EMPTY: &str = "틀이 없습니다.";
pub const TY_PROPS: &str = "칸";
pub const TY_PROPS_NONE: &str = "칸이 없습니다.";
pub const TY_LOCKED: &str = "여기서 고치지 않는 틀입니다.";
pub const TY_ADD: &str = "칸 추가";
pub const TY_FORMAT: &str = "종류";
pub const TY_OPTIONS: &str = "선택지";
pub const TY_OPTIONS_HINT: &str = "고르기 종류만, 쉼표로 나눔";
pub const TY_REQUIRED_PICK: &str = "꼭 채우는 칸";
pub const TY_REQUIRED: &str = "꼭 채움";
pub const TY_HIDDEN: &str = "숨김";
pub const TY_LABEL: &str = "보이는 이름";
pub const TY_OPTION: &str = "새 선택지";
pub const TY_BODY: &str = "본문 틀";
pub const TY_BODY_SET: &str = "있음";
pub const TY_BODY_ON: &str = "본문 틀 있음";
pub const TY_BODY_HINT: &str =
    "이 틀로 본문 없이 만든 노트에 채웁니다. {{date}} 날짜, {{weekday}} 요일, {{time}} 시각, {{title}} 제목. 비우면 뗍니다.";
pub const TY_TEXT: &str = "글";
pub const TY_DATE: &str = "날짜";
pub const TY_NUMBER: &str = "숫자";
pub const TY_SELECT: &str = "고르기";
pub const TY_MULTI: &str = "여러 개 고르기";
pub const TY_URL: &str = "주소";
pub const TY_REF: &str = "연결";
pub const TY_CHECK: &str = "체크";
pub const ACT_TYPE_NEW: &str = "만들기";
pub const ACT_TYPE_PROP: &str = "칸 추가";
pub const ACT_TYPE_OPTION: &str = "선택지 추가";
pub const ACT_TYPE_LABEL: &str = "이름 바꾸기";
pub const ACT_TYPE_BODY: &str = "본문 틀 저장";

/// 틀 종류(노트가 아닌 틀만 둘째 줄에 적는다).
pub fn ty_kind(kind: &str) -> &str {
    match kind {
        "note" => "노트",
        "task" => "할 일",
        "event" => "일정",
        "project" => "프로젝트",
        k => k,
    }
}

pub fn ty_props(n: usize) -> String {
    format!("칸 {n}개")
}

pub fn ty_did(code: &str) -> &'static str {
    match code {
        "type_made" => "틀을 만들었습니다.",
        "type_prop_added" => "칸을 넣었습니다.",
        "type_option_added" => "선택지를 넣었습니다.",
        "type_label_saved" => "이름을 바꿨습니다.",
        "type_body_saved" => "본문 틀을 저장했습니다.",
        _ => "저장했습니다.",
    }
}

/// 틀 쓰기의 거절 글. 틀만의 까닭이 아니면 공용 글이다.
pub fn ty_say(code: &str) -> &'static str {
    match code {
        "type_taken" => "같은 이름의 틀이 있습니다.",
        "type_bad_name" => "이름은 1~40자이고 다른 칸과 겹치지 않아야 합니다.",
        "type_bad_format" => "칸 종류를 골라 주세요.",
        "type_bad_options" => "고르기 종류는 선택지가 있어야 하고(30개까지), 다른 종류는 선택지를 받지 않습니다.",
        "type_bad_prop" => "그 칸이 없거나 선택지를 더할 수 없는 칸입니다.",
        "type_bad_option" => "선택지가 비었거나 이미 있거나 30개를 넘습니다.",
        "type_bad_label" => "이름은 1~40자이고 다른 칸과 겹치지 않아야 합니다.",
        "type_locked" => "여기서 고치지 않는 틀입니다.",
        "type_in_use" => "이 틀을 쓰는 노트와 맞지 않아 바꾸지 않았습니다.",
        "invalid_type" => "틀 모양이 맞지 않아 바꾸지 않았습니다.",
        "too_long" => "본문 틀은 40000자까지 받습니다.",
        c => reason(c),
    }
}

// 루틴(2026-12-29 옛 화면 /routines 에서 옮김, 별자리 안)
pub const RT_TITLE: &str = "루틴";
pub const RT_TODAY: &str = "오늘";
pub const RT_TODAY_EMPTY: &str = "오늘 할 루틴이 없습니다.";
pub const RT_ALL: &str = "모든 루틴";
pub const RT_EMPTY: &str = "루틴이 없습니다.";
pub const RT_NEW: &str = "새 루틴";
pub const RT_NAME: &str = "이름";
pub const RT_DAYS_LABEL: &str = "요일";
/// 요일 한 글자(1 월요일 ~ 7 일요일).
pub const RT_DAYS: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
pub const RT_EVERY: &str = "매일";
pub const RT_PAUSED: &str = "쉬는 중";
pub const RT_FREE: &str = "쉬는 날";
pub const RT_CHECK: &str = "했음";
pub const RT_UNCHECK: &str = "했음 풀기";
/// 했음을 풀 때 그날 노트에 남는 글(옛 화면과 같다).
pub const RT_UNCHECK_LOG: &str = "체크 풀기";
pub const ACT_RT_CHECK: &str = "했음";
pub const ACT_RT_ADD: &str = "추가";
pub const ACT_RT_SET: &str = "저장";
pub const ACT_RT_PAUSE: &str = "쉬기";
pub const ACT_RT_RESUME: &str = "다시 하기";

pub fn rt_did(code: &str) -> &'static str {
    match code {
        "routine_checked" => "했음으로 표시했습니다.",
        "routine_unchecked" => "했음 표시를 풀었습니다.",
        "routine_added" => "루틴을 추가했습니다.",
        "routine_paused" => "쉬는 루틴으로 바꿨습니다.",
        "routine_resumed" => "루틴을 다시 합니다.",
        _ => "저장했습니다.",
    }
}

/// 루틴 쓰기의 거절 글. 루틴만의 까닭이 아니면 공용 글이다.
pub fn rt_say(code: &str) -> &'static str {
    match code {
        "routine_exists" => "같은 이름의 루틴이 있습니다.",
        "routine_gone" => "없는 루틴입니다. 화면을 새로 열어 주세요.",
        "routine_no_days" => "요일을 하나 이상 골라 주세요.",
        "routine_bad_name" => "이름은 1~40자입니다.",
        "routine_same" => "바뀐 것이 없습니다.",
        "routine_bad" => "보낸 값이 맞지 않아 바꾸지 않았습니다.",
        c => reason(c),
    }
}

// 프로젝트(2026-12-29 옛 화면 「분류」의 프로젝트, 거래처, 저장소와 프로젝트 페이지에서 옮김)
pub const PJ_TITLE: &str = "프로젝트";
pub const PJ_KIND_PROJECT: &str = "프로젝트";
pub const PJ_KIND_CLIENT: &str = "거래처";
pub const PJ_KIND_REPO: &str = "저장소";
pub const PJ_KINDS: &str = "프로젝트 종류";
pub const PJ_NEW_PROJECT: &str = "새 프로젝트 이름";
pub const PJ_NEW_CLIENT: &str = "새 거래처 이름";
pub const PJ_NEW_REPO: &str = "새 저장소 이름";
pub const PJ_REVIEW: &str = "검토할 프로젝트";
pub const PJ_NO_STAR: &str = "별 없음";
pub const PJ_PAUSED: &str = "보류";
pub const PJ_ENDED: &str = "완료, 보관";
pub const PJ_EMPTY_PROJECT: &str = "진행 중인 프로젝트가 없습니다";
pub const PJ_EMPTY_CLIENT: &str = "진행 중인 거래처가 없습니다";
pub const PJ_EMPTY_REPO: &str = "진행 중인 저장소가 없습니다";
pub const PJ_STATUS: &str = "상태";
pub const PJ_DUE: &str = "마감";
pub const PJ_DUE_HINT: &str = "2027-01-15처럼. 비우면 마감 없음";
pub const PJ_TYPE: &str = "양식";
pub const PJ_ALIASES: &str = "별칭";
pub const PJ_PARENT: &str = "상위";
pub const PJ_PARENT_NONE: &str = "상위 없음";
pub const PJ_REPOS: &str = "저장소";
pub const PJ_REPOS_HINT: &str = "owner/name, 쉼표로 여러 개";
pub const PJ_SUMMARY: &str = "요약";
pub const PJ_NAME: &str = "이름";
pub const PJ_STAR: &str = "별";
pub const PJ_STAR_MORE: &str = "별 더 붙이기";
pub const PJ_LOG: &str = "작업일지";
pub const PJ_EDIT_OPEN: &str = "고치기";
pub const PJ_LOG_OPEN: &str = "작업일지 남기기";
pub const PJ_CANCEL: &str = "그만두기";
pub const PJ_DROPPED: &str = "그만둠";
pub const SEC_PJ_CHILDREN: &str = "하위 프로젝트";
pub const SEC_PJ_TASKS: &str = "할 일";
pub const SEC_PJ_EVENTS: &str = "일정";
pub const SEC_PJ_NOTES: &str = "노트";
pub const SEC_PJ_LOGS: &str = "작업일지";
pub const SEC_PJ_SAID: &str = "언급된 글";
pub const SEC_PJ_NEWEST: &str = "새것부터";
pub const SEC_STAR_PROJECTS: &str = "프로젝트";
pub const PJ_DONE_FOLD: &str = "끝낸 일";
pub const PJ_CHANGES: &str = "변경 기록";
pub const PJ_TASKS_EMPTY: &str = "할 일이 없습니다";
pub const PJ_EMPTY_ROWS: &str = "없습니다";
pub const DETAIL_PROJECT: &str = "고른 프로젝트";
pub const CAP_PROJECT_PLACEHOLDER: &str = "이 프로젝트에 할 일 적기";
pub const ACT_PJ_NEW: &str = "만들기";
pub const ACT_PJ_SET: &str = "저장";
pub const ACT_PJ_LOG: &str = "남기기";
pub const ACT_PJ_KEEP: &str = "계속";
pub const ACT_PJ_STAGE: &str = "단계 바꾸기";
pub const ACT_PJ_HOLD: &str = "보류";
pub const ACT_PJ_FINISH: &str = "완료";
pub const ACT_PJ_RESUME: &str = "다시 진행";
/// 「계속」이 남기는 작업일지 한 줄(옛 화면과 같은 글).
pub const PJ_KEEP_NOTE: &str = "검토: 계속 진행";

pub fn pj_open(n: usize) -> String {
    format!("남은 일 {n}")
}

pub fn pj_blocked(n: usize) -> String {
    format!("막힘 {n}")
}

pub fn pj_done(n: usize) -> String {
    format!("완료 {n}")
}

pub fn pj_due(day: &str) -> String {
    format!("마감 {day}")
}

pub fn pj_last(when: &str) -> String {
    format!("마지막 기록 {when}")
}

/// 검토할 프로젝트 카드의 머리(`14일 넘게 기록 없음`).
pub fn pj_quiet(days: i32) -> String {
    format!("{days}일째 기록 없음")
}

pub fn pj_changes(n: usize, full: bool) -> String {
    if full { format!("최근 {n}") } else { n.to_string() }
}

/// 마감 칸(`2027년 1월 15일, 17일 남음`, `12월 31일, 오늘 마감`, `12월 20일, 9일 지남`).
pub fn pj_due_left(day: &str, left: i32) -> String {
    match left {
        0 => format!("{day}, 오늘 마감"),
        n if n > 0 => format!("{day}, {n}일 남음"),
        n => format!("{day}, {}일 지남", -n),
    }
}

/// 변경 기록 줄의 바뀐 칸 이름.
pub fn pj_field(key: &str) -> &'static str {
    match key {
        "title" => "이름",
        "status" => "상태",
        "day" => "마감",
        "body" => "요약",
        "props" => "칸",
        "type" => "양식",
        "aliases" => "별칭",
        "parent" => "상위",
        "area" => "별 붙임",
        "area_removed" => "별 뗌",
        _ => "",
    }
}

pub const PJ_MADE: &str = "만듦";
pub const PJ_FIXED: &str = "고침";
pub const PJ_TASK_DONE: &str = "끝냄";

pub fn pj_did(code: &str) -> &'static str {
    match code {
        "project_made" => "만들었습니다.",
        "project_logged" => "작업일지를 남겼습니다.",
        "project_kept" => "계속 진행으로 남겼습니다.",
        "project_held" => "보류로 바꿨습니다.",
        "project_finished" => "완료로 바꿨습니다.",
        "project_resumed" => "다시 진행합니다.",
        _ => "저장했습니다.",
    }
}

/// 프로젝트 쓰기의 거절 글. 프로젝트만의 까닭이 아니면 공용 글이다.
pub fn pj_say(code: &str) -> &'static str {
    match code {
        "project_bad_name" => "이름은 1~120자입니다.",
        "project_name_taken" => "같은 이름(별칭)을 쓰는 것이 있습니다. 다른 이름을 써 주세요.",
        "project_same" => "바뀐 것이 없습니다.",
        "project_bad_due" => "마감은 2027-01-15처럼 적어 주세요.",
        "project_bad_repos" => "저장소는 owner/name 꼴로 적어 주세요.",
        "project_bad_star" => "그 별에는 붙일 수 없습니다.",
        "project_bad_parent" => "그 상위로는 옮길 수 없습니다.",
        "project_no_stage" => "이 양식에는 그 단계가 없습니다.",
        "project_empty_log" => "작업일지 글이 비었습니다.",
        "project_bad" => "보낸 값이 맞지 않아 바꾸지 않았습니다.",
        "project_gone" => "없는 프로젝트입니다.",
        c => reason(c),
    }
}

// 사람과 장소(2026-12-29 옛 화면 「사람과 장소」와 사람, 장소 페이지에서 옮김)
pub const WHO_TITLE: &str = "사람";
pub const WHO_KINDS: &str = "사람 종류";
pub const WHO_NEW_PERSON: &str = "새 사람 이름";
pub const WHO_NEW_PLACE: &str = "새 장소 이름";
pub const WHO_EMPTY_PERSON: &str = "사람이 없습니다";
pub const WHO_EMPTY_PLACE: &str = "장소가 없습니다";
pub const WHO_KEPT: &str = "보관";
pub const WHO_ORG: &str = "소속";
pub const WHO_MEMO: &str = "메모";
pub const WHO_NO_ORG: &str = "소속 없음";
pub const WHO_ORG_CLIENTS: &str = "거래처";
pub const WHO_ORG_PROJECTS: &str = "프로젝트";
pub const SEC_WHO_TASKS: &str = "이어진 할 일";
pub const SEC_WHO_EVENTS: &str = "이어진 일정";
pub const SEC_WHO_NOTES: &str = "이어진 노트";
pub const DETAIL_PERSON: &str = "고른 사람";
pub const CAP_PERSON_PLACEHOLDER: &str = "이 사람과 이어진 할 일 적기";
pub const CAP_PLACE_PLACEHOLDER: &str = "이 장소와 이어진 할 일 적기";
pub const ACT_WHO_NEW: &str = "만들기";
pub const ACT_WHO_SET: &str = "저장";
pub const ACT_WHO_STAGE: &str = "보관 바꾸기";
pub const ACT_WHO_KEEP: &str = "보관";
pub const ACT_WHO_RESUME: &str = "다시 활성";

pub fn who_open(n: usize) -> String {
    format!("열린 일 {n}")
}

pub fn who_last(when: &str) -> String {
    format!("마지막 이어진 날 {when}")
}

pub fn who_did(code: &str) -> &'static str {
    match code {
        "who_made" => "만들었습니다.",
        "who_kept" => "보관했습니다.",
        "who_resumed" => "다시 활성으로 바꿨습니다.",
        _ => "저장했습니다.",
    }
}

/// 사람, 장소 쓰기의 거절 글. 사람만의 까닭이 아니면 공용 글이다.
pub fn who_say(code: &str) -> &'static str {
    match code {
        "who_bad_name" => "이름은 1~120자입니다.",
        "who_name_taken" => "같은 이름(별칭)을 쓰는 것이 있습니다. 다른 이름을 써 주세요.",
        "who_same" => "바뀐 것이 없습니다.",
        "who_bad_org" => "그 소속으로는 고를 수 없습니다.",
        "who_bad" => "보낸 값이 맞지 않아 바꾸지 않았습니다.",
        "who_gone" => "없는 사람이나 장소입니다.",
        c => reason(c),
    }
}

// 인박스(2026-12-29 옛 화면에서 옮김)
pub const INBOX_TITLE: &str = "인박스";
pub const INBOX_DONE: &str = "끝낸 일";
pub const INBOX_DROPPED: &str = "그만둔 일";
pub const INBOX_EMPTY: &str = "인박스가 비었습니다";
pub const INBOX_DONE_EMPTY: &str = "끝낸 일이 없습니다";
pub const INBOX_DROPPED_EMPTY: &str = "그만둔 일이 없습니다";

// 주간 리뷰(2026-12-29 옛 화면에서 옮김)
pub const RV_TITLE: &str = "주간 리뷰";
pub const RV_DONE: &str = "끝낸 일";
pub const RV_LATE: &str = "밀린 일";
pub const RV_RETRO: &str = "회고";
pub const RV_DONE_EMPTY: &str = "이 주에 끝낸 일이 없습니다";
pub const RV_LATE_EMPTY: &str = "밀린 일이 없습니다";
pub const RV_RETRO_EMPTY: &str = "이 주에 쓴 회고가 없습니다";
pub const RV_PREV: &str = "지난주";
pub const RV_NEXT: &str = "다음 주";
pub const RV_THIS: &str = "이번 주";
pub const RV_WRITE: &str = "회고 쓰기";
pub const RV_ALL_RETRO: &str = "모든 회고";
pub const RV_PROJECTS: &str = "검토할 프로젝트";

// 노트 파일 가져오기(2026-12-29 옛 화면에서 옮김)
pub const NI_TITLE: &str = "파일 가져오기";
pub const NI_FILES: &str = "파일";
pub const NI_GOT: &str = "가져온 노트";
pub const NI_LEFT: &str = "건너뛴 파일";
pub const NI_HAD: &str = "이미 있음";
pub const NI_GONE: &str = "휴지통에 있음";
pub const NI_UNSENT: &str = "보내지 못함";
pub const ACT_NOTE_IMPORT: &str = "가져오기";

pub fn ni_hint(files: usize, chars: usize) -> String {
    format!(".md, .txt {files}개까지, 한 파일 {chars}자까지")
}

/// 건너뛴 파일의 까닭.
pub fn ni_why(code: &str) -> &'static str {
    match code {
        "not_text" => "글 파일 아님",
        "too_long" => "너무 긺",
        "unreadable" => "읽지 못함",
        "secret" => "비밀번호처럼 보이는 글",
        "bad_text" => "저장할 수 없는 글자",
        "key_reused" => "앞서 보낸 글과 겹침",
        _ => "건너뜀",
    }
}

/// 가져오기를 받지 않은 까닭(양식째 거절).
pub fn ni_say(code: &str) -> String {
    match code {
        "files_none" => "가져올 파일을 골라 주세요. 빈 파일은 넣지 않습니다.".to_owned(),
        "files_many" => format!("한 번에 {}개까지 가져옵니다.", crate::note_import::FILES_MAX),
        "files_big" => "한 번에 보내는 파일이 너무 큽니다. 나눠서 가져와 주세요.".to_owned(),
        c => reason(c).to_owned(),
    }
}

/// 가져온 결과 한 줄. `stop` 은 중간에 멈춘 까닭이다.
pub fn ni_done(made: usize, had: usize, gone: usize, left: usize, stop: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    if made > 0 {
        out.push(format!("{made}개를 노트로 만들었습니다."));
    }
    if had > 0 {
        out.push(format!("{had}개는 이미 있어 그대로 뒀습니다."));
    }
    if gone > 0 {
        out.push(format!("{gone}개는 휴지통에 있어 다시 만들지 않았습니다."));
    }
    if left > 0 {
        out.push(format!("{left}개는 건너뛰었습니다."));
    }
    if let Some(c) = stop {
        out.push(reason(c).to_owned());
    }
    if out.is_empty() {
        out.push("가져온 파일이 없습니다.".to_owned());
    }
    out.join(" ")
}

pub fn notes_links(n: usize) -> String {
    format!("연결 {n}")
}

pub fn notes_edited(day: &str) -> String {
    format!("고침 {day}")
}

/// 끊긴 링크 줄의 부른 노트 수(보인 것 뒤에 남은 수).
pub fn notes_broken_rest(n: usize) -> String {
    format!("외 {n}")
}
pub const ITEM_DROPPED: &str = "그만둠";

// 제안 하나(화면 11)와 항목 여백
pub const PROPOSAL_TITLE: &str = "제안";
pub const PROPOSAL_WHY: &str = "까닭";
pub const PROPOSAL_CHANGE: &str = "바뀔 값";
pub const PROPOSAL_ITEM: &str = "대상";
pub const PROPOSAL_FIELD: &str = "칸";
pub const PROPOSAL_DEL: &str = "지울 글";
pub const PROPOSAL_INS: &str = "넣을 글";
pub const YES: &str = "예";
pub const NO: &str = "아니오";
pub const PROPOSAL_NOW: &str = "지금";
pub const PROPOSAL_NEXT: &str = "바뀐 뒤";
pub const PROPOSAL_FIX: &str = "고쳐서";
pub const PROPOSAL_FIX_SAVE: &str = "고쳐서 받아들이기";
pub const PROPOSAL_FIX_CANCEL: &str = "그만 고치기";
pub const PROPOSAL_ADD_LABEL: &str = "더할 태그";
pub const PROPOSAL_REMOVE_LABEL: &str = "뺄 태그";
pub const PROPOSAL_TAGS_HINT: &str = "띄어 써서 여럿. 예: 여행 2026";
pub const PROPOSAL_REPLACE_LABEL: &str = "바꿀 글";
pub const PROPOSAL_LATER_UNTIL: &str = "내일 아침 8시에 다시 보입니다.";
pub const PROPOSAL_MEMORY: &str = "기억 제안";
pub const MARGIN_TITLE: &str = "봇 제안";
pub const MARGIN_OPEN: &str = "자세히";

/// 제안의 묻는 글(종류마다).
pub fn proposal_ask(kind: &str) -> &'static str {
    match kind {
        "memory" => "이 기억을 받아들일까요?",
        "tags" => "태그를 바꿀까요?",
        "text" => "본문 한 곳을 바꿀까요?",
        "change" => "칸을 바꿀까요?",
        "split" => "이 별을 나눌까요?",
        _ => "이 제안을 받아들일까요?",
    }
}

/// 끝난 제안의 한 줄.
pub fn proposal_state(status: &str) -> &'static str {
    match status {
        "accepted" => "받아들인 제안입니다.",
        "rejected" => "그대로 둔 제안입니다.",
        _ => "이제 고를 수 없는 제안입니다. 대상이 그사이 바뀌었거나 그만뒀습니다.",
    }
}

pub fn tag_add(t: &str) -> String {
    format!("#{t} 더하기")
}

pub fn tag_remove(t: &str) -> String {
    format!("#{t} 빼기")
}

pub fn text_change(replace: &str) -> String {
    format!("본문 고치기: {}", clip(replace, 80))
}
pub const SEAT_LINK: &str = "이 기기 승인 받기";
pub const SEAT_START: &str =
    "이 기기는 보기만입니다. 사람 기기(폰, 아이패드, 맥북)의 새 화면에서 승인하면 30일 동안 이 기기에서도 고칠 수 있습니다.";
pub const SEAT_ASK: &str = "승인 요청";
pub const SEAT_WAITING: &str = "사람 기기의 새 화면에서 이 숫자를 넣어 주세요. 5분 안에 넣어야 합니다.";
pub const SEAT_APPROVED: &str = "승인됐습니다. 승인 확인을 눌러 주세요.";
pub const SEAT_AGAIN: &str = "아직 승인되지 않았습니다. 사람 기기에서 숫자를 넣은 뒤 다시 눌러 주세요.";
pub const SEAT_FINISH: &str = "승인 확인";
pub const SEAT_APPROVE_NOTE: &str =
    "다른 기기가 승인을 기다립니다. 그 화면에 보이는 숫자 여섯 자리를 넣어 주세요. 내가 요청한 것이 아니면 넣지 마세요.";
pub const SEAT_APPROVE: &str = "승인";
pub const SEAT_CODE_LABEL: &str = "승인 숫자 여섯 자리";
pub const SEC_FOUND: &str = "찾은 것";
pub const EMPTY_FOUND: &str = "찾은 것이 없습니다";
/// 빈 찾기와 잘못 쓴 거르기에는 거르기 꼴(옛 화면 찾기와 같다)을 함께 보인다.
pub const EMPTY_FIND_ASK: &str =
    "찾을 낱말을 적어 주세요. 거르기: tag:태그 area:별이름 kind:task after:2026-12-01 before:2027-01-01 -뺄낱말";
pub const EMPTY_FIND_BAD: &str =
    "거르기를 읽지 못했습니다. 쓰는 꼴: tag:태그 area:별이름 kind:task after:2026-12-01 before:2027-01-01 -뺄낱말";
pub const EMPTY_FIND_AREA: &str = "그 이름의 별이 없습니다";
pub const FIND_LABEL: &str = "찾는 말";
pub const FIND_PLACEHOLDER: &str = "할 일, 노트, 일정 찾기";
pub const FIND_BUTTON: &str = "찾기";
pub const FIND_NOW: &str = "지금 찾는 말";
pub const FIND_ALL: &str = "전체";
pub const SEC_NEAR: &str = "뜻이 비슷한 것";
pub const EMPTY_NEAR: &str = "뜻이 비슷한 것이 없습니다";
/// 한 번에 다 보이는 찾은 것의 끝. 더 좁히라고 말한다.
pub const FIND_CAP: &str = "1000개까지 보입니다. 낱말이나 거르기로 좁혀 주세요";
/// 찾은 것 맨 아래 묶음 이름(끝내거나 그만둔 할 일).
pub fn find_closed(done: usize, dropped: usize) -> String {
    match (done, dropped) {
        (d, 0) => format!("끝낸 일 {d}"),
        (0, x) => format!("그만둔 일 {x}"),
        (d, x) => format!("끝낸 일 {d} | 그만둔 일 {x}"),
    }
}
pub const ME: &str = "나";
pub const BLOCKED: &str = "막힘";
pub const ALL_DAY: &str = "종일";
pub const SCORE_AXIS: [&str; 5] = ["0시", "6시", "12시", "18시", "24시"];

// 항목 종류
pub const KIND_TASK: &str = "할 일";
pub const KIND_TASK_DONE: &str = "끝낸 할 일";
pub const KIND_NOTE: &str = "노트";
pub const KIND_LOG: &str = "작업일지";
pub const KIND_EVENT: &str = "일정";
pub const KIND_PROPOSAL: &str = "제안";
pub const KIND_CHANGES: &str = "봇이 바꾼 것";
pub const KIND_HISTORY: &str = "바꾼 것";
pub const KIND_STAR: &str = "별";
pub const KIND_PROJECT: &str = "프로젝트";
pub const KIND_SCREEN: &str = "옛 화면";

// 동작 단추
pub const ACT_WRITE: &str = "적기";
pub const ACT_EDIT: &str = "고치기";
/// 되풀이 일정의 한 날을 연 화면의 고치기(모든 날을 고친다). 그 날의 「이 날만 수정」과 견준다.
pub const ACT_EDIT_ALL_DAYS: &str = "모든 날 수정";
pub const ACT_STAR_ADD: &str = "별 붙이기";
pub const ACT_STAR_MOVE: &str = "별 고치기";
pub const ACT_STAR_FIX: &str = "고치기";
pub const ACT_STAR_MAKE: &str = "별 만들기";
pub const ACT_STAR_MERGE: &str = "별 합치기";
pub const ACT_STAR_RENAME: &str = "이름 바꾸기";
pub const ACT_STAR_DELETE: &str = "별 지우기";
pub const ACT_STAR_PIN: &str = "고정";
pub const ACT_STAR_UNPIN: &str = "고정 풀기";
pub const ACT_STAR_SPLIT: &str = "나누기";
pub const ACT_STAR_SKIP: &str = "넘기기";
pub const ACT_TASK_DONE: &str = "끝내기";
pub const ACT_TASK_DROP: &str = "그만두기";
pub const ACT_TASK_REOPEN: &str = "다시 열기";
pub const ACT_ITEM_TRASH: &str = "휴지통으로";
pub const ACT_ITEM_RESTORE: &str = "되살리기";
pub const ACT_LINK_ADD: &str = "연결";
pub const ACT_LINK_REMOVE: &str = "떼기";
pub const ACT_EVENT_SKIP: &str = "이 날만 제외";
pub const ACT_EVENT_UNSKIP: &str = "복원";
pub const ACT_EVENT_DETACH: &str = "이 날만 수정";
pub const ACT_TASK_ATTACH: &str = "할 일 추가";
pub const ACT_NOTE_NEW: &str = "노트 만들기";
pub const ACT_VERSION_RESTORE: &str = "이 버전으로 되돌리기";
pub const ACT_FILE_ADD: &str = "파일 넣기";
pub const ACT_ITEM_FILE: &str = "파일 올리기";
pub const ACT_TAG_CHANGE: &str = "태그 바꾸기";
pub const ACT_TAG_UNDO: &str = "되돌리기";
pub const ACT_DELEGATE: &str = "맡기기";
pub const ACT_PROPOSE: &str = "제안하기";
pub const ACT_ACCEPT: &str = "받아들이기";
pub const ACT_REJECT: &str = "그대로 두기";
pub const ACT_LATER: &str = "나중에";
pub const ACT_REVERT: &str = "되돌리기";
pub const ACT_REVERT_SET: &str = "묶음 되돌리기";
pub const ACT_BOT_TRUST: &str = "권한 바꾸기";
pub const ACT_MODULE: &str = "연결 켜고 끄기";

// .md·.json 의 동작 설명
pub const MD_ACTIONS: &str = "동작";
pub const MD_ACTIONS_NOTE: &str = "사람만인 동작은 봇 토큰이면 403 human_only 다. ready 가 false 면 아직 501 not_built 다.";
pub const WHO_HUMAN: &str = "사람만";
pub const WHO_BOTH: &str = "사람, 봇";
pub const WHO_BOT: &str = "봇만";
pub const LIMIT_NO_NOTE_BODY: &str = "봇은 노트 본문을 고치지 못하고 여백 제안으로 남긴다";
pub const LIMIT_SUGGEST_ONLY: &str = "봇은 제안만 한다";
pub const LIMIT_OWN_ONLY: &str = "봇은 자기가 한 것만";
pub const NOT_READY: &str = "아직 없음";

// 알림과 거절
pub const FAIL_TITLE: &str = "열 수 없습니다";
// 잠금·오류·오프라인(화면 31)
pub const FAIL_LOCK: &str = "이 기기에서는 보기만 됩니다";
pub const FAIL_MISSING: &str = "찾는 것이 없습니다";
pub const FAIL_DOWN: &str = "엔그램에 닿지 않습니다";
pub const FAIL_OTHER: &str = "하지 못했습니다";
pub const GO_RETRY: &str = "다시 열기";
pub const GO_NEW_ITEM: &str = "새 화면에서 열기";
pub const GO_NOW: &str = "지금으로";
pub const GO_FIND: &str = "찾기";
pub const OFFLINE_NET: &str = "서버에 닿지 않습니다";
pub const OFFLINE_API: &str = "엔그램이 답하지 않습니다";
pub const OFFLINE_LAST: &str = "마지막으로 읽은 때";
pub const OFFLINE_HINT: &str = "다시 닿으면 저절로 고쳐집니다.";
pub const OFFLINE_HELD: &str = "보내지 않았습니다. 친 글은 그대로 있습니다.";

/// API 에 닿지 않은 화면이 다시 열어 보는 때.
pub fn fail_retry(secs: u32) -> String {
    format!("{secs}초마다 다시 열어 봅니다.")
}
pub const NOT_BUILT_TITLE: &str = "아직 없는 동작";
pub const NOT_BUILT: &str = "새 화면에는 아직 이 동작을 만들지 않았습니다.";
pub const USE_OLD: &str = "옛 화면에서 하세요";
pub const BACK_NOW: &str = "지금으로";

// 입력 칸
pub const CAP_LABEL: &str = "적기와 찾기";
pub const CAP_PLACEHOLDER: &str = "할 일 적기, ?찾기";
pub const CAP_NO_DAY: &str = "날짜 없음";
pub const CAP_NOT_YET: &str = "다음 판에 엽니다";
pub const CAP_FIND: &str = "찾기";
pub const CAP_DELEGATE: &str = "맡기기";
pub const KIND_MEMORY: &str = "기억";
pub const KIND_MEAL: &str = "식단";
pub const DAY_AFTER: &str = "모레";
pub const READ_ONLY: &str = "보기만";
pub const LOCAL_READ_ONLY: &str = "이 맥 안에서는 고치지 않습니다. 사람 기기에서 고쳐 주세요.";
pub const DEVICE_READ_ONLY: &str = "사람 기기로 확인하지 못한 기기입니다.";
pub const CK_DONE: &str = "끝내기";

/// 거절 까닭(영문 코드)의 사람 말. 코드는 .json 과 같은 것을 그대로 함께 보인다.
pub fn reason(code: &str) -> &'static str {
    match code {
        "bad_host" => "이 주소 이름으로는 열 수 없습니다.",
        "bad_origin" => "다른 곳에서 보낸 요청이라 받지 않았습니다.",
        "proxied_local" => "이 문은 이 맥 안에서만 엽니다.",
        "not_served" => "tailnet 기기에서 HTTPS 로 열어 주세요.",
        "bad_token" => "토큰이 맞지 않습니다.",
        "token_scope" => "이 토큰으로는 볼 수 없는 내용입니다.",
        "human_only" => "사람만 할 수 있는 동작입니다. 봇은 제안으로 남겨 주세요.",
        "bot_only" => "봇이 하는 동작입니다.",
        "device_read_only" => "이 기기에서는 보기만 됩니다. 사람 기기 목록(human_devices)에 있는 기기에서 고쳐 주세요.",
        "local_read_only" => {
            "이 맥 안에서는 보기만 됩니다. 이 맥에서는 봇도 같은 계정으로 돌아 사람과 가를 수 없습니다. 사람 기기에서 고치거나, 봇이면 토큰을 붙여 주세요."
        }
        "bad_form" => "보낸 칸이 틀렸습니다.",
        "empty_text" => "적을 글이 없습니다.",
        "who_gone" => "없는 사람이나 장소입니다.",
        "too_long" => "글이 너무 깁니다. 긴 글은 노트로 적어 주세요.",
        "seat_off" => "기기 승인이 꺼져 있습니다. 설정 [web] seat_key 를 넣으면 켜집니다.",
        "bot_no_seat" => "봇은 토큰으로 씁니다. 기기 승인은 사람 화면만 받습니다.",
        "seat_already" => "이 기기는 이미 고칠 수 있습니다.",
        "seat_approve_device" => "승인은 등록된 사람 기기에서만 합니다.",
        "pair_unknown" => "맞는 승인 요청이 없습니다. 숫자를 다시 보거나 그 기기에서 새로 요청해 주세요.",
        "meal_needs_slot" => "식단은 끼니를 함께 적어 주세요. 예: 식단 점심 비빔밥",
        "meal_slot_unknown" => "식단 틀에 없는 끼니입니다. 아침, 점심, 저녁 가운데 하나로 적어 주세요.",
        "meal_same" => "그 끼니에 이미 같은 것이 적혀 있습니다.",
        "too_many_proposals" => "확인을 기다리는 기억 제안이 너무 많습니다. 먼저 정리해 주세요.",
        "delegate_not_built" => "맡기기는 다음 판에 엽니다.",
        "key_reused" => "이 칸에서 이미 다른 글을 넣었습니다. 화면을 새로 열고 다시 적어 주세요.",
        "not_task" => "할 일이 아닙니다.",
        "empty_title" => "제목이 비었습니다.",
        "body_long" => "본문이 길어 이 화면에서는 고치지 않습니다. 옛 화면에서 고쳐 주세요.",
        "bot_note_body" => "봇은 노트 본문을 고치지 않습니다. 여백 제안으로 남겨 주세요.",
        "bad_day" => "날짜를 읽지 못했습니다. 2026-12-28 이나 오늘, 내일처럼 적어 주세요.",
        "bad_time" => "시각을 읽지 못했습니다. 14:30 처럼 적어 주세요.",
        "event_needs_day" => "일정은 날짜가 있어야 합니다.",
        "bad_repeat" => "반복을 읽지 못했습니다. 매주 월 수, 매달 | 10번 처럼 적어 주세요.",
        "unknown_project" => "그런 이름의 프로젝트가 없습니다.",
        "bad_range" => "끝이 시작보다 앞섭니다. 끝 날이나 끝 시각을 고쳐 주세요.",
        "bad_field" => "틀에 맞지 않는 칸 값입니다.",
        "bad_change" => "이 항목은 그렇게 바꿀 수 없습니다.",
        "not_open" => "이미 끝냈거나 그만둔 할 일입니다.",
        "not_closed" => "끝냈거나 그만둔 할 일만 다시 엽니다.",
        "not_trashable" => "노트, 작업일지, 일정만 휴지통으로 보냅니다.",
        "in_trash" => "이미 휴지통에 있습니다.",
        "not_in_trash" => "휴지통에 있는 것만 되살립니다.",
        "too_many_tags" => "태그는 20개까지 붙입니다.",
        "tag_too_long" => "태그 하나는 40자까지입니다.",
        "link_cycle" => "서로 기다리게 되어 연결하지 않았습니다. 앞일의 앞일을 먼저 봐 주세요.",
        "invalid_link" => "연결할 수 없는 항목입니다. 앞일은 할 일, 함께하는 것은 사람이나 장소만 연결합니다.",
        "link_self" => "자기 자신과는 연결하지 않습니다.",
        "not_linkable" => "앞일은 할 일에, 사람과 장소는 할 일과 일정에 연결합니다.",
        "link_gone" => "이미 뗐거나 이 항목의 연결이 아닙니다.",
        "not_event" => "일정에만 할 수 있습니다.",
        "not_repeat" => "반복 일정이 아닙니다.",
        "not_occurrence" => "그 날은 이 일정이 있는 날이 아닙니다. 일정 화면에서 그 날을 다시 골라 주세요.",
        "not_skipped" => "제외한 날이 아닙니다.",
        "too_many_skips" => "제외한 날이 너무 많습니다. 반복을 고치거나 일정을 나눠 주세요.",
        "version_conflict" => "다른 곳에서 먼저 바뀌었습니다. 새로 읽은 화면을 보고 다시 해 주세요.",
        "form_busy" => "같은 양식을 저장하는 중입니다. 잠시 뒤 새로 열어 보세요.",
        "not_latest" => "그 뒤에 다른 변경이 있어 되돌리지 않았습니다.",
        "cannot_revert" => "이 변경은 여기서 되돌리지 못합니다.",
        "repeat_no_undo" => "반복 할 일은 끝내면 다음 회차가 생겨 여기서 되돌리지 않습니다.",
        "own_only" => "봇은 자기가 한 것만 되돌립니다.",
        "proposal_closed" => "이미 고른 제안입니다.",
        "proposal_stale" => "대상이 그사이 그만뒀거나 이미 확인돼 고를 수 없는 제안입니다.",
        "text_moved" => "바꿀 글이 본문에서 사라졌거나 여러 곳이 되어 받아들이지 못했습니다. 노트를 열어 직접 고쳐 주세요.",
        "text_not_found" => "바꿀 글이 본문에 없습니다.",
        "text_ambiguous" => "바꿀 글이 본문에 여러 번 있습니다. 앞뒤 글을 더 넣어 한 곳만 가리켜 주세요.",
        "item_closed" => "그만둔 항목에는 제안하지 않습니다.",
        "not_owner" => "주인만 고를 수 있습니다.",
        "bad_star_name" => {
            "별 이름으로 쓸 수 없습니다. 한글, 영문, 숫자, 띄어쓰기와 키보드 기호로 100자까지 적고 / 는 쓰지 않으며 _ 로 시작하지 않습니다."
        }
        "bad_pick" => "고른 것을 읽지 못했습니다. 화면을 새로 열고 다시 골라 주세요.",
        "nothing_picked" => "나눌 노트나 묶음을 하나 이상 골라 주세요.",
        "nothing_to_split" => "고른 것 가운데 아래 별에 없는 노트가 없습니다. 그사이 다른 별로 갔을 수 있습니다.",
        "not_top_star" => "아래 별은 더 나누지 않습니다. 큰 별에서 나눠 주세요.",
        "alias_taken" => "다른 별이나 항목이 이미 쓰는 이름입니다. 다른 이름을 적어 주세요.",
        "split_not_due" => "아직 나누기를 권할 만큼 노트가 많지 않습니다.",
        "split_open" => "이 별에 열린 나누기 제안이 이미 있습니다.",
        "nothing_chosen" => "고칠 것을 하나 이상 골라 주세요.",
        "no_target" => "옮길 별을 골라 주세요.",
        "nothing_to_fix" => "고른 것 가운데 뗄 연결이 없습니다. 프로젝트로 붙었거나 이미 옮길 별에만 있습니다.",
        "same_star" => "뗄 별과 옮길 별이 같습니다.",
        "star_not_live" => "보관한 별로는 옮기지 않습니다.",
        "same_name" => "지금 이름과 같습니다.",
        "reserved_name" => "별 이름으로 쓰지 않는 낱말입니다(split, fix, rename, merge, pin). 다른 이름을 적어 주세요.",
        "merge_same" => "같은 별입니다. 다른 별을 골라 주세요.",
        "merge_not_live" => "보관한 별과는 합치지 않습니다.",
        "into_sub_star" => "아래 별이 있는 별은 아래 별에 합치지 않습니다. 반대로 합치거나 큰 별을 골라 주세요.",
        "merge_no_shelf" => "이 별의 틀에 보관 상태가 없어 합치지 않습니다.",
        "merge_no_target" => "합칠 별을 골라 주세요.",
        "merge_later" => "그 뒤에 이 별을 다시 다른 별에 합친 묶음이 있습니다. 늦은 묶음부터 되돌려 주세요.",
        "door_hidden" => "연결 상태는 주인 기기에서 보입니다.",
        "door_owner" => "주인 토큰으로만 바꿉니다. 이 화면 설정의 token_dir 에 주인 토큰이 있는지 봐 주세요.",
        "not_door" => "여기서 켜고 끄는 연결이 아닙니다. 받는 문이 있는 모듈만, 설정 파일의 [modules] enabled 에 있을 때 켭니다.",
        "source_key_reused" => "같은 열쇠로 다른 제안을 보냈습니다.",
        "link_off" => "리베레토 연결이 꺼져 있습니다. 연결 화면에서 켠 뒤 보냅니다.",
        "link_not_ready" => "리베레토로 보낼 준비가 안 됐습니다. 설정 파일의 [libretto] url 과 token_file 이 있어야 합니다.",
        "send_changed" => "확인한 뒤 나갈 글이 바뀌었습니다. 새로 읽은 글을 다시 확인해 주세요.",
        "link_sensitive" => "민감 태그가 있거나 숨긴 영역에 든 노트라 보내지 않습니다.",
        "link_secret" => "비밀번호나 토큰처럼 보이는 글이 있어 보내지 않습니다. 노트에서 지운 뒤 다시 확인해 주세요.",
        "link_not_note" => "노트만 보냅니다(원고 글과 할 일, 일정은 보내지 않습니다).",
        "link_no_title" => "제목이 없어 보내지 않습니다. 노트에 제목을 적어 주세요.",
        "link_empty" => "본문이 없어 보내지 않습니다.",
        "link_too_long" => "글이 너무 길어 보내지 않습니다(제목 200자, 본문 4만 자까지).",
        "send_open" => "이 노트의 보내기가 아직 끝나지 않았습니다. 손볼 글에서 다시 보내거나 취소해 주세요.",
        "already_sent" => {
            "지난번에 보낸 글과 제목, 본문이 같아 다시 보내지 않습니다. 노트를 고치면 달라진 곳을 보고 다시 보낼 수 있습니다."
        }
        "not_sent" => "아직 리베레토가 받은 적 없는 노트라 안 보내기로 할 것이 없습니다.",
        "send_busy" => "지금 보내는 중이라 바꾸지 않았습니다. 잠시 뒤 새로 열어 보세요.",
        "send_closed" => "이미 끝났거나 취소한 보내기입니다.",
        "body_seam" => "본문을 다 읽지 못해 지금은 본문을 고치지 않습니다. 다시 열어 주세요.",
        "version_gone" => "그 버전을 찾지 못했습니다.",
        "version_same" => "지금 본문과 같아 되돌릴 것이 없습니다.",
        "tag_none" => "태그를 골라 주세요.",
        "tag_one" => "이름 바꾸기는 태그를 하나만 고릅니다.",
        "tag_target" => "새 이름을 적어 주세요.",
        "tag_same" => "새 이름이 고른 태그와 같습니다.",
        "tag_protected" => "보호하는 태그라 바꾸지 않습니다.",
        "tag_bad" => "태그 이름에 쓸 수 없는 글자가 있습니다.",
        "tag_op_gone" => "없거나 이미 되돌린 태그 작업입니다.",
        "file_none" => "올릴 파일을 골라 주세요. 빈 파일은 넣지 않습니다.",
        "file_big" => "파일이 너무 큽니다. 한 개 10MB까지입니다.",
        "file_name" => "파일 이름을 읽을 수 없습니다.",
        "set_reverted" => "이미 되돌린 묶음입니다.",
        "set_too_old" => "7일이 지나 되돌릴 수 없는 묶음입니다.",
        "no_shelf" => "보관 상태가 없는 틀이라 그대로 뒀습니다.",
        "not_built" => NOT_BUILT,
        "not_found" => "없는 주소입니다.",
        "api_down" => "엔그램 API 에 닿지 않습니다. 잠시 뒤 다시 열어 주세요.",
        "api_timeout" => "엔그램 API 가 늦게 답해 기다리다 멈췄습니다.",
        "api_refused" => "엔그램 API 가 거절했습니다.",
        "api_broken" => "엔그램 API 의 답을 읽지 못했습니다.",
        _ => "요청을 받지 않았습니다.",
    }
}

/// 쓰고 난 뒤의 알림 글. `title` 은 그 할 일의 제목(모르면 빈 글).
pub fn did(code: &str, title: &str) -> String {
    let t = if title.is_empty() { String::new() } else { format!("'{}' ", clip(title, 40)) };
    match code {
        "seated" => "이 기기에서 30일 동안 고칠 수 있습니다.".to_owned(),
        "paired" => "승인했습니다. 그 기기에서 승인 확인을 눌러 주세요.".to_owned(),
        "added" => format!("할 일 {t}넣었습니다."),
        "attached" => format!("할 일 {t}넣고 일정에 달았습니다."),
        "added_event" => format!("일정 {t}넣었습니다."),
        "remembered" => format!("기억 {t}남겼습니다."),
        "ate" => format!("식단 {t}적었습니다."),
        "done" => format!("{t}끝냈습니다. 지난 것으로 갔습니다."),
        "done_next" => format!("{t}끝냈습니다. 다음 회차를 만들었습니다."),
        "dropped" => format!("{t}그만뒀습니다."),
        "reverted" => format!("{t}되돌렸습니다."),
        "closed" => format!("{t}끝냈습니다."),
        "closed_next" => format!("{t}끝냈습니다. 다음 회차를 만들었습니다."),
        "reopened" => format!("{t}다시 열었습니다."),
        "reopened_repeat" => format!("{t}다시 열었습니다. 끝낼 때 만든 다음 회차는 그대로 있습니다."),
        "trashed" => format!("{t}휴지통으로 보냈습니다. 되살리기로 돌아옵니다."),
        "restored" => format!("{t}되살렸습니다."),
        "linked" => "연결했습니다.".to_owned(),
        "unlinked" => "연결을 뗐습니다.".to_owned(),
        "skipped" => format!("{t}이 날만 제외했습니다."),
        "unskipped" => format!("{t}제외한 날을 복원했습니다."),
        "detached" => format!("{t}이 날만 따로 나눴습니다. 나눈 일정을 고쳐 주세요."),
        "saved" => format!("{t}저장했습니다."),
        "note_made" => format!("노트 {t}만들었습니다."),
        "version_restored" => format!("{t}옛 버전의 본문으로 되돌렸습니다. 되돌리기 전 본문도 버전 관리에 남아 있습니다."),
        "uploaded" => format!("{t}본문 끝에 올린 파일을 넣었습니다."),
        "unchanged" => "바뀐 것이 없어 그대로 두었습니다.".to_owned(),
        "accepted" => format!("{t}제안을 받아들였습니다."),
        "rejected" => format!("{t}제안을 그대로 두었습니다."),
        "later" => format!("{t}제안을 내일 아침에 다시 보입니다."),
        "proposed" => "제안을 남겼습니다.".to_owned(),
        "set_reverted" => "묶음을 되돌렸습니다.".to_owned(),
        "set_partly" => "묶음을 되돌렸습니다. 그 뒤 다른 쓰기가 고친 칸은 두었습니다.".to_owned(),
        "door_open" => format!("{t}연결을 켰습니다. 메뉴에 그 화면이 생겼습니다."),
        "door_shut" => format!("{t}연결을 껐습니다. 다음 부름부터 막고 메뉴에서 사라집니다. 쌓인 정보는 남습니다."),
        "door_same" => "이미 그 상태라 그대로 두었습니다.".to_owned(),
        "split_skip" => "나누기 권하기를 넘겼습니다. 아래 별에 없는 노트가 기준만큼 더 늘면 다시 권합니다.".to_owned(),
        "lib_sent" => format!("{t}리베레토로 보냈습니다. 초안으로 들어갔고 글의 원본은 이제 리베레토입니다."),
        "lib_sending" => "보내는 중입니다. 리베레토의 답이 늦어 뒤에서 마저 보냅니다.".to_owned(),
        "lib_retry" => "리베레토에 닿지 않아 다시 보낼 차례에 두었습니다. 켜져 있는 동안 자동으로 다시 보냅니다.".to_owned(),
        "lib_stopped" => "리베레토가 받지 않아 멈췄습니다. 까닭을 보고 다시 보내거나 취소해 주세요.".to_owned(),
        "lib_cancelled" => format!("보내기를 취소했습니다. {LIB_CANCEL_NOTE}"),
        "lib_resent" => {
            format!("{t}고친 글을 리베레토로 보냈습니다. 초안이 고친 글로 바뀌었고, 공개한 글은 리베레토에서 공개를 눌러야 바뀝니다.")
        }
        "lib_held" => format!(
            "{t}고친 글을 리베레토로 보냈습니다. 리베레토에서도 고친 글이 있어 새 글을 곁에 뒀습니다. 리베레토에서 열기로 가서 두 글을 견주어 골라 주세요."
        ),
        "lib_skipped" => format!("{t}이번 고침은 리베레토로 보내지 않습니다. 노트를 또 고치면 다시 묻습니다."),
        _ => String::new(),
    }
}

/// 버전 한 줄의 글자 수.
pub fn chars_n(n: usize) -> String {
    format!("{}자", thousands(n))
}

/// 버전 하나(`버전 7`).
pub fn version_n(v: &str) -> String {
    format!("버전 {v}")
}

/// 같은 사람이 10분 안에 이어 쓴 버전을 접은 줄.
pub fn version_fold(n: usize) -> String {
    format!("10분 안에 이어 쓴 버전 {n}개")
}

/// 태그 작업 미리 보기(바뀔 항목 수).
pub fn tag_count(n: usize) -> String {
    format!("항목 {}개의 태그가 바뀝니다.", thousands(n))
}

/// 태그 작업 한 줄(`합치기 가, 나 -> 다`).
pub fn tag_op_line(op: &str, tags: &[String], target: Option<&str>) -> String {
    let word = match op {
        "merge" => TAG_MERGE,
        "rename" => TAG_RENAME,
        "delete" => TAG_DELETE,
        _ => "추가",
    };
    match target {
        Some(t) => format!("{word} {} -> {t}", tags.join(", ")),
        None => format!("{word} {}", tags.join(", ")),
    }
}

/// 태그 작업 뒤의 알림.
pub fn tag_did(code: &str, n: usize) -> String {
    match code {
        "tag_undone" => format!("태그 작업을 되돌렸습니다. 항목 {}개", thousands(n)),
        _ => format!("태그를 바꿨습니다. 항목 {}개", thousands(n)),
    }
}

/// 항목 수(`12`, `1,234`).
pub fn tag_n(n: usize) -> String {
    thousands(n)
}

/// 태그가 붙은 항목 수(태그 줄과 최근 작업 줄).
pub fn tag_items(n: usize) -> String {
    format!("항목 {}개", thousands(n))
}

/// 세 자리마다 쉼표.
fn thousands(n: usize) -> String {
    crate::ledger::won(n as i128)
}

pub fn bot_today(n: usize) -> String {
    format!("오늘 {n}건")
}

pub fn bot_last(t: &str) -> String {
    format!("마지막 {t}")
}

pub fn bot_asks(n: usize) -> String {
    format!("제안 {n}개 기다림")
}

pub fn set_title(id: &str) -> String {
    format!("묶음 {id}")
}

/// 묶음 줄의 둘째 줄: 바뀐 항목 수와 그중 새로 만든 수, 연결 수.
pub fn set_counts(items: usize, made: usize, links: usize) -> String {
    let mut out = format!("항목 {items}개");
    if made > 0 {
        out.push_str(&format!(", 새로 {made}개"));
    }
    if links > 0 {
        out.push_str(&format!(", 연결 {links}개"));
    }
    out
}

pub fn live_since(t: &str) -> String {
    format!("{t} 시작")
}

pub fn ended_at(t: &str) -> String {
    format!("{t} 끝남")
}

pub fn reverted_by(who: &str, when: &str) -> String {
    match (who.is_empty(), when.is_empty()) {
        (false, false) => format!("{REVERTED} | {when} | {who}"),
        (true, false) => format!("{REVERTED} | {when}"),
        _ => REVERTED.to_owned(),
    }
}

/// 바뀐 칸 이름(API 칸 이름 -> 사람 말).
pub fn field_word(f: &str) -> &'static str {
    match f {
        "title" => "제목",
        "body" => "본문",
        "day" => "날짜",
        "end_day" => "끝 날짜",
        "starts_at" => "시작 시각",
        "ends_at" => "끝 시각",
        "status" => "상태",
        "tags" => "태그",
        "project_id" => "프로젝트",
        "props" => "틀 칸",
        "assignee" => "맡은 이",
        "repeat" => "되풀이",
        "tz" => "시간대",
        "made" => SET_MADE,
        _ => "칸",
    }
}

/// 승인 숫자 `123456` -> `123 456`.
pub fn seat_code(code: &str) -> String {
    if code.len() == 6 { format!("{} {}", &code[..3], &code[3..]) } else { code.to_owned() }
}

pub fn waiting_pill(n: usize) -> String {
    format!("기다림 {n}")
}

/// 다 보는 화면으로 가는 링크 글. 숨은 줄이 있으면 그 수를 말한다.
pub fn more_link(n: usize) -> String {
    if n > 0 { more(n) } else { MORE_ALL.to_owned() }
}
pub const MORE_ALL: &str = "더보기";

pub fn more(n: usize) -> String {
    format!("{n}개 더")
}

pub fn changed(n: usize) -> String {
    format!("{n}건 바꿈")
}

pub fn overdue(days: i32) -> String {
    format!("{days}일 지남")
}

pub fn weekday(w: Weekday) -> &'static str {
    match w {
        Weekday::Monday => "월요일",
        Weekday::Tuesday => "화요일",
        Weekday::Wednesday => "수요일",
        Weekday::Thursday => "목요일",
        Weekday::Friday => "금요일",
        Weekday::Saturday => "토요일",
        Weekday::Sunday => "일요일",
    }
}

/// 요일 한 글자(`월`).
pub fn weekday_short(w: Weekday) -> &'static str {
    match w {
        Weekday::Monday => "월",
        Weekday::Tuesday => "화",
        Weekday::Wednesday => "수",
        Weekday::Thursday => "목",
        Weekday::Friday => "금",
        Weekday::Saturday => "토",
        Weekday::Sunday => "일",
    }
}

/// 일정 화면 달 제목(`2026년 12월`).
pub fn cal_month(m: Date) -> String {
    format!("{}년 {}월", m.year(), m.month())
}

/// 주와 사흘 제목(`12월 28일 ~ 1월 3일`, 같은 달이면 `12월 1일 ~ 3일`). 해는 첫날이 올해가 아닐 때만 앞에 붙인다(`2025년 12월 29일 ~ 1월 4일`).
pub fn cal_range(lo: Date, hi: Date, this_year: i16) -> String {
    let year = if lo.year() == this_year { String::new() } else { format!("{}년 ", lo.year()) };
    if lo.month() == hi.month() {
        format!("{year}{}월 {}일 ~ {}일", lo.month(), lo.day(), hi.day())
    } else {
        format!("{year}{}월 {}일 ~ {}월 {}일", lo.month(), lo.day(), hi.month(), hi.day())
    }
}

/// 앞뒤로 넘기는 단추의 읽어 주는 말(`이전 달`, `다음 주`, `이전 3일`).
pub fn cal_step(next: bool, span_code: &str) -> String {
    let unit = match span_code {
        "month" => "달",
        "week" => "주",
        _ => "3일",
    };
    format!("{} {unit}", if next { CAL_NEXT } else { CAL_PREV })
}

/// 달 칸의 읽어 주는 말(`12월 28일 월요일, 일정 3개`).
pub fn cal_cell(d: Date, n: usize) -> String {
    if n == 0 { date_long(d) } else { format!("{}, 일정 {n}개", date_long(d)) }
}

/// 여러 날 일정 첫날 줄의 끝(`12월 30일 11:00까지`).
pub fn cal_until(at: &str) -> String {
    format!("{at}까지")
}

/// 여러 날 일정의 둘째 날부터(`2/3일째`).
pub fn cal_nth(n: u32, of: u32) -> String {
    format!("{n}/{of}일째")
}

/// `12월 28일 월요일`.
pub fn date_long(d: Date) -> String {
    format!("{}월 {}일 {}", d.month(), d.day(), weekday(d.weekday()))
}

/// 일정에 할 일을 다는 칸의 자리 글: 그 할 일이 들어갈 날(`12월 29일 할 일`, 가까우면 `내일 할 일`).
pub fn task_attach_hint(d: Date, today: Date) -> String {
    let day = match d.since(today).ok().map(|s| s.get_days()) {
        Some(-1) => YESTERDAY.to_owned(),
        Some(0) => TODAY.to_owned(),
        Some(1) => TOMORROW.to_owned(),
        _ => date_short(d, today.year()),
    };
    format!("{day} 할 일")
}

/// 반복 일정 한 회차를 바꾼 뒤의 알림(항목 화면). 날은 `12월 29일 화요일` 이다.
pub fn occ_did(code: &str, d: Date) -> String {
    let day = date_long(d);
    match code {
        "skipped" => format!("{day}만 제외했습니다. 복원을 누르면 돌아옵니다."),
        "unskipped" => format!("{day}을 복원했습니다."),
        "detached" => format!("{day}만 따로 나눴습니다. 고친 뒤 저장해 주세요."),
        _ => String::new(),
    }
}

/// 오늘에서 본 날 이름. 어제, 오늘, 내일, 그 밖은 `12월 30일 수요일`.
pub fn day_label(d: Date, today: Date) -> String {
    match d.since(today).ok().map(|s| s.get_days()) {
        Some(-1) => YESTERDAY.to_owned(),
        Some(0) => TODAY.to_owned(),
        Some(1) => TOMORROW.to_owned(),
        _ => date_long(d),
    }
}

/// 줄의 날(`12월 3일`). 올해가 아니면 해까지(`2025년 3월 2일`).
pub fn date_short(d: Date, this_year: i16) -> String {
    if d.year() == this_year {
        format!("{}월 {}일", d.month(), d.day())
    } else {
        format!("{}년 {}월 {}일", d.year(), d.month(), d.day())
    }
}

/// 7일 안의 줄 시각 칸에 쓰는 짧은 날(`22일`). 7일 안이라 달은 없어도 헷갈리지 않고, 좁은 시각 칸에 한 줄로 든다.
pub fn day_of_month(d: Date) -> String {
    format!("{}일", d.day())
}

/// `13:20`.
pub fn hm(hour: i8, minute: i8) -> String {
    format!("{hour:02}:{minute:02}")
}

/// 긴 글을 글자 수로 자른다. 끝은 `...`.
pub fn clip(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        return one;
    }
    let mut out: String = one.chars().take(max).collect();
    out.push_str("...");
    out
}

// 별자리(`/about`). 별 이름은 사용자가 지은 것이라 여기 없다
pub const STARS_TITLE: &str = "별자리";
pub const STARS_MAP: &str = "별자리 지도";
pub const STARS_BIG: &str = "큰 별";
pub const STARS_SUB: &str = "아래 별";
pub const STARS_EMPTY: &str = "아직 별이 없습니다. 노트를 주제로 나누면 여기 별로 놓입니다";
pub const STARS_SMALL: &str = "작은 별";
pub const STARS_SMALL_EMPTY: &str = "지도 밖의 별이 없습니다";
pub const STARS_FLOATING: &str = "떠 있는 것";
pub const STARS_MEMORY: &str = "기억";
pub const STARS_MEALS: &str = "식단";
pub const MEALS_DAY: &str = "날짜";
pub const MEALS_EMPTY: &str = "아직 적은 식단이 없습니다";
pub const MEALS_EMPTY_FIND: &str = "그 낱말이 든 식단이 없습니다";
pub const MEALS_FIND_LABEL: &str = "식단에서 찾기";
pub const MEALS_FIND_PLACEHOLDER: &str = "식단에서 찾기";
pub const MEAL_ADD_LABEL: &str = "식단 적기";
pub const MEAL_ADD_PLACEHOLDER: &str = "점심 비빔밥";
pub const MEAL_ADD: &str = "적기";
pub const STARS_OWN: &str = "아래 별 밖";
pub const STARS_ALL: &str = "모두";
pub const STARS_BACK: &str = "별자리 모두";
pub const STARS_SHELVED: &str = "보관한 별입니다. 지도에는 놓이지 않습니다";
pub const STARS_CONFIRMED: &str = "확인함";
pub const SEC_STAR_TASKS: &str = "할 일";
pub const SEC_STAR_EVENTS: &str = "일정";
pub const SEC_STAR_EVENTS_NOTE: &str = "오늘부터";
pub const SEC_STAR_NOTES: &str = "노트";
pub const SEC_STAR_NOTES_NOTE: &str = "새것부터";
pub const SEC_STAR_LOGS: &str = "작업일지";
pub const SEC_STAR_LOGS_NOTE: &str = "새것 10개";
pub const SEC_STAR_SETS: &str = "붙인 묶음";
pub const EMPTY_STAR_TASKS: &str = "남은 할 일이 없습니다";
pub const EMPTY_STAR_NOTES: &str = "이 별의 노트가 없습니다";
pub const NEXT_PAGE: &str = "다음 쪽";
pub const PREV_PAGE: &str = "앞 쪽";
/// 뒤 쪽을 못 읽었거나 읽는 사이 본문이 바뀌었다(첫 쪽만 보이거나 쪽 경계가 어긋날 수 있다).
pub const SEAM_FAIL: &str = "본문 일부를 읽지 못했습니다. 다시 열어 주세요.";

/// 긴 본문의 쪽 표시(`2/7쪽`).
pub fn page_of(page: u32, pages: u32) -> String {
    format!("{page}/{pages}쪽")
}

pub const MAP_ME: &str = "나";
pub const STAR_OF: &str = "별";
pub const STARS_HERE: &str = "보는 중";
pub const STARS_CRUMBS: &str = "별 길";

/// 별 머리의 수 한 칸(`노트 12`).
pub fn star_count(label: &str, n: usize) -> String {
    format!("{label} {n}")
}

/// 지도 원 아래의 수(`12개`).
pub fn star_total(n: usize) -> String {
    format!("{n}개")
}

/// 오늘 걸린 것(지도 고리의 글).
pub fn star_today(n: usize) -> String {
    format!("오늘 {n}")
}

/// [`star_today`] 가 만든 글인지. 별 줄에서 그 글만 굵게 그린다.
pub fn is_star_today(s: &str) -> bool {
    s.strip_prefix("오늘 ").is_some_and(|n| n.parse::<usize>().is_ok())
}

/// 나누기 권하기(사용자 결정 12/26: 사람은 언제든 나누고, 아래 별에 없는 노트가 기준을 넘으면 권한다).
/// 아래 별이 있으면 그 밖의 노트 수라고 적는다. 아래 별은 더 나누지 않아(두 단계까지) 권하지 않는다.
pub fn star_split(own: usize, at: usize, has_children: bool) -> String {
    if has_children {
        format!("아래 별에 없는 노트가 {own}개라 나누기를 권합니다(기준 {at}개).")
    } else {
        format!("노트가 {own}개라 나누기를 권합니다(기준 {at}개).")
    }
}

pub const SPLIT_OPEN: &str = "나누기";
pub const SPLIT_FIX: &str = "골라서 나누기";
pub const SPLIT_TITLE: &str = "별 나누기";
pub const SPLIT_NAME_LABEL: &str = "새 아래 별 이름";
pub const SPLIT_NAME_HINT: &str = "같은 이름의 아래 별이 있으면 그 별에 붙입니다";
pub const SPLIT_GROUPS: &str = "묶음으로 고르기";
pub const SPLIT_GROUPS_NOTE: &str = "틀이나 태그가 같은 노트를 한꺼번에. 아래 별에 없는 것만 갑니다";
pub const SPLIT_NOTES: &str = "하나씩 고르기";
pub const SPLIT_NOTES_NOTE: &str = "아래 별에 없는 노트, 새것부터";
pub const SPLIT_NOTES_EMPTY: &str = "아래 별에 없는 노트가 없습니다";
pub const SPLIT_KEEP: &str = "고른 노트는 큰 별에도 그대로 있고 새 아래 별에 함께 붙습니다. 7일 안에는 묶음째 되돌릴 수 있습니다.";
pub const SPLIT_CANCEL: &str = "그만 나누기";
pub const SPLIT_DUE: &str = "나누기 권함";

// 별 고치기(떼기, 옮기기)와 이름 바꾸기
pub const FIX_OPEN: &str = "고치기";
pub const RENAME_OPEN: &str = "이름 바꾸기";
pub const FIX_TITLE: &str = "노트 떼기와 옮기기";
pub const FIX_ITEM_TITLE: &str = "별 떼기와 옮기기";
pub const FIX_ITEM_OPEN: &str = "별 고치기";
pub const FIX_NOTES: &str = "고칠 노트";
pub const FIX_NOTES_NOTE: &str = "이 별 판의 노트, 새것부터. 큰 별이면 아래 별 노트도 함께 뗍니다";
pub const FIX_STARS: &str = "뗄 별";
pub const FIX_STARS_EMPTY: &str = "여기서 뗄 별이 없습니다";
pub const FIX_TO_LABEL: &str = "옮길 별";
pub const FIX_TO_NONE: &str = "옮길 별 고르기";
pub const FIX_TO_HINT: &str = "옮기기에만 씁니다. 떼기는 고른 것을 떼기만 합니다";
pub const FIX_TO_TOP: &str = "다른 별";
pub const FIX_REMOVE: &str = "떼기";
pub const FIX_MOVE: &str = "옮기기";
pub const FIX_KEEP: &str = "한 번 고친 것은 묶음 하나로 남아 알림이나 묶음 화면에서 7일 안에 되돌립니다.";
pub const FIX_CANCEL: &str = "그만 고치기";
pub const FIX_SKIPPED: &str = "그대로 둠";
pub const RENAME_TITLE: &str = "별 이름 바꾸기";
pub const RENAME_LABEL: &str = "새 이름";
pub const RENAME_HINT: &str = "옛 이름은 별칭으로 남아 옛 이름으로도 찾습니다. 노션 영역 페이지 이름은 바뀌지 않습니다";

/// 항목 화면에서 떼지 못하는 별(프로젝트로 붙은 것).
pub fn fix_via(names: &[String]) -> String {
    format!("프로젝트로 붙은 별은 여기서 떼지 않습니다: {}", names.join(", "))
}

/// 별 판에서 고친 뒤의 알림. 뗄 연결이 없어 그대로 둔 것(프로젝트로 붙었거나 이미 옮길 별에만 있음)이 있으면 그 수도.
pub fn fix_done(moved: bool, n: usize, skipped: usize) -> String {
    let mut t = if moved { format!("노트 {n}개를 옮겼습니다.") } else { format!("노트 {n}개를 뗐습니다.") };
    if skipped > 0 {
        t.push_str(&format!(" {skipped}개는 뗄 연결이 없어 그대로 두었습니다."));
    }
    t
}

/// 항목 화면에서 별을 고친 뒤의 알림.
pub fn fix_item_done(moved: bool, n: usize) -> String {
    if moved { format!("별 {n}개를 떼고 옮겼습니다.") } else { format!("별 {n}개를 뗐습니다.") }
}

/// 이름을 바꾼 뒤의 알림.
pub fn rename_done(name: &str) -> String {
    format!("이름을 '{}'(으)로 바꿨습니다.", clip(name, 40))
}

// 별 합치기(2026-12-27). 별 이름 뒤에는 「별」을 붙여 조사가 이름 끝 글자에 따라 바뀌지 않게 한다
pub const MERGE_OPEN: &str = "합치기";
pub const MERGE_TITLE: &str = "별 합치기";
pub const MERGE_TO_LABEL: &str = "합칠 별";
pub const MERGE_TO_NONE: &str = "합칠 별 고르기";
pub const MERGE_TO_HINT: &str = "이 별의 노트와 아래 별이 고른 별로 갑니다. 이 별은 지우지 않고 보관합니다";
pub const MERGE_TO_HINT_TOP: &str = "아래 별이 있는 별이라 큰 별에만 합칩니다. 아래 별과 합치려면 그 별 판에서 이 별로 합쳐 주세요";
pub const MERGE_LOOK: &str = "미리 보기";
pub const MERGE_PLAN: &str = "합치면";
pub const MERGE_REVERSE: &str = "반대로 합치기";
pub const MERGE_CANCEL: &str = "그만 합치기";
pub const MERGE_SUBS: &str = "따라가는 아래 별";
pub const MERGE_NOTES: &str = "옮겨 갈 노트";
pub const MERGE_NOTES_NOTE: &str = "새것부터";
pub const MERGE_NOTES_EMPTY: &str = "옮겨 갈 노트가 없습니다";
pub const MERGE_BOTH: &str = "두 별에 다 있음";
pub const MERGE_KEEP: &str =
    "합치기 하나는 묶음 하나라 알림이나 묶음 화면에서 7일 안에 통째로 되돌립니다. 되돌리면 이 별이 다시 살아납니다.";
pub const MERGE_NOTION: &str = "노션 영역 페이지는 그대로 둡니다. 노션 동기화는 여기서 뗀 연결을 다시 잇지 않습니다.";
pub const MERGED_GO: &str = "합친 별로 가기";
pub const MERGE_PROJECTS: &str = "프로젝트";

/// 합치기 미리 보기의 한 줄 요약.
pub fn merge_ask(from: &str, into: &str, notes: usize) -> String {
    let (a, b) = (clip(from, 40), clip(into, 40));
    format!("'{a}' 별을 '{b}' 별에 합칩니다. 노트 {notes}개가 옮겨 가고 '{a}' 별은 보관합니다.")
}

/// 이미 두 별에 다 붙은 노트.
pub fn merge_both(n: usize, into: &str) -> String {
    format!("노트 {n}개는 이미 '{}' 별에도 있어 이 별 연결만 뗍니다.", clip(into, 40))
}

/// 따라가는 아래 별.
pub fn merge_subs(n: usize, into: &str) -> String {
    format!("아래 별 {n}개가 '{}' 별 밑으로 갑니다. 아래 별의 노트는 그 아래 별에 그대로 있습니다.", clip(into, 40))
}

/// 수에 없는 그 밖의 항목(끝난 할 일, 지난 일정 등)도 함께 간다.
pub fn merge_rest(n: usize) -> String {
    format!("끝난 할 일, 지난 일정 같은 그 밖의 항목 {n}개도 함께 갑니다.")
}

/// 고정한 큰 별을 합칠 때(지도의 고정은 고치지 않고 합친 별이 잇는다).
pub fn merge_pin(code: &str, into: &str) -> Option<String> {
    let b = clip(into, 40);
    match code {
        "move" => Some(format!("지도에 고정한 큰 별입니다. 그 자리는 '{b}' 별이 잇습니다.")),
        "same" => Some(format!("두 별 다 지도에 고정한 별이라 '{b}' 별 하나만 남습니다.")),
        "drop" => Some(format!("지도에 고정한 큰 별이지만 '{b}' 별이 아래 별이라 고정이 풀립니다.")),
        _ => None,
    }
}

/// 미리 보기가 합치지 못하는 까닭.
pub fn merge_refuse(code: &str) -> &'static str {
    match code {
        "same_star" => "같은 별입니다. 다른 별을 골라 주세요.",
        "star_not_live" => "보관한 별과는 합치지 않습니다.",
        "into_sub_star" => "아래 별이 있는 별은 아래 별에 합치지 않습니다(별은 두 단계까지입니다). 반대로 합치거나 큰 별을 골라 주세요.",
        "no_shelf" => "이 별의 틀에 보관 상태가 없어 합치지 않습니다.",
        "not_found" => "합칠 별을 찾지 못했습니다. 다시 골라 주세요.",
        _ => "지금은 미리 보기를 읽지 못했습니다. 잠시 뒤 다시 열어 주세요.",
    }
}

/// 미리 보기에 싣지 않은 노트.
pub fn merge_more(n: usize) -> String {
    format!("더 오래된 노트 {n}개도 함께 갑니다.")
}

/// 합친 뒤 합친 별 판의 알림.
pub fn merge_done(old: &str, n: usize) -> String {
    let a = clip(old, 40);
    if a.is_empty() {
        return format!("별을 합쳤습니다. 노트 {n}개가 이 별로 왔습니다.");
    }
    format!("'{a}' 별을 합쳤습니다. 노트 {n}개가 이 별로 왔고 '{a}' 별은 보관했습니다.")
}

/// 다른 별에 합쳐 보관한 별의 판.
pub fn merged_note(into: &str) -> String {
    format!("'{}' 별에 합쳐 보관한 별입니다. 노트와 아래 별은 그 별에 있습니다", clip(into, 40))
}

/// 묶음 칸의 이름(틀은 `틀 식단`, 태그는 `#연습`).
pub fn split_group(by: &str, value: &str) -> String {
    if by == "type" { format!("틀 {value}") } else { format!("#{value}") }
}

/// 묶음 칸의 수.
pub fn split_count(n: usize) -> String {
    format!("노트 {n}개")
}

/// 양식에 못 실은 노트.
pub fn split_more(n: usize) -> String {
    format!("더 오래된 노트 {n}개는 여기 없습니다. 묶음으로 고르면 함께 갑니다")
}

/// 권하는 묶음 하나로 나눌까. 새 아래 별 이름은 그 틀이나 태그 이름이다.
pub fn split_best(by: &str, value: &str, n: usize) -> String {
    let v = clip(value, 40);
    if by == "type" {
        format!("틀이 {v}인 노트 {n}개를 아래 별 '{v}'(으)로 나눌까요?")
    } else {
        format!("태그 #{v} 노트 {n}개를 아래 별 '{v}'(으)로 나눌까요?")
    }
}

/// 봇이 제안한 나누기.
pub fn split_into(name: &str, n: usize) -> String {
    format!("노트 {n}개를 아래 별 '{}'(으)로 나눌까요?", clip(name, 40))
}

/// 나눈 뒤의 알림.
pub fn split_done(name: &str, n: usize) -> String {
    if name.is_empty() {
        format!("노트 {n}개를 아래 별로 나눴습니다.")
    } else {
        format!("노트 {n}개를 아래 별 '{}'(으)로 나눴습니다.", clip(name, 40))
    }
}

/// 제안 줄의 제목(`'식단' 아래 별로 나누기`).
pub fn split_line(name: &str) -> String {
    format!("'{}' 아래 별로 나누기", clip(name, 40))
}

/// 노트 줄에 붙이는 「누가 붙였는지」(봇이 붙인 것만).
pub fn star_linked_by(name: &str) -> String {
    format!("붙임: {name}")
}

/// 이 묶음이 이 별에 붙인 수.
pub fn star_added(n: usize) -> String {
    format!("이 별에 {n}개")
}

/// 별 수(`별 3개`).
pub fn stars_n(n: usize) -> String {
    format!("별 {n}개")
}

/// `/llms.txt`. 데이터 종류와 읽는 주소만 적는다(쓰기 방법은 각 .md 의 동작 표에).
pub fn llms_txt() -> String {
    let mut s = String::new();
    s.push_str("# 엔그램 새 화면\n\n");
    s.push_str("> 할 일, 노트, 일정, 봇이 남긴 제안을 시간 순으로 보는 화면. 모든 화면 주소는 끝에 .md 나 .json 을 붙이면 같은 내용을 그 형식으로 준다.\n\n");
    s.push_str("## 데이터 종류\n\n");
    s.push_str("- 할 일(task): 끝냄, 열림, 막힘. 날짜가 없으면 언젠가\n");
    s.push_str("- 노트(note), 작업일지(log)\n");
    s.push_str("- 일정(event): 시작, 끝, 되풀이\n");
    s.push_str("- 제안(proposal): 봇이 남기고 사람이 받아들이거나 그대로 둔다\n");
    s.push_str("- 묶음(set): 봇이 10분 간격 안에 쓴 것을 하나로 묶은 것. 7일 안에 묶음째 되돌린다\n\n");
    s.push_str("## 읽는 주소\n\n");
    s.push_str("- [/now.md](/now.md): 지난 것, 지금, 나를 기다리는 것, 오늘 안에, 앞으로\n");
    s.push_str("- [/now.json](/now.json): 같은 내용의 JSON. 줄마다 id 와 kind, 할 수 있는 동작과 누가 하는지(who)\n");
    s.push_str("- [/tasks.md](/tasks.md): 안 끝난 할 일 다(밀린 일, 오늘, 날짜 있는 할 일, 날짜 없는 할 일)와 오늘 끝낸 일. 다시 열기는 POST /tasks/<번호>/reopen\n");
    s.push_str("- /items/<번호>.md: 항목 하나. 할 일의 앞일 잇기는 POST /items/<번호>/links(칸 kind depends_on, to), 사람과 장소는 kind with. 고를 것은 /items/<번호>.md?link=before 나 ?link=with, 떼기는 줄마다 적힌 POST 주소\n");
    s.push_str("- [/bots.md](/bots.md): 봇마다 상태, 오늘 쓴 수, 최근 7일 묶음. 봇 하나는 /bots/<이름표>.md\n");
    s.push_str("- [/modules.md](/modules.md): 연결. 바깥 모듈(론도, 리베레토)이 켜졌는지와 무엇이 오가는지. 모듈 하나는 /modules/<이름>.md. 켜고 끄기는 주인만(POST /modules/<이름>, 칸 on)\n");
    s.push_str("- /sets/<번호>.md: 봇 묶음 하나(바뀐 항목과 연결). 봇은 제 묶음만 되돌린다(POST /sets/<번호>/revert)\n");
    s.push_str("- [/about.md](/about.md): 별자리. 별은 노트 주제(영역)이고 큰 별은 아래 별 것까지 센다\n");
    s.push_str("- /about/<별>.md, /about/<큰 별>/<아래 별>.md: 별 하나의 할 일, 일정, 노트(새것부터 50개, 다음 쪽은 ?cursor=), 작업일지, 붙인 묶음\n");
    s.push_str("- [/about/_floating.md](/about/_floating.md): 어느 별에도 없는 것. [/about/_small.md](/about/_small.md): 지도 밖의 별. [/about/_memory.md](/about/_memory.md): 기억(제안과 확인한 기억, 봇에게 줄 글, 봇마다 읽은 때, 거르기는 ?state=proposal|confirmed&kind=&area=&by=)\n");
    s.push_str("- 기억 받아들이기는 사람만 한다(POST /memory/confirm, 칸 m=<번호>-<판> 여럿, 대체하며는 POST /memory/<번호>/replace 칸 v, to). 봇은 기억을 제안으로 남긴다\n");
    s.push_str("- 별 나누기는 사람만 한다(POST /about/<별 번호>/split). 봇은 나누기 제안을 남긴다(POST /proposals, kind split, change 에 name 과 ids, types, tags)\n");
    s.push_str("- 별 고치기(노트 떼기와 옮기기, POST /about/<별 번호>/fix, POST /items/<번호>/stars/fix)와 이름 바꾸기(POST /about/<별 번호>/rename)도 사람만 한다. 봇은 제안으로 남긴다\n");
    s.push_str("- 별 합치기(POST /about/<별 번호>/merge, 칸 into)도 사람만 한다. 미리 보기는 /about/<별>.md?merge=1&into=<합칠 별 번호>\n");
    s.push_str("- [/events.md](/events.md): 일정. 달(?m=2026-12), 주(?w=그 주의 아무 날), 사흘(?t=첫날), 고른 날(&d=). 고른 날부터 42일의 일정과 할 일. 고른 날에 일정 넣기는 POST /items(칸 text 는 '15:00 회의' 나 '15:00~16:30 회의', day=2026-12-28)\n");
    s.push_str("- /find.md?q=<찾는 말>: 찾기. 낱말이 든 것(점수 순, 50개씩 더보기는 &n=100, 종류는 &k=task|event|note)과 끝내거나 그만둔 할 일, 뜻이 비슷한 것. 거르기는 tag: area: kind: after: before: -낱말\n");
    s.push_str("- [/about/_meals.md](/about/_meals.md): 식단(날마다 끼니 칸, 새 날부터 50일, 찾기는 ?q=). 적기는 POST /items(칸 kind=meal, text 는 '점심 비빔밥' 이나 '어제 저녁 김치찌개')\n");
    s.push_str("- [/write.md](/write.md): 원고 목록(모듈 manuscript 가 켜졌을 때). /write/<원고>.md 는 차례, /write/<원고>/<글>.md 는 글 하나(본문, 옮길 곳). 파일로 받기는 /write/<원고>/export?format=txt|docx|hwpx|pdf|epub(&at=<글>). 새 글, 옮기기, 고치기는 사람만 한다(봇은 원고 제안으로)\n");
    s.push_str("- [/old.md](/old.md): 아직 옛 화면에만 있는 것과 그 옛 화면 주소(옛 화면 주소가 설정에 있을 때만)\n");
    s.push_str("- /calendar.ics: 일정 달력 구독(읽기 전용 iCalendar). 옛 화면과 같은 주소, 같은 내용\n\n");
    s.push_str("## 토큰\n\n");
    s.push_str("- 봇은 `Authorization: Bearer egt_...` 를 붙인다. 읽기 범위는 엔그램 API 가 정한다\n");
    s.push_str("- 사람만인 동작(받아들이기 등)은 봇 토큰이면 403 human_only 다\n");
    s
}

// 리베레토 글 목록(posts.read.v1): 리베레토 화면의 손볼 글, 나온 글, 버린 글, 머리 칸, 노트 칸
pub const LIB_POSTS: &str = "나온 글";
pub const LIB_POSTS_EMPTY: &str = "아직 공개한 글이 없습니다.";
pub const LIB_DROPPED: &str = "버린 글";
pub const LIB_DROPPED_NOTE: &str = "노트에서 다시 보내면 초안으로 돌아옵니다";
pub const LIB_DROPPED_EMPTY: &str = "버린 글이 없습니다.";
pub const LIB_SENT_WAIT_NOTE: &str = "보냈지만 리베레토 글 목록에는 아직 없는 글";
pub const LIB_NO_TITLE: &str = "제목 없음";
pub const LIB_HELD: &str = "곁에 둔 새 글이 있음";
pub const LIB_PICK: &str = "리베레토에서 고르기";
pub const LIB_FINISH: &str = "리베레토에서 마무리";
pub const LIB_FROM_NOTE: &str = "노트에서 보냄";
pub const LIB_FROM_SITE: &str = "리베레토에서 씀";
pub const LIB_POSTS_READING: &str = "리베레토에서 글 목록을 읽는 중입니다. 잠시 뒤 저절로 바뀝니다.";
pub const LIB_POSTS_NONE: &str = "아직 리베레토에서 글 목록을 받지 못했습니다. 이 화면을 열 때와 한 시간마다 묻습니다.";
pub const F_POSTS: &str = "글 목록";

/// 리베레토 글의 상태 글(posts.read.v1 의 state).
pub fn lib_post_state(state: &str) -> &'static str {
    match state {
        "draft" => "초안",
        "going" => "올라가는 중",
        "published" => "공개",
        "editing" => "고치는 중",
        "dropped" => "버림",
        _ => "모름",
    }
}

/// 공개 전에 채울 칸. 다섯 개까지 적고 나머지는 수만.
pub fn lib_blanks(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().map(String::as_str).take(5).collect();
    match names.len().saturating_sub(shown.len()) {
        0 => format!("{} 남음", shown.join(", ")),
        more => format!("{} 외 {more}칸 남음", shown.join(", ")),
    }
}

pub fn lib_opens(n: u64) -> String {
    format!("{n}번 읽음")
}

pub fn lib_published(day: &str) -> String {
    format!("{day} 공개")
}

pub fn lib_edited_at(when: &str) -> String {
    format!("{when} 고침")
}

pub fn lib_dropped_at(when: &str) -> String {
    format!("{when} 버림")
}

/// 나온 글의 읽음을 센 날(받는 쪽의 날짜, 둘 다 셈에 든다).
pub fn lib_opens_days(from: &str, to: &str) -> String {
    if from == to { format!("읽음은 {to} 하루") } else { format!("읽음은 {from}부터 {to}까지") }
}

/// 머리 칸의 글 목록: 글 수와 받은 때.
pub fn lib_posts_count(n: usize, read_at: Option<&str>) -> String {
    match read_at {
        Some(at) => format!("{n}편 | {at}에 받음"),
        None => "아직 받지 못함".to_owned(),
    }
}

/// 글 목록을 못 읽은 까닭(짧게). 모르는 코드는 영문 소문자, 숫자, 밑줄만 남겨 함께 적는다.
pub fn lib_posts_error(code: &str) -> String {
    match code {
        "connection_off" => "리베레토 쪽 연결이 꺼져 있습니다".to_owned(),
        "bad_token" => "리베레토가 토큰을 받지 않았습니다".to_owned(),
        "store_down" => "리베레토의 저장소가 잠깐 멈췄습니다".to_owned(),
        "dns" | "unreachable" | "transport" | "crash" => "리베레토에 닿지 않았습니다".to_owned(),
        "timeout" => "리베레토가 늦게 답했습니다".to_owned(),
        "redirect" => "리베레토가 다른 주소로 보내려 해 따라가지 않았습니다".to_owned(),
        "bad_json" | "bad_data" | "too_large" => "리베레토의 답이 약속한 모양과 다릅니다".to_owned(),
        c if c.starts_with("status_5") => "리베레토가 잠시 답하지 못했습니다".to_owned(),
        other => {
            let code: String = other.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_').take(64).collect();
            if code.is_empty() {
                "리베레토가 글 목록을 주지 않았습니다".to_owned()
            } else {
                format!("리베레토가 글 목록을 주지 않았습니다 ({code})")
            }
        }
    }
}

/// 글 목록을 못 읽었을 때 리베레토 화면의 알림. 앞서 받은 목록이 있으면 그 받은 때.
pub fn lib_posts_failed(code: &str, read_at: Option<&str>) -> String {
    let why = lib_posts_error(code);
    match read_at {
        Some(at) => format!("{why}. 아래는 마지막으로 받은 목록입니다(받은 때 {at}). 이 화면을 열 때와 한 시간마다 다시 묻습니다."),
        None => format!("{why}. 아직 글 목록을 받지 못했습니다. 이 화면을 열 때와 한 시간마다 다시 묻습니다."),
    }
}

/// 노트 화면의 리베레토 칸 한 줄(목록에 그 글이 있을 때).
pub fn lib_post_line(state: &str, extra: &[String]) -> String {
    let mut line = format!("리베레토 {}", lib_post_state(state));
    for x in extra {
        line.push_str(" | ");
        line.push_str(x);
    }
    line.push_str(" | ");
    line.push_str(LIB_ORIGIN);
    line
}

// --- 회계(모듈 ledger, 받은 내역과 마감) ---

pub const LEDGER: &str = "회계";
pub const LG_INBOX: &str = "받은 내역";
pub const LG_CLOSE: &str = "마감";
pub const LG_INBOX_TITLE: &str = "회계 받은 내역";
pub const LG_CLOSE_TITLE: &str = "회계 마감";
pub const LG_DEVICE: &str = "회계는 사람 기기에서만 엽니다. 이 기기를 승인받으면 열 수 있습니다.";
pub const LG_BOT: &str = "회계는 주인만 봅니다. 봇 토큰으로는 열지 않습니다.";
pub const LG_NO_TOKEN: &str =
    "회계를 읽고 쓰려면 주인 토큰이 필요합니다. 설정의 token_dir 에 주인 이름표의 토큰 파일이 있는지 확인해 주세요.";
pub const LG_OLD: &str = "옛 화면에서";
pub const LG_OLD_ACCOUNTS: &str = "계정";
pub const LG_TYPE_ASSET: &str = "자산";
pub const LG_TYPE_LIABILITY: &str = "부채";
pub const LG_TYPE_EQUITY: &str = "자본";
pub const LG_TYPE_INCOME: &str = "수입";
pub const LG_TYPE_EXPENSE: &str = "지출";
pub const LG_NO_COUNTERPARTY: &str = "거래처 없음";
pub const LG_NONE: &str = "없음";
pub const LG_MATCH: &str = "일치";

// 받은 내역
pub const LG_SUM_AUTO: &str = "자동 분류";
pub const LG_SUM_AUTO_TOTAL: &str = "자동 분류 합계";
pub const LG_AUTO_NOTE: &str = "확정한 뒤에도 마감 전까지는 아래 최근 확정에서 묶음째 취소할 수 있습니다.";
pub const LG_LINKS: &str = "결제수단 연결";
pub const LG_LINKS_NOTE: &str = "처음 보는 카드나 통장입니다. 한 번 고르면 다음부터 알아서 맞춥니다.";
pub const LG_MAPS: &str = "분류 짝짓기";
pub const LG_MAPS_NOTE: &str = "명세서의 분류 이름을 장부 분류에 한 번 이어 두면 다음부터 알아서 분류됩니다.";
pub const LG_CHECK: &str = "확인 필요";
pub const LG_SORTED: &str = "자동 분류";
pub const LG_RUNS: &str = "최근 확정";
pub const LG_RUNS_NOTE: &str = "취소하면 그 거래는 취소되고 내역은 다시 여기로 돌아옵니다.";
pub const LG_RUN_LOCKED: &str = "마감한 달이 있어 취소할 수 없습니다";
pub const LG_INBOX_EMPTY: &str = "새로 받은 내역이 없습니다. 명세서를 정리해 보내면 여기에 나옵니다.";
pub const LG_PICKS: &str = "고를 수 있는 값";
pub const LG_WAIT_SAME: &str = "장부에 같은 금액";
pub const LG_WAIT_SAME_HINT: &str = "이미 적어 둔 거래일 수 있습니다. 같은 거래를 누르면 받은 줄은 넣지 않고 그 거래에 잇습니다.";
pub const LG_WAIT_CATEGORY: &str = "분류 못 정함";
pub const LG_WAIT_GATEWAY: &str = "결제 통로 이름뿐";
pub const LG_WAIT_GATEWAY_HINT: &str = "토스페이처럼 결제 통로 이름만 있어서 가게를 알 수 없습니다.";
pub const LG_WAIT_LARGE: &str = "큰 금액";
pub const LG_WAIT_LARGE_HINT: &str = "자동 확정 상한보다 큰 금액입니다.";
pub const LG_WAIT_LOCKED: &str = "마감한 달";
pub const LG_WAIT_LOCKED_HINT: &str = "마감한 달의 내역입니다. 넣으려면 마감 화면에서 그 달 마감을 먼저 취소해 주세요.";
pub const LG_WAIT_OTHER: &str = "그 밖";
pub const LG_SAME_HINT: &str = "장부에 같은 금액 거래가 있습니다. 같은 거래면 받은 줄은 넣지 않고 그 거래에 잇습니다.";
pub const LG_SAME_OPEN: &str = "그 거래 보기";
pub const LG_F_CATEGORY: &str = "분류";
pub const LG_F_ENTITY: &str = "개인/사업";
pub const LG_F_MONEY: &str = "통장/카드";
pub const LG_PICK: &str = "선택";
pub const LG_PICK_NONE: &str = "선택 안 함";
pub const LG_SAVE: &str = "이 거래처는 다음에도 같은 분류";
pub const LG_PATTERN: &str = "거래처 키워드";
pub const LG_ACCEPT_ALONE: &str = "따로 확정";
pub const LG_ACT_ACCEPT: &str = "확정";
pub const LG_ACT_SAME: &str = "같은 거래";
pub const LG_ACT_SKIP: &str = "제외";
pub const LG_ACT_AUTO: &str = "한 번에 확정";
pub const LG_ACT_UNDO: &str = "확정 취소";
pub const LG_ACT_LINK: &str = "연결";
pub const LG_ACT_LOCK: &str = "마감";
pub const LG_ACT_UNLOCK: &str = "마감 취소";

// 마감
pub const LG_SUM_BLOCKING: &str = "마감 전에 정리";
pub const LG_SUM_AUTO_POSTED: &str = "한 번에 확정";
pub const LG_SUM_INBOX_LEFT: &str = "받은 내역 남음";
pub const LG_BLOCKS: &str = "마감을 막는 것";
pub const LG_CK_DRAFTS: &str = "임시 저장";
pub const LG_CK_REVIEW: &str = "검토 필요";
pub const LG_CK_RECEIPTS: &str = "영수증 없는 사업 비용";
pub const LG_CK_BALANCE: &str = "잔액 대조";
pub const LG_FIX_REVIEW: &str = "검토에서 정리";
pub const LG_FIX_BALANCES: &str = "잔액에서 맞추기";
pub const LG_FIX_FIND: &str = "찾기에서 보기";
pub const LG_FIX_INBOX: &str = "받은 내역에서 정리";
pub const LG_NOTES: &str = "알아 둘 것";
pub const LG_NOTE_AUTO: &str = "받은 내역 한 번에 확정";
pub const LG_NOTE_AUTO_HINT: &str = "마감하면 이 달이 든 확정 묶음은 받은 내역에서 취소할 수 없습니다.";
pub const LG_NOTE_INBOX: &str = "받은 내역";
pub const LG_NOTE_INBOX_HINT: &str = "마감한 달의 받은 내역은 넣을 수 없습니다.";
pub const LG_WHY_BLOCKED: &str = "위의 막는 것을 정리하면 마감할 수 있습니다.";
pub const LG_WHY_EMPTY: &str = "이 달에는 확정한 거래가 없습니다. 거래가 있어야 마감합니다.";
pub const LG_REASON: &str = "마감 취소 사유";
pub const LG_REASON_HINT: &str = "취소한 까닭은 장부 기록에 남습니다.";
pub const LG_INTEGRITY_OK: &str = "회계 검사: 이상 없음";
pub const LG_INTEGRITY_BAD: &str = "회계 검사에서 문제가 나왔습니다. 옛 화면의 시스템 화면을 확인해 주세요.";
pub const LG_MONTHS: &str = "달";
pub const LG_MONTHS_OLDER: &str = "지난 달 더보기";
pub const LG_MONTH_LOCKED: &str = "마감";
pub const LG_MONTH_OPEN: &str = "열림";
pub const LG_MONTH_CHANGED: &str = "마감 뒤 변경됨";
// 회계 둘째 묶음(2026-12-28): 검토, 거래 하나, 잔액, 영수증
pub const LG_REVIEW: &str = "검토";
pub const LG_BALANCES: &str = "잔액";
pub const LG_REVIEW_TITLE: &str = "회계 검토";
pub const LG_BALANCES_TITLE: &str = "회계 잔액";
pub const LG_TXN_TITLE: &str = "회계 거래";
pub const LG_SUM_WAITING: &str = "검토할 거래";
pub const LG_SUM_DRAFTS: &str = "임시 저장";
pub const LG_SUM_GROUPS: &str = "거래처 묶음";
pub const LG_SUM_SINGLES: &str = "개별 확인";
pub const LG_SUM_HELD: &str = "가져오기 보류";
pub const LG_REVIEW_EMPTY: &str = "검토할 거래가 없습니다.";
pub const LG_DRAFTS: &str = "임시 저장";
pub const LG_HELD: &str = "가져오기 보류";
pub const LG_HELD_NOTE: &str = "시트에서 가져올 때 분류가 맞지 않은 거래입니다. 거래를 열어 계정을 바꿔 주세요.";
pub const LG_GROUPS: &str = "거래처별 분류";
pub const LG_SINGLES: &str = "개별 확인";
pub const LG_RULES: &str = "자동 분류 규칙";
pub const LG_RULES_EMPTY: &str = "쓰는 규칙이 없습니다.";
pub const LG_RULE_BADGE: &str = "규칙 제안";
pub const LG_KEEP: &str = "그대로";
pub const LG_SAVE_RULE: &str = "다음에도 같은 분류 제안";
pub const LG_ACT_POST: &str = "확정";
pub const LG_ACT_DISCARD: &str = "삭제";
pub const LG_ACT_CONFIRM: &str = "확인";
pub const LG_ACT_RECHECK: &str = "검토 필요로 표시";
pub const LG_ACT_UNVERIFIED: &str = "확인 못 함";
pub const LG_ACT_RECLASS: &str = "일괄 수정";
pub const LG_ACT_RULE_DROP: &str = "규칙 삭제";
pub const LG_ACT_OPEN_TXN: &str = "거래 보기";
pub const LG_ACT_REDO: &str = "고쳐서 저장";
pub const LG_ACT_VOID: &str = "거래 취소";
pub const LG_ACT_RECEIPT: &str = "영수증 붙이기";
pub const LG_ACT_RECEIPT_DROP: &str = "빼기";
pub const LG_ACT_OPENING: &str = "잔액 맞추기";
pub const LG_T_AMOUNT: &str = "금액";
pub const LG_T_DATE: &str = "날짜";
pub const LG_T_STATE: &str = "상태";
pub const LG_T_REVIEW: &str = "검토";
pub const LG_ST_DRAFT: &str = "임시 저장";
pub const LG_ST_POSTED: &str = "확정";
pub const LG_ST_VOID: &str = "취소";
pub const LG_RV_NEEDS: &str = "검토 필요";
pub const LG_RV_UNVERIFIED: &str = "확인 못 함";
pub const LG_RV_DONE: &str = "완료";
pub const LG_T_COUNTERPARTY: &str = "거래처";
pub const LG_T_MEMO: &str = "메모";
pub const LG_T_VOID_REASON: &str = "취소 사유";
pub const LG_T_ADJUSTS: &str = "원래 거래";
pub const LG_T_FACTS: &str = "거래 내용";
pub const LG_LINES: &str = "거래 줄";
pub const LG_DEBIT: &str = "차변";
pub const LG_CREDIT: &str = "대변";
pub const LG_EDIT: &str = "거래 고치기";
pub const LG_EDIT_NOTE: &str = "고친 거래를 새로 확정하고 원래 거래는 취소합니다. 줄을 빼려면 그 줄 금액을 비웁니다.";
pub const LG_F_DATE: &str = "날짜";
pub const LG_F_ACCOUNT: &str = "계정";
pub const LG_F_SIDE: &str = "차변/대변";
pub const LG_F_AMOUNT: &str = "금액";
pub const LG_F_REASON: &str = "고친 까닭";
pub const LG_VOID: &str = "거래 취소";
pub const LG_VOID_NOTE: &str = "취소한 거래는 장부에서 빠지고 기록만 남습니다.";
pub const LG_RECEIPTS: &str = "영수증";
pub const LG_RECEIPTS_NOTE: &str = "사진이나 PDF, 10MB까지 붙입니다.";
pub const LG_RECEIPTS_NONE: &str = "붙인 영수증이 없습니다.";
pub const LG_F_FILE: &str = "파일";
pub const LG_SUM_OFF: &str = "차이 있음";
pub const LG_SUM_UNCHECKED: &str = "대조 안 함";
pub const LG_BAL_NOTE: &str = "은행, 카드 앱의 잔액을 넣으면 차이를 기초 잔액으로 맞춥니다.";
pub const LG_BAL_EMPTY: &str = "통장이나 카드 계정이 없습니다.";
pub const LG_BAL_NONE: &str = "대조한 잔액 없음";
pub const LG_BAL_NEG: &str = "통장 잔액이 0보다 적습니다. 빠진 입금이 없는지 확인해 주세요.";
pub const LG_BAL_WARN: &str = "확인 필요";
pub const LG_BAL_NOW: &str = "장부 잔액";
pub const LG_BAL_OWED: &str = "갚을 금액";
pub const LG_F_BALANCE: &str = "그날 잔액";
pub const LG_F_OWED: &str = "그날 갚을 금액";
// 회계 셋째 묶음(2026-12-28): 내역(달마다), 손으로 넣기, 통계, 찾기
pub const LG_TXNS: &str = "내역";
pub const LG_REPORT: &str = "통계";
pub const LG_FIND: &str = "찾기";
pub const LG_TXNS_TITLE: &str = "회계 내역";
pub const LG_REPORT_TITLE: &str = "회계 통계";
pub const LG_FIND_TITLE: &str = "회계 찾기";
pub const LG_SUM_INCOME: &str = "수입";
pub const LG_SUM_EXPENSE: &str = "지출";
pub const LG_SUM_NET: &str = "차액";
pub const LG_TXNS_EMPTY: &str = "이 달 내역이 없습니다.";
pub const LG_ADD: &str = "내역 추가";
pub const LG_ACT_ADD: &str = "저장";
pub const LG_ACT_ADD_DRAFT: &str = "임시 저장";
/// 내역 추가의 분류 칸에서 이체(받는 통장, 카드)를 묶은 이름.
pub const LG_GROUP_MOVE: &str = "이체(받는 통장/카드)";
/// 거래처도 메모도 없는 이체 줄의 이름.
pub const LG_MOVE: &str = "이체";
pub const LG_F_VAT: &str = "부가세";
pub const LG_F_VAT_AMOUNT: &str = "세액";
pub const LG_VAT10: &str = "세액을 금액의 11분의 1로 계산";
pub const LG_PREV_MONTH: &str = "앞 달";
pub const LG_NEXT_MONTH: &str = "다음 달";
pub const LG_PREV_YEAR: &str = "앞 해";
pub const LG_NEXT_YEAR: &str = "다음 해";
pub const LG_REPORT_ALL: &str = "전체";
pub const LG_REPORT_MONTHS: &str = "월별 수입 지출";
pub const LG_REPORT_CATS: &str = "분류별";
pub const LG_REPORT_PROJECTS: &str = "프로젝트별";
pub const LG_REPORT_VAT: &str = "부가세 요약";
pub const LG_REPORT_VAT_NOTE: &str = "참고용입니다. 신고는 세무사와 홈택스에서 합니다.";
pub const LG_REPORT_VAT_MISSING: &str = "부가세 계정이 없어 세액을 계산하지 못합니다.";
pub const LG_REPORT_EMPTY: &str = "확정한 내역이 없습니다.";
pub const LG_COL_MONTH: &str = "달";
pub const LG_COL_TOTAL: &str = "합계";
pub const LG_COL_CATEGORY: &str = "분류";
pub const LG_COL_AMOUNT: &str = "금액";
pub const LG_COL_SHARE: &str = "비중";
pub const LG_COL_PROJECT: &str = "프로젝트";
pub const LG_COL_PERIOD: &str = "기간";
pub const LG_COL_SALES: &str = "매출 공급가액";
pub const LG_COL_OUTPUT: &str = "매출세액";
pub const LG_COL_INPUT: &str = "매입세액";
pub const LG_COL_VAT_NET: &str = "납부세액";
pub const LG_NO_PROJECT: &str = "프로젝트 없음";
pub const LG_GONE_PROJECT: &str = "지운 프로젝트";
pub const LG_SHARE_SMALL: &str = "1% 미만";
pub const LG_FIND_Q: &str = "찾을 말";
pub const LG_FIND_MORE: &str = "기간, 금액, 계정, 상태";
pub const LG_F_FROM: &str = "시작일";
pub const LG_F_TO: &str = "종료일";
pub const LG_F_MIN: &str = "최소 금액";
pub const LG_F_MAX: &str = "최대 금액";
pub const LG_F_STATE: &str = "상태";
pub const LG_ALL_ACCOUNTS: &str = "모든 계정";
pub const LG_ALL_STATES: &str = "모든 상태";
pub const LG_FIND_CLEAR: &str = "모두 지우기";
pub const LG_FIND_INTRO: &str = "거래처, 메모, 분류 이름, 금액으로 찾습니다. 숫자만 넣으면 그 금액인 거래도 찾습니다.";
pub const LG_FIND_BAD: &str =
    "칸을 확인해 주세요. 날짜는 2026-12-28 꼴, 금액은 숫자로 넣고, 시작일은 종료일보다 앞, 최소 금액은 최대 금액보다 작아야 합니다.";
pub const LG_FIND_NONE: &str = "찾은 내역이 없습니다.";
pub const LG_SUM_FOUND: &str = "찾은 거래";
pub const LG_SUM_IN: &str = "들어온 돈";
pub const LG_SUM_OUT: &str = "나간 돈";

/// 해(`2026년`).
pub fn lg_year(y: i32) -> String {
    format!("{y}년")
}

/// 내역의 하루 머리(`12월 28일 월`).
pub fn lg_day(m: i8, d: i8, w: Weekday) -> String {
    format!("{m}월 {d}일 {}", weekday_short(w))
}

/// 이체 한 줄(`생활 통장에서 예시 카드로`).
pub fn lg_move(from: &str, to: &str) -> String {
    format!("{from}에서 {to}로")
}

/// 지난달과 견준 줄의 머리. 이번 달이면 지난달의 같은 날까지와 견준다(`11월 이맘때`).
pub fn lg_vs_base(month: i8, same_day: bool) -> String {
    if same_day { format!("{month}월 이맘때") } else { format!("{month}월") }
}

/// 지난달과 견준 한 칸(`지출 12,000 적음`). `diff` 는 쉼표 붙인 차이(부호 없음)이고 `more` 는 많은지, 같으면 None.
pub fn lg_vs(name: &str, diff: &str, more: Option<bool>) -> String {
    match more {
        Some(true) => format!("{name} {diff} 많음"),
        Some(false) => format!("{name} {diff} 적음"),
        None => format!("{name} 같음"),
    }
}

/// 지난달과 견준 한 줄(`11월 이맘때보다 수입 5,000 많음 | 지출 12,000 적음`).
pub fn lg_versus(base: &str, parts: &[String]) -> String {
    format!("{base}보다 {}", parts.join(" | "))
}

pub fn lg_drafts_out(n: usize) -> String {
    format!("임시 저장 {n}건은 빠져 있습니다.")
}

pub fn lg_share(p: i128) -> String {
    format!("{p}%")
}

/// 그림 눈금(만 원 단위로 떨어지면 `250만`).
pub fn lg_tick(v: &str, man: bool) -> String {
    if man { format!("{v}만") } else { v.to_owned() }
}

/// 부가세 기간 이름(`1분기`, `1기(1~6월)`).
pub fn lg_vat_period(p: &str) -> String {
    match p {
        "H1" => "1기(1~6월)".to_owned(),
        "H2" => "2기(7~12월)".to_owned(),
        q => format!("{}분기", q.trim_start_matches('Q')),
    }
}

/// 달 이름(`3월`).
pub fn lg_month_name(k: u8) -> String {
    format!("{k}월")
}

/// 월별 막대 그림의 풀이(화면 읽기). `im`, `xm` 은 달 수(`3`)다.
pub fn lg_chart_label(year: i32, im: &str, iv: &str, xm: &str, xv: &str) -> String {
    format!(
        "{year}년 월별 수입과 지출 막대 그림. 수입이 가장 큰 달은 {im}월 {iv}, 지출이 가장 큰 달은 {xm}월 {xv}. 달마다 값은 아래 표에 있습니다."
    )
}

pub fn lg_cat_caption(title: &str, sum: &str) -> String {
    format!("{title} {sum}")
}

pub fn lg_find_cut(n: usize) -> String {
    format!("앞의 {n}건만 보입니다. 거름을 더 좁혀 주세요.")
}

/// 찾기의 계정 고르기에서 보관한 계정 이름.
pub fn lg_archived(name: &str) -> String {
    format!("{name} (보관)")
}

pub fn lg_months(n: usize) -> String {
    format!("{n}달")
}

pub fn lg_count(n: usize) -> String {
    format!("{n}건")
}

pub fn lg_left(n: usize) -> String {
    format!("{n}건 남음")
}

pub fn lg_to_fix(n: usize) -> String {
    format!("{n}건 정리 필요")
}

pub fn lg_mismatch(n: usize) -> String {
    format!("{n}건 불일치")
}

pub fn lg_run(n: usize) -> String {
    format!("{n}건 확정")
}

/// 한 번에 확정 단추의 글.
pub fn lg_auto_button(n: usize) -> String {
    format!("{n}건 확정")
}

pub fn lg_lock_button(month: &str) -> String {
    format!("{month} 마감")
}

pub fn lg_post_all(n: usize) -> String {
    format!("{n}건 모두 확정")
}

pub fn lg_confirm_all(n: usize) -> String {
    format!("{n}건 모두 확인")
}

pub fn lg_rule_hint(pattern: &str) -> String {
    format!("규칙 {pattern}에 따라 미리 골랐습니다.")
}

/// 묶음 머리의 둘째 줄: 지금 분류(와 개인/사업).
pub fn lg_group_now(now: &str) -> String {
    format!("지금 {now}")
}

pub fn lg_line(n: usize) -> String {
    format!("줄 {n}")
}

/// 마지막 잔액 대조 한 줄. `state` 는 일치나 차이.
pub fn lg_checked(day: &str, real: &str, state: &str) -> String {
    format!("{day} 실제 {real} | {state}")
}

pub fn lg_diff(x: &str) -> String {
    format!("차이 {x}")
}

pub fn lg_txn_name(id: &str) -> String {
    format!("거래 {id}")
}

pub fn lg_side(side: &str) -> &'static str {
    if side == "in" { LG_TYPE_INCOME } else { LG_TYPE_EXPENSE }
}

pub fn lg_large_hint(top: &str) -> String {
    format!("{top}원보다 큰 금액입니다.")
}

pub fn lg_balance_line(name: &str, day: &str, real: &str, book: &str) -> String {
    format!("{name} | {day} | 실제 {real} | 장부 {book}")
}

pub fn lg_locked_note(month: &str) -> String {
    format!("{month}은 마감했습니다. 고칠 것은 열린 달에 조정 거래로 넣어 주세요.")
}

// 회계 넷째 묶음(2026-12-29): 계정, 개인/사업, 시작 세트
pub const LG_ACCOUNTS: &str = "계정";
pub const LG_ACCOUNTS_TITLE: &str = "회계 계정";
pub const LG_KIND_ASSET: &str = "자산(통장, 현금)";
pub const LG_KIND_LIABILITY: &str = "부채(카드, 대출)";
pub const LG_UNUSED: &str = "미사용";
pub const LG_VAT_IN: &str = "부가세대급금";
pub const LG_VAT_OUT: &str = "부가세예수금";
pub const LG_ENT_HOME: &str = "개인";
pub const LG_ENT_BIZ: &str = "사업";
pub const LG_ENT_SPOUSE: &str = "배우자 사업";
pub const LG_STARTER: &str = "회계 시작하기";
pub const LG_ACCOUNT_ADD: &str = "계정 추가";
pub const LG_ENTITY_ADD: &str = "개인/사업 추가";
pub const LG_ACCOUNTS_EMPTY: &str = "계정이 없습니다.";
pub const LG_KEPT: &str = "보관한 계정";
pub const LG_ENTITIES: &str = "개인/사업";
pub const LG_ENTITIES_EMPTY: &str = "개인/사업이 없습니다.";
pub const LG_F_NAME: &str = "이름";
pub const LG_F_KIND: &str = "종류";
pub const LG_F_INSTITUTION: &str = "기관";
pub const LG_F_HOLDER: &str = "명의";
pub const LG_ACT_ACCOUNT_ADD: &str = "추가";
pub const LG_ACT_SAVE: &str = "저장";
pub const LG_ACT_KEEP: &str = "보관";
pub const LG_ACT_UNKEEP: &str = "보관 해제";
pub const LG_ACT_STARTER: &str = "시작 세트 만들기";
/// 거래 줄이 있는 계정의 고치기 칸(종류 칸이 없는 까닭).
pub const LG_KIND_FIXED: &str = "거래가 있어 종류는 바꿀 수 없습니다.";
/// 보관 단추 옆(되돌릴 수 있지만 고르기 칸에서 사라지는 결과).
pub const LG_KEEP_NOTE: &str = "보관하면 고르기 칸과 잔액 화면에서 빠집니다. 거래 기록은 남습니다.";
/// 이관 보류 계정을 펼쳤을 때(고치지 않는 까닭).
pub const LG_HELD_ACCOUNT: &str = "가져오기 보류 계정은 고치지 않습니다. 검토에서 거래를 다른 계정으로 옮겨 주세요.";

/// 계정 줄의 둘째 줄: 그 계정을 쓰는 거래 줄 수.
pub fn lg_uses(n: &str) -> String {
    format!("사용 {n}회")
}

/// 계정, 개인/사업 수.
pub fn lg_items(n: usize) -> String {
    format!("{n}개")
}

/// 시작 세트 안내: 만드는 이름들.
pub fn lg_starter_note(names: &str) -> String {
    format!("{names}을 한 번에 만듭니다. 만든 뒤 이름을 고치거나 보관할 수 있습니다.")
}

/// 회계 쓰기가 끝난 뒤의 알림. `n` 은 건수, `month` 는 `2026년 12월`.
pub fn lg_did(code: &str, n: usize, month: &str) -> String {
    match code {
        "ledger_accepted" => "확정했습니다.".to_owned(),
        "ledger_rule" => "확정했습니다. 이 거래처는 다음에도 같은 분류로 들어갑니다.".to_owned(),
        "ledger_auto" => format!("{n}건 확정했습니다."),
        "ledger_same" => "같은 거래에 이었습니다. 받은 줄은 장부에 넣지 않았습니다.".to_owned(),
        "ledger_skipped" => "제외했습니다.".to_owned(),
        "ledger_undone" => "확정 묶음을 취소했습니다. 내역은 다시 받은 내역으로 돌아왔습니다.".to_owned(),
        "ledger_instrument" => "결제수단을 이었습니다. 같은 이름은 다음부터 알아서 맞춥니다.".to_owned(),
        "ledger_map" => "분류를 이었습니다. 같은 이름은 다음부터 알아서 분류합니다.".to_owned(),
        "ledger_locked" => format!("{month}을 마감했습니다."),
        "ledger_unlocked" => format!("{month} 마감을 취소했습니다."),
        "ledger_posted" => format!("{n}건 확정했습니다."),
        "ledger_discarded" => "임시 저장을 지웠습니다.".to_owned(),
        "ledger_reviewed" => "확인했습니다.".to_owned(),
        "ledger_marked" => "검토 필요로 표시했습니다.".to_owned(),
        "ledger_unverified" => "확인 못 함으로 끝냈습니다.".to_owned(),
        "ledger_reclassed" => format!("{n}건 고쳐 확인했습니다."),
        "ledger_reclass_rule" => format!("{n}건 고쳐 확인했습니다. 이 거래처는 다음에도 같은 분류를 제안합니다."),
        "ledger_confirmed" => format!("{n}건 확인했습니다."),
        "ledger_rule_dropped" => "규칙을 지웠습니다.".to_owned(),
        "ledger_redone" => "고친 거래를 확정하고 원래 거래는 취소했습니다.".to_owned(),
        "ledger_voided" => "거래를 취소했습니다.".to_owned(),
        "ledger_receipt" => "영수증을 붙였습니다.".to_owned(),
        "ledger_receipt_dropped" => "영수증을 뺐습니다.".to_owned(),
        "ledger_opened" => "잔액을 맞췄습니다. 차이는 기초 잔액 거래로 넣었습니다.".to_owned(),
        "ledger_balance_same" => "장부 잔액과 같습니다. 대조한 잔액만 적어 두었습니다.".to_owned(),
        "ledger_added" => "저장했습니다.".to_owned(),
        "ledger_drafted" => "임시 저장했습니다. 검토에서 확정합니다.".to_owned(),
        "ledger_account_added" => "계정을 추가했습니다.".to_owned(),
        "ledger_account_saved" => "저장했습니다.".to_owned(),
        "ledger_account_kept" => "보관했습니다. 거래 기록은 남습니다.".to_owned(),
        "ledger_account_back" => "보관을 풀었습니다. 고르기 칸에 다시 나옵니다.".to_owned(),
        "ledger_entity_added" => "개인/사업을 추가했습니다.".to_owned(),
        "ledger_started_set" => format!("계정 {n}개를 만들었습니다."),
        "ledger_post_held" => "임시 저장까지 했고 확정은 끊겼습니다. 다시 넣지 말고 검토에서 확인해 주세요.".to_owned(),
        _ => String::new(),
    }
}

/// 회계 쓰기를 받지 않은 까닭. 회계 밖의 코드는 공용 글(`reason`)이다.
pub fn lg_say(code: &str) -> &'static str {
    match code {
        "ledger_need_category" => "분류를 골라 주세요.",
        "ledger_need_account" => "통장이나 카드를 골라 주세요.",
        "ledger_need_pattern" => "다음에도 같은 분류로 넣으려면 거래처 키워드를 넣어 주세요.",
        "ledger_need_reason" => "마감 취소 사유를 넣어 주세요.",
        "ledger_auto_changed" => "그사이 자동 분류 건수가 바뀌었습니다. 다시 보고 확정해 주세요.",
        "ledger_not_waiting" => "이미 정한 내역입니다. 다시 읽은 목록을 봐 주세요.",
        "ledger_unknown_instrument" => "결제수단이 아직 통장이나 카드에 이어지지 않았습니다. 위 결제수단 연결부터 해 주세요.",
        "ledger_period_locked" => "마감한 달이라 넣지 못했습니다. 그 달 마감을 먼저 취소해 주세요.",
        "ledger_lock_blocked" => "아직 마감을 막는 것이 남았습니다.",
        "ledger_already_locked" => "이미 마감한 달입니다.",
        "ledger_not_locked" => "마감하지 않은 달입니다.",
        "ledger_run_changed" => "묶음 안의 거래가 그사이 바뀌어 취소하지 못했습니다. 옛 화면 내역에서 확인해 주세요.",
        "ledger_already_matched" => "그 거래는 이미 다른 받은 줄에 이어져 있습니다.",
        "ledger_not_posted" => "확정한 거래가 아닙니다. 다시 읽은 화면을 봐 주세요.",
        "ledger_unknown_account" => "없거나 보관한 계정입니다.",
        "ledger_unknown_entity" => "없거나 보관한 개인/사업입니다.",
        "ledger_gateway_rule" => "결제 통로 이름은 거래처 규칙으로 남기지 못합니다. 다음에도 같은 분류를 끄고 확정해 주세요.",
        "ledger_invalid" => "장부가 받지 않는 값입니다. 고른 것을 다시 확인해 주세요.",
        "ledger_not_found" => "그 내역을 찾지 못했습니다. 이미 정했을 수 있습니다.",
        "ledger_version_changed" => "그사이 거래가 바뀌었습니다. 다시 읽은 화면을 보고 해 주세요.",
        "ledger_unbalanced" => "차변 합과 대변 합이 맞지 않습니다.",
        "ledger_need_lines" => "계정과 금액을 넣은 줄이 둘 이상이어야 합니다.",
        "ledger_line_account" => "금액을 넣은 줄에 계정을 골라 주세요.",
        "ledger_bad_amount" => "금액은 0보다 큰 원 단위 숫자로 넣어 주세요.",
        "ledger_bad_date" => "날짜는 2026-12-28 꼴로 넣어 주세요.",
        "ledger_held_account" => "가져오기 보류 계정을 다른 계정으로 바꿔 주세요.",
        "ledger_need_void_reason" => "취소 사유를 넣어 주세요.",
        "ledger_need_file" => "붙일 파일을 골라 주세요.",
        "ledger_big_file" => "파일이 10MB보다 큽니다.",
        "ledger_bad_file" => "사진이나 PDF만 붙입니다.",
        "ledger_need_balance" => "잔액을 원 단위 숫자로 넣어 주세요.",
        "ledger_need_items" => "묶음에 거래가 없습니다. 다시 읽은 화면을 봐 주세요.",
        "ledger_txn_closed" => "취소한 거래입니다.",
        "ledger_txn_posted" => "확정한 거래라 그대로 고치지 못합니다. 거래 고치기를 써 주세요.",
        "ledger_not_draft" => "임시 저장이 아닙니다. 이미 확정했거나 지웠을 수 있습니다.",
        "ledger_not_simple" => "여러 줄 거래라 묶음으로 고치지 못합니다. 거래를 열어 고쳐 주세요.",
        "ledger_not_migrated" => "확인 못 함은 시트에서 가져온 거래에만 씁니다.",
        "ledger_no_vat_account" => "부가세 계정이 없습니다. 옛 화면 계정에서 먼저 만들어 주세요.",
        "ledger_not_a_project" => "없는 프로젝트입니다.",
        "ledger_same_account" => "통장/카드와 받는 통장/카드가 같습니다.",
        "ledger_bad_vat" => "세액은 금액보다 작은 원 단위 숫자로 넣어 주세요.",
        "ledger_bad_kind" => "통장/카드에는 통장이나 카드를 골라 주세요.",
        "ledger_need_name" => "이름을 넣어 주세요.",
        "ledger_bad_type" => "종류를 골라 주세요.",
        "ledger_account_taken" => "같은 종류에 같은 이름의 계정이 있습니다.",
        "ledger_account_in_use" => "거래가 있는 계정은 종류를 바꾸지 못합니다.",
        "ledger_vat_taken" => "같은 부가세 역할의 계정이 이미 있습니다. 그 계정을 먼저 보관해 주세요.",
        "ledger_entity_taken" => "같은 이름의 개인/사업이 있습니다.",
        "ledger_started" => "이미 계정이 있어 시작 세트를 만들지 않았습니다.",
        "ledger_busy" => "같은 양식을 넣는 중입니다. 잠시 뒤 새로 열어 보세요.",
        "ledger_no_token" => LG_NO_TOKEN,
        other => reason(other),
    }
}

// 기억 화면(`/about/_memory`, 2026-12-28 옛 화면 /memory 에서 옮김): 거르기, 제안 받아들이기(하나, 한꺼번에, 대체하며), 봇에게 줄 글,
// 봇마다 마지막으로 읽은 때
pub const MEM_ALL: &str = "모두";
pub const MEM_PROPOSALS: &str = "제안";
pub const MEM_CONFIRMED: &str = "확인한 기억";
pub const MEM_LOOK: &str = "거르기";
pub const MEM_LOOK_CLEAR: &str = "거르기 풀기";
pub const MEM_KIND: &str = "종류";
pub const MEM_AREA: &str = "영역";
pub const MEM_BY: &str = "남긴 쪽";
pub const MEM_GUESSED: &str = "짐작";
pub const MEM_ORDERLIKE: &str = "지시처럼 보임";
pub const MEM_NO_AREA: &str = "영역 없음";
pub const MEM_PINNED: &str = "고정";
pub const MEM_PROPOSAL_MARK: &str = "제안";
pub const MEM_SUPERSEDES: &str = "대체한 기억";
pub const MEM_SUPERSEDED_BY: &str = "이 기억을 대체함";
pub const MEM_HIDDEN: &str = "다른 봇에게는 안 나갑니다(대체됐거나 바깥에서 받은 글)";
pub const MEM_LIKE: &str = "비슷한 기억";
pub const MEM_REPLACE: &str = "대체하며 받아들이기";
pub const MEM_PICKED_ACCEPT: &str = "고른 것 받아들이기";
pub const MEM_UNPICK: &str = "고르기 풀기";
pub const MEM_PICK: &str = "고르기";
pub const MEM_BODY_MORE: &str = "전문 펼치기";
pub const MEM_BODY_LESS: &str = "접기";
pub const MEM_OPEN: &str = "열기";
pub const MEM_EMPTY: &str = "기억이 아직 없습니다";
pub const MEM_EMPTY_LOOK: &str = "맞는 기억이 없습니다";
pub const MEM_BRIEF: &str = "봇에게 줄 글";
pub const MEM_BRIEF_NOTE: &str = "민감한 글과 가린 영역은 뺐습니다.";
pub const MEM_BRIEF_FAIL: &str = "봇에게 줄 글을 읽지 못했습니다. 다시 열어 주세요.";
pub const MEM_COPY: &str = "복사";
pub const MEM_COPIED: &str = "복사했습니다";
pub const MEM_READS: &str = "봇마다 마지막으로 읽은 때";
pub const MEM_READS_EMPTY: &str = "아직 토큰으로 읽은 봇이 없습니다";
pub const MEM_NEVER: &str = "안 읽음";
pub const MEM_NO_TOKEN: &str = "토큰 없음";
pub const MEM_STALE: &str = "7일 넘게 안 읽음";

pub fn mem_areas(names: &str) -> String {
    format!("영역 {names}")
}

/// 그 프로젝트 세션에만 싣는 기억. 프로젝트 이름이 없으면 이름 없이.
pub fn mem_project_only(project: &str) -> String {
    if project.is_empty() { "프로젝트 전용".to_owned() } else { format!("프로젝트 전용: {project}") }
}

pub fn mem_pick_all(n: usize) -> String {
    format!("{n}개 모두 고르기")
}

/// 「모두 고르기」가 고르지 않는 제안 수(배지가 붙은 것).
pub fn mem_solo(n: usize) -> String {
    format!("짐작이나 지시처럼 보이는 {n}개는 하나씩 골라 주세요")
}

pub fn mem_last(at: &str) -> String {
    format!("마지막 {at}")
}

pub fn mem_today(n: usize) -> String {
    format!("오늘 {n}")
}

pub fn mem_week(n: usize) -> String {
    format!("7일 {n}")
}

pub fn mem_stale_n(n: usize) -> String {
    format!("7일 넘게 안 읽은 봇 {n}")
}

/// 기억 쓰기가 끝난 뒤의 알림. `n` 은 받아들인 수, `skip` 은 그사이 바뀌어 둔 수.
pub fn mem_did(code: &str, n: usize, skip: usize) -> String {
    let left = if skip > 0 { format!(" {skip}개는 그사이 바뀌어 그대로 두었습니다.") } else { String::new() };
    match code {
        "memory_confirmed" if n == 1 => format!("받아들였습니다.{left}"),
        "memory_confirmed" if n == 0 => format!("받아들인 제안이 없습니다.{left}"),
        "memory_confirmed" => format!("{n}개 받아들였습니다.{left}"),
        "memory_replaced" => "옛 기억을 대체하며 받아들였습니다.".to_owned(),
        _ => did(code, ""),
    }
}

/// 기억 쓰기의 거절 글. 기억만의 까닭이 아니면 공용 글이다.
pub fn mem_say(code: &str) -> &'static str {
    match code {
        "memory_not_proposal" => "이미 받아들였거나 기억 제안이 아닙니다. 다시 읽은 화면을 봐 주세요.",
        "memory_not_confirmed" => "대체할 기억이 확인한 기억이 아닙니다.",
        "memory_none" => "받아들일 제안을 골라 주세요.",
        "memory_too_many" => "한 번에 200개까지 받아들입니다.",
        "memory_self" => "같은 기억으로는 대체하지 못합니다.",
        c => reason(c),
    }
}

// --- 원고(모듈 manuscript, 2026-12-28 옛 화면 /write 에서 첫 묶음을 옮김) ---
pub const MS: &str = "원고";
pub const MS_EMPTY: &str = "원고가 아직 없습니다";
pub const MS_KEPT: &str = "보관한 원고";
pub const MS_TOC: &str = "차례";
pub const MS_TOC_EMPTY: &str = "글이 아직 없습니다";
pub const MS_OUT: &str = "제외";
pub const MS_TRASH: &str = "휴지통";
pub const MS_IN_TRASH: &str = "휴지통에 있음";
pub const MS_ADD: &str = "새 글";
pub const MS_F_TITLE: &str = "제목";
pub const MS_F_KIND: &str = "종류";
pub const MS_F_WHERE: &str = "넣을 곳";
pub const MS_ACT_ADD: &str = "추가";
pub const MS_FILES: &str = "파일로 받기";
pub const MS_FILES_ONE: &str = "이 글만 파일로 받기";
pub const MS_PREV: &str = "앞 글";
pub const MS_NEXT: &str = "다음 글";
pub const MS_EDIT: &str = "고치기";
pub const MS_F_SYNOPSIS: &str = "줄거리";
pub const MS_F_STATUS: &str = "진행";
pub const MS_F_INCLUDE: &str = "원고에 넣기";
pub const MS_F_BODY: &str = "본문";
pub const MS_NO_STATUS: &str = "없음";
pub const MS_ACT_SAVE: &str = "저장";
pub const MS_MOVE: &str = "옮기기";
pub const MS_F_TO: &str = "옮길 곳";
pub const MS_ACT_MOVE: &str = "옮기기";
pub const MS_ACT_UP: &str = "한 칸 앞으로";
pub const MS_ACT_DOWN: &str = "한 칸 뒤로";
pub const MS_OLD: &str = "옛 화면";
pub const MS_OLD_BOOK: &str = "원고 화면";
pub const MS_READ: &str = "이어 보기";
pub const MS_READ_HERE: &str = "여기부터 이어 보기";
pub const MS_READ_EMPTY: &str = "이어 볼 글이 없습니다. 제외한 글과 자료는 넣지 않습니다.";
pub const MS_READ_FIRST: &str = "처음부터";
pub const MS_READ_MORE: &str = "더 보기";
pub const MS_LIB: &str = "자료";
pub const MS_LIB_NONE: &str = "연결한 자료가 없습니다";
pub const MS_LIB_PICK: &str = "자료 연결";
pub const MS_SHELVES: &str = "자료집";
pub const MS_SHELVES_PICK: &str = "자료집 연결";
pub const MS_SHELVES_NONE: &str = "이은 자료집이 없습니다";
pub const MS_LOCAL: &str = "이 원고 안의 시트";
pub const MS_SHELF_EMPTY: &str = "시트가 아직 없습니다";
pub const MS_SHEET_ADD: &str = "시트 추가";
// 원고 스냅샷(2026-12-29 옛 화면 스냅샷 칸에서 옮김)
pub const MS_SNAPS: &str = "스냅샷";
pub const MS_SNAP_LIST: &str = "저장한 스냅샷";
pub const MS_SNAP_EMPTY: &str = "저장한 스냅샷이 없습니다";
pub const MS_SNAP_NEW: &str = "새 스냅샷";
pub const MS_SNAP_UNNAMED: &str = "이름 없음";
pub const MS_F_SNAP_NAME: &str = "이름";
pub const MS_SNAP_COMPARE: &str = "지금 글과 비교";
pub const MS_SNAP_READ: &str = "스냅샷 글";
pub const MS_SNAP_SAME: &str = "지금 글과 같습니다.";
pub const MS_SNAP_BLANK: &str = "본문이 비어 있습니다.";
pub const MS_SNAP_CUT: &str = "글이 길어 앞만 보입니다.";
pub const MS_ACT_SNAP: &str = "지금 글 저장";
pub const MS_ACT_SNAP_NAME: &str = "이름 바꾸기";
pub const MS_ACT_RESTORE: &str = "이 스냅샷으로 되돌리기";
pub const MS_PIECE_MORE: &str = "이 글";

/// 새 글의 종류 이름.
pub fn ms_role(role: &str) -> &'static str {
    match role {
        "chapter" | "folder" => "장",
        "episode" => "회차",
        "character" => "인물",
        "place" => "장소",
        "item" => "아이템",
        "lore" => "설정",
        _ => "장면",
    }
}

pub fn ms_episode(no: i128) -> String {
    format!("{no}화")
}

pub fn ms_chars(n: &str) -> String {
    format!("{n}자")
}

/// 글자 수와 목표.
pub fn ms_chars_of(n: &str, target: &str) -> String {
    format!("{n} / {target}자")
}

pub fn ms_episodes(n: i128) -> String {
    format!("회차 {n}")
}

pub fn ms_count(pieces: usize, chars: &str) -> String {
    format!("글 {pieces} | {chars}자")
}

pub fn ms_edited(day: &str) -> String {
    format!("{day} 수정")
}

/// 옮길 곳 이름: 그 글 앞, 그 장 맨 뒤.
pub fn ms_skipped(n: usize) -> String {
    format!("앞의 글 {n}개는 건너뛰었습니다.")
}

pub fn ms_left(n: usize) -> String {
    format!("남은 글 {n}개")
}

pub fn ms_sheets(n: usize) -> String {
    format!("시트 {n}개")
}

pub fn ms_shared(names: &str) -> String {
    format!("함께 쓰는 원고: {names}")
}

pub fn ms_before(title: &str) -> String {
    format!("'{}' 앞", clip(title, 30))
}

pub fn ms_end(title: &str) -> String {
    format!("'{}' 맨 뒤", clip(title, 30))
}

/// 원고 쓰기가 끝난 뒤의 알림.
pub fn ms_did(code: &str, title: &str) -> String {
    let t = if title.is_empty() { String::new() } else { format!("'{}' ", clip(title, 40)) };
    match code {
        "trashed" => "휴지통으로 보냈습니다. 차례 아래 휴지통에서 되살립니다.".to_owned(),
        "restored" => "되살렸습니다.".to_owned(),
        "ms_added" => format!("{t}넣었습니다."),
        "ms_saved" => "저장했습니다.".to_owned(),
        "ms_unchanged" => "바뀐 것이 없습니다.".to_owned(),
        "ms_moved" => "옮겼습니다.".to_owned(),
        "ms_sheets_saved" => "자료 연결을 저장했습니다.".to_owned(),
        "ms_shelves_saved" => "자료집 연결을 저장했습니다.".to_owned(),
        "ms_snapped" => "지금 글을 스냅샷으로 저장했습니다.".to_owned(),
        "ms_snap_named" => "이름을 바꿨습니다.".to_owned(),
        "ms_restored" => "되돌렸습니다. 앞 글은 스냅샷으로 남았습니다.".to_owned(),
        _ => did(code, title),
    }
}

/// 원고 쓰기와 읽기의 거절 글. 원고만의 까닭이 아니면 공용 글이다.
pub fn ms_say(code: &str) -> &'static str {
    match code {
        "in_trash" => "이미 휴지통에 있습니다.",
        "not_in_trash" => "휴지통에 있는 글만 되살립니다.",
        "not_trashable" => "이 글은 휴지통으로 보내지 못합니다.",
        "ms_need_title" => "제목을 적어 주세요.",
        "ms_bad_kind" => "종류는 장면, 장, 회차 가운데 하나입니다.",
        "ms_bad_place" => "넣을 곳이나 옮길 곳이 맞지 않습니다. 다시 읽은 화면에서 골라 주세요.",
        "ms_not_in_book" => "이 원고의 글이 아닙니다.",
        "ms_not_piece" => "원고 글이 아니라 여기서 고치지 못합니다.",
        "ms_not_book" => "원고가 아닙니다.",
        "ms_bad_sheet" => "고른 자료가 이 원고에 없습니다. 다시 읽은 화면에서 골라 주세요.",
        "ms_bad_role" => "자료 종류는 인물, 아이템, 장소, 설정 가운데 하나입니다.",
        "ms_snap_gone" => "이 글의 스냅샷이 아닙니다.",
        "ms_name_long" => "이름은 200자까지 받습니다.",
        "ms_body_long" => "본문이 길어 여기서는 고치지 못합니다. 옛 화면에서 고쳐 주세요.",
        "ms_body_paged" => "본문이 길어 첫 쪽만 보입니다. 본문은 옛 화면에서 고쳐 주세요.",
        "ms_body_seam" => "본문을 다 읽지 못해 고치지 않습니다. 다시 열어 주세요.",
        "ms_too_long" => "본문은 40000자까지 받습니다.",
        "ms_no_files" => "묶을 글이 없습니다. 제외한 글과 인물, 장소 같은 자료는 넣지 않습니다.",
        "ms_bad_format" => "파일 형식은 TXT, DOCX, HWPX, PDF, EPUB 가운데 하나입니다.",
        c => reason(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 화면 글자에 키보드 밖 글자(가운뎃점, 낫표, 말줄임표, 화살표, 굽은 따옴표 등)가 없는지. 한글과 ASCII 만 받는다.
    pub fn keyboard_only(s: &str) -> Result<(), char> {
        match s.chars().find(|c| !(c.is_ascii() || ('가'..='힣').contains(c))) {
            Some(c) => Err(c),
            None => Ok(()),
        }
    }

    #[test]
    fn words_use_keyboard_chars_only() {
        let src = include_str!("words.rs");
        // 이 파일의 글자 자리(따옴표 안)만 본다. 주석은 설명이라 규칙 이름에 그 글자를 적어도 된다
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for (i, part) in line.split('"').enumerate() {
                if i % 2 == 1 {
                    assert_eq!(keyboard_only(part), Ok(()), "{line}");
                }
            }
        }
        assert_eq!(keyboard_only(&llms_txt()), Ok(()));
    }

    #[test]
    fn dates_and_clips() {
        let d = jiff::civil::date(2026, 12, 28);
        assert_eq!(date_long(d), "12월 28일 월요일");
        assert_eq!(day_label(jiff::civil::date(2026, 12, 27), d), "어제");
        assert_eq!(day_label(jiff::civil::date(2026, 12, 29), d), "내일");
        assert_eq!(day_label(jiff::civil::date(2026, 12, 30), d), "12월 30일 수요일");
        assert_eq!(day_label(jiff::civil::date(2027, 1, 1), d), "1월 1일 금요일");
        assert_eq!(hm(9, 5), "09:05");
        assert_eq!(clip("가 나\n다", 10), "가 나 다");
        assert_eq!(clip("가나다라마", 3), "가나다...");
    }
}
