//! 역할 표시(`data-role`). 새 화면 시험은 글자나 CSS 가 아니라 이 표시와 API 결과를 본다.
//! HTML 의 `data-role`·`data-id`·`data-kind`·`data-section`·`data-action` 은 .json 의 `role`·`id`·`kind`·`name` 과 같은 값이다.

pub const ATTR: &str = "data-role";

pub const PAGE: &str = "page";
pub const TABS: &str = "tabs";
pub const TAB: &str = "tab";
pub const NOTICE: &str = "notice";
/// 잠금·오류·오프라인(화면 31)의 거절 칸. `data-kind` 는 lock, gate, missing, down, other.
pub const FAIL: &str = "fail";
/// 거절 페이지의 친 글 다시 보내기 양식.
pub const KEPT: &str = "kept";
/// 서버에 닿지 않을 때 화면 아래에 뜨는 줄(스크립트가 켜고 끈다). `data-kind` 는 net, api.
pub const OFFLINE: &str = "offline";
pub const NOWBAR: &str = "nowbar";
pub const SCORE: &str = "score";
pub const LANE: &str = "lane";
pub const SECTION: &str = "section";
pub const GROUP: &str = "group";
pub const ROW: &str = "row";
pub const ACTION: &str = "action";
pub const MORE: &str = "more";
/// 입력 칸(쓸 수 없으면 「보기만」 띠).
pub const CAPTURE: &str = "capture";
/// 입력 칸 아래의 한 줄 풀이.
pub const SAY: &str = "say";
pub const CHIP: &str = "chip";
/// 쓰고 난 뒤 잠깐 뜨는 알림(되돌리기).
pub const TOAST: &str = "toast";

