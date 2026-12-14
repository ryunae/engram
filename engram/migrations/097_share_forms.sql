-- 097: 받는 링크. 링크를 받은 사람이 로그인 없이 한 줄을 넣고, 그 줄은 주인이 「표에 넣기」를 누를 때까지 share.rows 에 머문다.
-- 1) share.links.kind: 'read'(지금까지의 읽는 링크) 또는 'form'(받는 링크). 받는 링크는 본문 사본을 두지 않는다(body '').
--    노트의 표에는 남이 넣은 줄이 있어서, 받는 사람에게 보이면 안 된다.
-- 2) share.links.closed_at: 마감. 더 받지 않되 받은 줄은 남는다. 끊기(share.revoke)는 지금처럼 줄째 지운다(cascade).
-- 3) share.forms: 칸 정의. fields 는 core.types.props 와 같은 모양의 배열이다({name, format, options, required}).
--    format 은 text·longtext·number·date·select. received 는 이 링크로 받은 줄 수(표에 넣거나 버려도 줄지 않는다)이고 max_rows 까지 받는다.
-- 4) share.rows: 받은 줄. vals 는 칸 차례대로 적은 글자 배열이다. IP·기기 정보는 두지 않는다.
-- 공개 역할이 부르는 함수는 share.submit 하나가 늘어난다(engram/share-role.sql 을 관리자가 다시 돌려야 한다).
-- 표와 열만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때는 두 표를 지우고 두 열을 뺀다.

alter table share.links
  add column kind text not null default 'read' check (kind in ('read', 'form')),
  add column closed_at timestamptz;

create table share.forms (
  link_id  bigint primary key references share.links (id) on delete cascade,
  fields   jsonb not null check (jsonb_typeof(fields) = 'array' and jsonb_array_length(fields) between 1 and 20),
  max_rows integer not null default 200 check (max_rows between 1 and 200),
  received integer not null default 0 check (received >= 0)
);

create table share.rows (
  id          bigint generated always as identity primary key,
  link_id     bigint not null references share.forms (link_id) on delete cascade,
  vals        jsonb not null check (jsonb_typeof(vals) = 'array'),
  received_at timestamptz not null default now()
);
create index rows_link on share.rows (link_id, id);
create index rows_received on share.rows (received_at);
