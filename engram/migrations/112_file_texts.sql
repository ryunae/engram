-- 112: 첨부(PDF·그림)에서 뽑은 글. 찾기가 이 글로 그 첨부를 본문에 건 항목을 찾는다.
-- 키는 파일 바이트의 sha256 이다(core.files 와 core.images 가 같이 쓴다). 같은 바이트는 한 번만 뽑고, 실패한 것도 다시 뽑지 않는다.
-- 뽑는 것은 API(engram-api 의 ocr.rs)가 맥 도우미 engram-ocr 로 한다. 지우고 다시 만들 수 있는 값이다(임베딩과 같다).
-- 다시 뽑게 하려면 그 줄을 지운다: delete from search.file_texts where failed is not null;
-- 함수는 engram/functions/search/attached_*.sql, 노트 글에 붙이는 것은 search/note_text.sql.
create table search.file_texts (
  sha256     text primary key check (sha256 ~ '^[0-9a-f]{64}$'),
  text       text not null default '',
  pages      integer not null default 0,
  failed     text check (failed <> ''),
  created_at timestamptz not null default now()
);
create index file_texts_text_pgroonga on search.file_texts using pgroonga (text);
