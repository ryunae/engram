-- 096: 노트의 지금 글(제목·본문)로 만든 벡터를 둘 표.
-- search.embeddings 는 원문(core.documents)마다라서 노트를 고쳐도 옛 글의 벡터가 남는다.
-- 봇 찾기(/find)는 노트를 이 표로 찾고, 할 일·일정은 예전처럼 원문 벡터로 찾는다.
-- text_md5 는 벡터를 만들 때의 글(search.note_text)이다. 지금 글과 다르면 API 가 다시 만든다.
-- 노트를 지우면 벡터도 같이 지워진다.

create table search.note_embeddings (
  item_id    bigint not null references core.items (id) on delete cascade,
  chunk_no   integer not null,
  model      text not null check (model <> ''),
  text_md5   text not null,
  embedding  vector(1024) not null,
  created_at timestamptz not null default now(),
  primary key (item_id, chunk_no, model)
);
