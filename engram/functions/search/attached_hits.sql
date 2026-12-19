CREATE OR REPLACE FUNCTION search.attached_hits(p_q text)
 RETURNS TABLE(item_id bigint, score double precision)
 LANGUAGE sql
 STABLE
AS $function$
  -- 첨부(PDF·그림)에서 뽑아 둔 글(search.file_texts)에 낱말이 있는 파일을 본문에 건 항목. p_q 는 pgroonga_query_escape 를 거친 글이다.
  -- 본문의 `/file/번호`·`/img/번호` 는 core.file_refs 처럼 함수 호출로만 찾는다(like·~ 는 pgroonga 색인이 받아 놓친다).
  -- 모듈이 꽂은 파일(core.file_pins, 장부 영수증)은 그 모듈의 읽기 범위가 있어야 읽으므로 본문에 번호를 적어도 여기로 나오지 않는다.
  -- ponytail: 맞은 파일마다 항목 본문 전체를 훑는다. 그래서 점수 높은 파일 20개까지만 본다. 첨부가 늘어 느려지면 항목·파일 짝을 표로 둔다
  with hit as (
    select t.sha256, pgroonga_score(t.tableoid, t.ctid)::double precision as score
      from search.file_texts t
     where t.text &@~ p_q
     order by 2 desc
     limit 20
  ), ref as (
    select '/file/' || f.id as path, h.score from hit h join core.files f on f.sha256 = h.sha256
     where not exists (select 1 from core.file_pins p where p.file_id = f.id)
    union all
    select '/img/' || g.id, h.score from hit h join core.images g on g.sha256 = h.sha256
  )
  select i.id, max(r.score)
    from ref r
    join core.items i on strpos(i.body, r.path) > 0 and regexp_match(i.body, r.path || '(?![0-9])') is not null
   group by i.id
$function$;