// 지금 선의 구역(`data-section`)
pub const SEC_PAST: &str = "past";
pub const SEC_WAITING: &str = "waiting";
pub const SEC_TODAY: &str = "today";
pub const SEC_AHEAD: &str = "ahead";
pub const SEC_FOUND: &str = "found";
pub const SEAT: &str = "seat";
/// 항목 하나(`/items/{id}`)와 그 본문, 고치는 양식.
pub const ITEM: &str = "item";
pub const ITEM_BODY: &str = "item-body";
pub const ITEM_EDIT: &str = "item-edit";
/// 긴 본문의 쪽 넘기기(앞 쪽, 다음 쪽)와 쪽을 맞추지 못했다는 알림.
pub const TURN: &str = "turn";
pub const SEAM_FAIL: &str = "seam-fail";
/// 노트 손보기(2026-12-28): 본문 칸의 올리기 줄, 항목 화면의 파일 올리기 양식과 버전 관리·파일 올리기 링크,
/// 새 노트 양식, 버전 관리 화면(목록 줄, 고른 버전, 비교 조각), 태그 화면(고르기 양식, 미리 보기, 최근 작업, 합친 이름).
/// 노트 목록(2026-12-29): 목록 칸 하나, 쓴 사람 칩, 정렬 칩, 태그 칩, 거르기 묶음, 최근 연 노트 묶음, 끊긴 링크 묶음과 줄.
pub const NOTE_LIST: &str = "note-list";
pub const NOTE_WHO: &str = "note-who";
pub const NOTE_SORT: &str = "note-sort";
pub const NOTE_TAGS: &str = "note-tags";
pub const NOTE_FILTER: &str = "note-filter";
pub const NOTE_RECENT: &str = "note-recent";
pub const NOTE_BROKEN: &str = "note-broken";
pub const NOTE_BROKEN_ROW: &str = "note-broken-row";
pub const BODY_UP: &str = "body-up";
pub const ITEM_UPLOAD: &str = "item-upload";
pub const VERSIONS_OPEN: &str = "versions-open";
pub const UPLOAD_OPEN: &str = "upload-open";
pub const NOTE_NEW: &str = "note-new";
pub const VERSIONS: &str = "versions";
pub const VERSION_ROW: &str = "version-row";
pub const VERSION: &str = "version";
pub const VERSION_PIECE: &str = "version-piece";
pub const TAGS: &str = "tags";
pub const TAG_FORM: &str = "tag-form";
pub const TAG_PREVIEW: &str = "tag-preview";
pub const TAG_OPS: &str = "tag-ops";
pub const TAG_OP: &str = "tag-op";
pub const TAG_ALIASES: &str = "tag-aliases";
/// 할 일·일정 자세히(화면 14). 줄마다 `data-key`.
pub const PLAN: &str = "plan";
/// 제안 하나(`/proposals/{id}`)와 그 바뀔 값, 「고쳐서」 양식. 항목 화면의 봇 제안 여백.
pub const PROPOSAL: &str = "proposal";
pub const PROPOSAL_CHANGE: &str = "proposal-change";
pub const PROPOSAL_FIX: &str = "proposal-fix";
/// 「고쳐서」 양식을 여는 링크.
pub const PROPOSAL_FIX_OPEN: &str = "proposal-fix-open";
pub const MARGIN: &str = "margin";
/// 봇 화면(`/bots`, `/bots/{봇}`)의 카드 하나와 그 상태 칩. 안쪽 모듈 목록(「연결」 화면).
pub const BOT: &str = "bot";
pub const BOT_STATE: &str = "bot-state";
pub const MODULES: &str = "modules";
/// 켜고 끄는 스위치(공용 부품 `parts::switch`). 바깥 연결의 여닫기에 쓴다.
pub const SWITCH: &str = "switch";
/// 바깥 연결 하나의 스위치 칸(모듈 카드 안). `data-state` 는 open, shut.
pub const DOOR: &str = "door";
/// 위 막대의 「연결」 링크(`/modules`).
pub const LINKS: &str = "links";
/// 위 막대의 「옛 화면」 링크(`/old`, 옛 화면 주소가 설정에 있을 때만)와 그 화면의 목록 구역(`data-section`).
pub const OLD: &str = "old";
/// 장애 띠(공용 부품 `parts::band`, 아래 붙은 칸의 입력 칸 위). 옛 화면 띠와 같은 줄이다. `data-count` 는 줄 수.
pub const BAND: &str = "band";
/// 바깥 모듈 하나(「연결」 화면의 카드, 모듈 화면의 머리). `data-module` 은 이름, `data-state` 는 on, waiting, off, soon, unknown.
/// 메뉴의 모듈 칸은 `tab` 에 `data-module` 이 붙는다.
pub const MODULE: &str = "module";
/// 모듈 카드에서 그 모듈 화면으로 가는 길, 모듈 화면 머리의 「연결 설정」.
pub const MODULE_OPEN: &str = "module-open";
pub const LINK_SETTINGS: &str = "link-settings";
/// 묶음 하나(`/sets/{id}`)와 그 안의 묶음(바뀐 항목, 바뀐 연결, 되돌리지 않고 둔 것).
pub const SET: &str = "set";
pub const SET_PART: &str = "set-part";
/// 지금 선의 「봇이 하는 중」.
pub const SEC_LIVE: &str = "live";
/// 넓은 화면(1200 이상) 세 칸. 칸 자체는 `data-col`(line, detail, side)로, 가운데 칸 머리의 닫기와 빈 안내는 아래 표시로 찾는다.
pub const DETAIL_CLOSE: &str = "detail-close";
/// 넓은 화면 노트 화면의 왼쪽 칸: 그 노트를 연 노트 목록.
pub const SEC_NOTES: &str = "notes-side";
pub const DETAIL_EMPTY: &str = "detail-empty";
/// 별자리 지도와 그 위의 별 하나, 별 하나의 머리(`/about/<별>`), 칩 줄(지도 아래, 아래 별).
pub const STAR_MAP: &str = "star-map";
pub const MAP_STAR: &str = "map-star";
pub const STAR: &str = "star";
pub const CHIPS: &str = "chips";
/// 항목 화면의 「붙은 별」 칩 줄.
pub const ITEM_STARS: &str = "item-stars";
/// 별 머리 아래의 나누기 권하기 카드, 별 나누기 양식, 고르기 목록(공용 부품)과 그 칸 하나.
pub const SPLIT_CARD: &str = "split-card";
pub const STAR_SPLIT: &str = "star-split";
pub const PICKS: &str = "picks";
pub const PICK: &str = "pick";
/// 별 머리의 「나누기」 여는 길(링크).
pub const SPLIT_OPEN: &str = "split-open";
/// 별 고치기 양식(떼기, 옮기기)과 이름 바꾸기 양식, 그 둘을 여는 길(별 머리, 항목 화면의 붙은 별 옆), 옮길 별 고르기.
pub const STAR_FIX: &str = "star-fix";
pub const STAR_RENAME: &str = "star-rename";
pub const FIX_OPEN: &str = "fix-open";
pub const RENAME_OPEN: &str = "rename-open";
pub const STAR_TO: &str = "star-to";
/// 별 합치기 양식(고르기와 미리 보기), 그 여는 길(별 머리), 합칠 별 고르기 단추, 미리 보기 안의 따라갈 아래 별 칩 줄,
/// 보관한 별 판에서 합친 별로 가는 길.
pub const STAR_MERGE: &str = "star-merge";
pub const MERGE_OPEN: &str = "merge-open";
pub const MERGE_LOOK: &str = "merge-look";
pub const MERGE_SUBS: &str = "merge-subs";
pub const MERGE_NOTES: &str = "merge-notes";
pub const STAR_MERGED: &str = "star-merged";
/// 리베레토로 보낼 글(보내기 전 확인, 고친 글 다시 보내기, 보낸 줄 하나)과 그 나갈 본문. `data-code` 는 check, resend, sent,
/// `data-state` 는 보낸 줄의 상태.
pub const SEND: &str = "send";
pub const SEND_BODY: &str = "send-body";
/// 달라진 곳(지난번에 보낸 글과 견줌).
pub const SEND_DIFF: &str = "send-diff";
/// 달라진 곳 하나.
pub const SEND_PIECE: &str = "send-piece";
/// 달라진 곳과 글 전체 사이를 오가는 칩 줄.
pub const SEND_VIEW: &str = "send-view";
/// 노트 화면의 리베레토 칸(`data-state` 는 new, sent, open), 그 가는 길(보내기 전 확인, 보낼 글 확인), 리베레토에서 열기.
pub const LIBRETTO_SIDE: &str = "libretto-side";
pub const LIBRETTO_GO: &str = "libretto-go";
pub const LIBRETTO_OPEN: &str = "libretto-open";
/// 할 일 다 보기(`/tasks`)의 구역(`data-section`): 밀린 일, 오늘, 날짜 있는 할 일, 날짜 없는 할 일, 오늘 끝낸 일.
pub const SEC_TASKS_LATE: &str = "tasks-late";
pub const SEC_TASKS_TODAY: &str = "tasks-today";
pub const SEC_TASKS_AHEAD: &str = "tasks-ahead";
pub const SEC_TASKS_UNDATED: &str = "tasks-undated";
pub const SEC_TASKS_DONE: &str = "tasks-done";
/// 론도가 켠 뒤에 끝낸 일(연결의 표, 주인 화면에서만).
pub const SEC_TASKS_RONDO: &str = "tasks-rondo";
/// 항목 화면의 상태 동작 줄(끝내기, 그만두기, 다시 열기, 휴지통으로, 되살리기).
pub const ITEM_ACTS: &str = "item-acts";
/// 잇기 양식(앞일, 사람과 장소), 그 여는 길(자세히 칸의 「더 잇기」), 떼기 단추가 있는 이어진 항목.
pub const LINK_FORM: &str = "link-form";
pub const LINK_OPEN: &str = "link-open";
pub const LINKED: &str = "linked";
/// 자세히 칸 안의 한 줄 넣기 칸(일정에 할 일 달기).
pub const PLAN_PUT: &str = "plan-put";
/// 회계 화면 하나(`data-code` 는 inbox, close), 그 안의 화면 칩 줄, 옛 화면 링크 줄.
pub const LEDGER: &str = "ledger";
pub const LEDGER_NAV: &str = "ledger-nav";
pub const OLD_LINKS: &str = "old-links";
/// 요약 한 줄(공용 부품, 이름과 값 칸들).
pub const SUM: &str = "sum";
/// 접는 묶음(공용 부품, `data-code` 는 묶은 까닭이나 분류).
pub const BUNCH: &str = "bunch";
/// 누르면 그 아래에 양식이 펼쳐지는 줄(공용 부품, `data-id` 는 받은 줄 열쇠).
pub const FOLD_ROW: &str = "fold-row";
/// 결제수단 연결, 분류 짝짓기, 최근 확정 한 줄(`data-code` 는 그 이름이나 묶음 번호).
pub const PICK_LINE: &str = "pick-line";
/// 마감 검사 한 줄(`data-code` 는 drafts, needs_review, missing_receipts, balance_mismatch, auto, inbox_new, `data-count`).
pub const LEDGER_CHECK: &str = "ledger-check";
pub const LEDGER_INTEGRITY: &str = "ledger-integrity";
/// 마감과 마감 취소 양식(`data-month`).
pub const LEDGER_LOCK: &str = "ledger-lock";
/// 회계 화면의 구역(`data-section`).
pub const SEC_LEDGER_LINKS: &str = "ledger-links";
pub const SEC_LEDGER_MAPS: &str = "ledger-maps";
pub const SEC_LEDGER_CHECK: &str = "ledger-waits";
pub const SEC_LEDGER_SORTED: &str = "ledger-sorted";
pub const SEC_LEDGER_RUNS: &str = "ledger-runs";
pub const SEC_LEDGER_BLOCKS: &str = "ledger-blocks";
pub const SEC_LEDGER_NOTES: &str = "ledger-notes";
pub const SEC_LEDGER_MONTHS: &str = "ledger-months";
/// 마감 화면의 달 칩 줄.
pub const LEDGER_MONTHS: &str = "ledger-month-chips";
/// 회계 둘째 묶음의 구역(검토, 거래 하나, 잔액).
pub const SEC_LEDGER_DRAFTS: &str = "ledger-drafts";
pub const SEC_LEDGER_HELD: &str = "ledger-held";
pub const SEC_LEDGER_GROUPS: &str = "ledger-groups";
pub const SEC_LEDGER_SINGLES: &str = "ledger-singles";
pub const SEC_LEDGER_RULES: &str = "ledger-rules";
pub const SEC_LEDGER_LINES: &str = "ledger-lines";
pub const SEC_LEDGER_EDIT: &str = "ledger-edit";
pub const SEC_LEDGER_VOID: &str = "ledger-void";
pub const SEC_LEDGER_RECEIPTS: &str = "ledger-receipts";
pub const SEC_LEDGER_BALANCES: &str = "ledger-balances";
/// 묶음 고치기 양식(`data-side`), 거래 줄 하나(`data-n`), 고치기 양식의 줄 칸 하나(`data-n`), 붙인 영수증(`data-file`),
/// 통장·카드 하나(`data-code`, `data-off` 차이 있음).
pub const LEDGER_GROUP_FORM: &str = "ledger-group-form";
/// 거래 하나 화면의 머리(`data-id`, `data-state`, `data-review`).
pub const LEDGER_TXN: &str = "ledger-txn";
pub const LEDGER_LINE: &str = "ledger-line";
pub const LEDGER_EDIT_LINE: &str = "ledger-edit-line";
pub const LEDGER_RECEIPT: &str = "ledger-receipt";
pub const LEDGER_BALANCE: &str = "ledger-balance";
/// 회계 셋째 묶음(내역, 통계, 찾기): 거래 한 줄(줄 전체가 거래 링크, `data-id`, `data-transfer`, `data-void`), 내역 추가 양식,
/// 통계의 개인/사업 칩 줄, 찾기 양식. 구역(`data-section`)은 아래 SEC_LEDGER_* 다.
pub const LEDGER_ROW: &str = "ledger-row";
pub const LEDGER_ADD: &str = "ledger-add";
pub const LEDGER_ENTITIES: &str = "ledger-entities";
pub const LEDGER_FIND: &str = "ledger-find";
pub const SEC_LEDGER_ADD: &str = "ledger-add";
pub const SEC_LEDGER_DAYS: &str = "ledger-days";
pub const SEC_LEDGER_MONTHLY: &str = "ledger-monthly";
pub const SEC_LEDGER_CATS: &str = "ledger-categories";
pub const SEC_LEDGER_PROJECTS: &str = "ledger-projects";
pub const SEC_LEDGER_VAT: &str = "ledger-vat";
pub const SEC_LEDGER_FOUND: &str = "ledger-found";
/// 회계 넷째 묶음(계정): 계정 한 줄, 개인/사업 한 줄, 구역(시작 세트, 계정 추가, 종류마다 계정, 보관한 계정, 개인/사업).
pub const LEDGER_ACCOUNT: &str = "ledger-account";
pub const LEDGER_ENTITY: &str = "ledger-entity";
pub const SEC_LEDGER_STARTER: &str = "ledger-starter";
pub const SEC_LEDGER_ACC_ADD: &str = "ledger-account-add";
pub const SEC_LEDGER_ACCOUNTS: &str = "ledger-accounts";
pub const SEC_LEDGER_KEPT: &str = "ledger-kept";
pub const SEC_LEDGER_ENTS: &str = "ledger-ents";
/// 앞뒤로 넘기는 줄(공용 부품, 달이나 해), 막대 그림(공용 부품, 두 값 묶음 막대), 비중 막대(공용 부품).
pub const STEP: &str = "step";
pub const BARS: &str = "bars";
pub const GAUGE: &str = "gauge";
/// 이름과 값 줄(공용 부품, 거래 내용 같은 것).
pub const FACTS: &str = "facts";
/// 기억 화면(`/about/_memory`)과 그 안: 기억 하나(`data-id`, `data-state` 는 proposal, confirmed), 한꺼번에 받아들이는 양식,
/// 거르기 양식, 봇에게 줄 글, 봇마다 마지막으로 읽은 때(줄마다 `data-actor`). 구역(`data-section`)은 아래 셋이다.
pub const MEMORY: &str = "memory";
pub const MEM_CARD: &str = "mem-card";
pub const MEM_BULK: &str = "mem-bulk";
pub const MEM_LOOK: &str = "mem-look";
pub const MEM_BRIEF: &str = "mem-brief";
pub const MEM_READ: &str = "mem-read";
pub const SEC_MEM_PROPOSALS: &str = "mem-proposals";
pub const SEC_MEM_CONFIRMED: &str = "mem-confirmed";
pub const SEC_MEM_READS: &str = "mem-reads";
/// 글을 복사하는 단추(`data-copy` 는 복사할 칸의 id). 스크립트가 맡는다.
pub const COPY: &str = "copy";
/// 일정 화면(`/events`, `data-span` 은 month, week, days)과 그 안: 날 칸(`data-day`, 칸 전체가 그날을 고르는 링크), 시간축의 일정
/// (`data-id`), 보기 고르기 칩 줄, 목록의 하루(`data-day`), 고른 날에 일정을 넣는 칸.
pub const CALENDAR: &str = "calendar";
pub const CAL_CELL: &str = "cal-cell";
pub const CAL_SLOT: &str = "cal-slot";
pub const CAL_VIEWS: &str = "cal-views";
pub const CAL_DAY: &str = "cal-day";
pub const CAL_ADD: &str = "cal-add";
/// 찾기 칸(공용 부품 `parts::find_bar`)과 그 칩 줄. 찾기 화면은 종류 칩(`data-code` 는 all, task, event, note)이다.
pub const FIND_BAR: &str = "find-bar";
pub const FIND_KINDS: &str = "find-kinds";
/// 찾기 화면의 뜻으로 찾은 것(`data-section`)과, 쪽이 뜬 뒤 그것을 읽어 오는 칸.
pub const SEC_NEAR: &str = "near";
pub const FIND_NEAR_LATER: &str = "find-near-later";
/// 식단 표(`/about/_meals`)와 그 안: 머리 줄, 날 하나(`data-day`, `data-id`, 줄 전체가 그날 식단 노트로 가는 링크), 끼니 칸
/// (`data-slot`), 끼니 적기 칸. 표 모양은 공용 부품 `parts::link_table` 이다.
pub const MEALS: &str = "meals";
pub const LINK_TABLE: &str = "link-table";
pub const TABLE_ROW: &str = "table-row";
pub const TABLE_CELL: &str = "table-cell";
pub const MEAL_ADD: &str = "meal-add";
/// 원고 화면(`/write`, `data-page` 는 books, toc, piece)과 그 안: 원고 하나(목록 줄, `data-id`), 차례 줄(`data-id`, `data-depth`,
/// `data-role-name` 은 scene, chapter, episode), 새 글 양식, 글 고치기 양식, 옮기기 양식, 파일로 받기 링크 줄(`data-format`).
pub const MS: &str = "ms";
pub const MS_BOOK: &str = "ms-book";
pub const MS_LINE: &str = "ms-line";
pub const MS_ADD: &str = "ms-add";
pub const MS_EDIT: &str = "ms-edit";
pub const MS_MOVE: &str = "ms-move";
pub const MS_FILES: &str = "ms-files";
pub const MS_TURN: &str = "ms-turn";
pub const MS_TRASH: &str = "ms-trash";
pub const MS_TRASH_LINE: &str = "ms-trash-line";
pub const MS_GONE: &str = "ms-gone";
pub const MS_READ: &str = "ms-read";
pub const MS_READ_LINK: &str = "ms-read-link";
pub const MS_PIECE: &str = "ms-piece";
pub const MS_LIB: &str = "ms-lib";
pub const MS_SHEET: &str = "ms-sheet";
pub const MS_SHEETS: &str = "ms-sheets";
pub const MS_SHELF: &str = "ms-shelf";
pub const MS_SHELVES: &str = "ms-shelves";
pub const MS_SHEET_ADD: &str = "ms-sheet-add";
pub const MS_SNAPS: &str = "ms-snaps";
pub const MS_SNAP: &str = "ms-snap";
pub const MS_SNAP_ROW: &str = "ms-snap-row";
pub const MS_SNAP_SAVE: &str = "ms-snap-save";
pub const MS_SNAP_NAME: &str = "ms-snap-name";
pub const MS_SNAP_LINK: &str = "ms-snap-link";
pub const MS_SNAP_TABS: &str = "ms-snap-tabs";
// 노트 틀(/types)
pub const TYPES: &str = "types";
pub const TYPE_ROW: &str = "type";
pub const TYPE_NEW: &str = "type-new";
pub const TYPE_PROPS: &str = "type-props";
pub const TYPE_PROP: &str = "type-prop";
pub const TYPE_LABEL: &str = "type-label";
pub const TYPE_OPTION: &str = "type-option";
pub const TYPE_ADD: &str = "type-add";
pub const TYPE_BODY: &str = "type-body";
/// 루틴(`/about/_routines`): 화면 전체, 오늘 줄 묶음과 한 줄(`data-key`, `data-cell`), 루틴 한 줄(`data-key`, `data-state`),
/// 고치기 양식, 새 루틴 양식, 요일 고르기(공용 부품 `day_picks`).
pub const ROUTINES: &str = "routines";
pub const RT_TODAY: &str = "routine-today";
pub const RT_CHECK: &str = "routine-check";
pub const RT_ROW: &str = "routine";
pub const RT_SET: &str = "routine-set";
pub const RT_NEW: &str = "routine-new";
pub const DAY_PICKS: &str = "day-picks";
/// 인박스(`/tasks/inbox`): 인박스(남은 일), 끝낸 일, 그만둔 일 구역. 할 일 다 보기 아래의 인박스 줄.
pub const SEC_INBOX_OPEN: &str = "inbox-open";
pub const SEC_INBOX_DONE: &str = "inbox-done";
pub const SEC_INBOX_DROPPED: &str = "inbox-dropped";
pub const TASKS_LINKS: &str = "tasks-links";
/// 주간 리뷰(`/about/_review`): 머리(앞뒤 주, 요약), 끝낸 일, 밀린 일, 회고 구역, 아래 링크 줄.
pub const REVIEW: &str = "review";
pub const RV_DONE: &str = "review-done";
pub const RV_LATE: &str = "review-late";
pub const RV_RETRO: &str = "review-retro";
pub const RV_LINKS: &str = "review-links";
/// 노트 파일 가져오기(`/notes/import`): 화면 전체, 양식, 가져온 노트와 건너뛴 파일 묶음, 파일 한 줄(`data-state`).
pub const NOTE_IMPORT: &str = "note-import";
pub const NI_FORM: &str = "note-import-form";
pub const NI_GOT: &str = "import-got";
pub const NI_LEFT: &str = "import-left";
pub const NI_ROW: &str = "import-file";
/// 프로젝트(`/projects`, 2026-12-29): 목록(한 종류), 종류 칩, 만들기 칸, 검토할 프로젝트, 큰 별 묶음, 접은 보류와 완료.
pub const PROJECTS: &str = "projects";
pub const PJ_KINDS: &str = "project-kinds";
pub const PJ_NEW: &str = "project-new";
pub const PJ_REVIEW: &str = "project-review";
pub const PJ_GROUPS: &str = "project-groups";
pub const PJ_PAUSED: &str = "project-paused";
pub const PJ_ENDED: &str = "project-ended";
/// 프로젝트 화면(`/projects/<번호>`): 화면, 붙은 별 칩, 동작 줄, 고치기와 작업일지 양식, 두 줄기(`.pwrap`), 구역들, 끝낸 일과 변경 기록 묶음.
pub const PROJECT: &str = "project";
pub const PJ_STARS: &str = "project-stars";
pub const PJ_ACTS: &str = "project-acts";
pub const PJ_EDIT: &str = "project-edit";
pub const PJ_LOG: &str = "project-log";
pub const PJ_COLS: &str = "project-cols";
pub const PJ_TASKS: &str = "project-tasks";
pub const PJ_EVENTS: &str = "project-events";
pub const PJ_CHILDREN: &str = "project-children";
pub const PJ_NOTES: &str = "project-notes";
pub const PJ_LOGS: &str = "project-logs";
pub const PJ_SAID: &str = "project-said";
pub const PJ_DONE: &str = "project-done";
pub const PJ_CHANGES: &str = "project-changes";
/// 별 판의 「프로젝트」 구역.
pub const STAR_PROJECTS: &str = "star-projects";
/// 사람과 장소(`/people`, 2026-12-29): 목록(한 종류), 종류 칩, 만들기 칸, 활성 줄, 접은 보관.
pub const PEOPLE: &str = "people";
pub const WHO_KINDS: &str = "people-kinds";
pub const WHO_NEW: &str = "person-new";
pub const WHO_ROWS: &str = "people-rows";
pub const WHO_KEPT: &str = "people-kept";
/// 사람(장소) 화면(`/people/<번호>`): 화면, 동작 줄, 고치기 양식, 두 줄기, 구역들, 끝낸 일과 변경 기록 묶음.
pub const PERSON: &str = "person";
pub const WHO_ACTS: &str = "person-acts";
pub const WHO_EDIT: &str = "person-edit";
pub const WHO_COLS: &str = "person-cols";
pub const WHO_TASKS: &str = "person-tasks";
pub const WHO_EVENTS: &str = "person-events";
pub const WHO_NOTES: &str = "person-notes";
pub const WHO_SAID: &str = "person-said";
pub const WHO_DONE: &str = "person-done";
pub const WHO_CHANGES: &str = "person-changes";
