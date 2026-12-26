-- 118: 론도 연결 스위치(core.module_switches)와 토큰 범위 rondo.
-- core.module_switches: 바깥 시스템이 엔그램 글을 가져가는 연결(모듈의 `door`, 지금은 rondo)을 주인이 열고 닫은 기록이다.
--   줄을 고치거나 지우지 않고 쌓는다. 연결마다 마지막 줄이 지금 상태이고, 줄이 없으면 닫힘이다(처음엔 닫힘).
--   함수는 engram/functions/core/module_switch.sql, module_switch_set.sql, rondo_state.sql(GET /rondo), memory_marked.sql.
-- 토큰 범위 rondo: 론도 토큰. 어느 길이 열리고 무엇이 걸러지는지는 API 가 정한다(`module::RONDO_GETS`, `http.rs`).
--   DB 는 범위 이름만 더 받는다.
-- core.brief_memories 는 태그(다섯째 인자)를 받게 모양이 바뀐다. 옛 모양을 지우고 새 모양은 함수 파일에 있다.
--   기본값이 null 이라 네 인자까지로 부르던 옛 실행 파일은 그대로 돈다.
-- 되돌릴 때: rondo 토큰을 모두 끊고(engram-token --revoke) 101 의 검사로 바꾼 뒤 drop table core.module_switches,
--   drop function core.brief_memories(text[], text, bigint, bigint, text), core.memory_marked(text, text[]),
--   core.rondo_state(text, text[]), core.module_switch(text), core.module_switch_set(text, integer, text, text, boolean).
--   그다음 engram/functions 를 옛 커밋으로 맞춰 --functions-only.

create table core.module_switches (
  id         bigint generated always as identity primary key,
  module     text not null check (module ~ '^[a-z]{1,32}$'),
  turned_on  boolean not null,
  actor      text not null check (length(actor) between 1 and 64),
  changed_at timestamptz not null default now()
);
create index module_switches_last on core.module_switches (module, id desc);

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger', 'ledger_inbox', 'ledger_owner', 'remote', 'rondo']::text[]
         and cardinality(scopes) > 0);

drop function if exists core.brief_memories(text[], text, bigint, bigint);
