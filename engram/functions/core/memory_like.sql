CREATE OR REPLACE FUNCTION core.memory_like(p_q text, p_actor text, p_not bigint[])
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  q text;
begin
  -- 새 기억과 제목·본문이 비슷한 지식 노트 다섯. 저절로 합치지 않고 봇이 고치기나 대체(supersedes)를 고른다.
  -- 남의 확인 안 된 제안은 내지 않는다(제안이 보이는 곳을 늘리지 않는다). 휴지통도 뺀다.
  -- 두 길로 스무 개씩 찾아 순위를 섞는다(RRF, 1/(60+순위)의 합). 둘 다에 나온 기억이 위로 온다.
  -- 글자(kw): 두 글자 조각(TokenBigram)을 OR 로 찾아 겹친 조각 수(pgroonga_score)로 줄 세운다. pgroonga 의 &@* 는
  -- 색인 스캔에서만 돌아 계획에 따라 오류가 나므로 쓰지 않는다. 조각은 따옴표로 싸서 OR 같은 낱말도 글자로 찾는다.
  -- 뜻(vec): 새 기억(p_not)의 지금 글 벡터(search.note_embeddings)와 가까운 기억. 벡터는 API 가 만든다. 아직 없거나
  -- 옛 글의 것이면 이 길은 비고, 결과는 글자 순서 그대로다. 말투가 달라 조각이 안 겹치는 중복을 잡으려는 것이다.
  -- 거리(코사인, 0 같음)가 0.72 보다 먼 것은 뺀다. 찾기(find)의 하한(engram-api models.rs NEAR_MAX_DIST)을 빌린 값이다.
  -- 그 값은 질의와 글 사이로 잰 것이고 기억끼리는 아직 재지 않았다. 재면 이 줄과 아래 숫자를 고친다.
  select string_agg(distinct '"' || pgroonga_query_escape(t ->> 'value') || '"', ' OR ') into q
    from unnest(pgroonga_tokenize(left(coalesce(p_q, ''), 500), 'tokenizer', 'TokenBigram')) t
   where char_length(t ->> 'value') > 1 and t ->> 'value' !~ '\s';
  if q is null then
    return '[]';
  end if;
  return (
    with kw as (
      select x.id, row_number() over (order by x.score desc, x.id desc) as r
        from (select i.id, pgroonga_score(i.tableoid, i.ctid) as score
                from core.items i
                join core.state_at('infinity') a on a.id = i.id
               where (i.title &@~ q or i.body &@~ q)
                 and i.kind = 'note' and i.tags @> '{지식}' and i.id <> all (coalesce(p_not, '{}'))
                 and a.status <> 'cancelled'
                 and (not ('확인필요' = any (i.tags)) or i.created_by = p_actor)
               order by score desc, i.id desc
               limit 20) x),
    src as (
      select e.model, e.embedding
        from search.note_embeddings e
        join core.items n on n.id = e.item_id
       where e.item_id = any (p_not) and e.text_md5 = md5(search.note_text(n.title, n.body))),
    vec as (
      select x.id, row_number() over (order by x.dist, x.id desc) as r
        from (select i.id, min(e.embedding <=> s.embedding) as dist
                from src s
                join search.note_embeddings e on e.model = s.model
                join core.items i on i.id = e.item_id
                join core.state_at('infinity') a on a.id = i.id
               where i.kind = 'note' and i.tags @> '{지식}' and i.id <> all (coalesce(p_not, '{}'))
                 and a.status <> 'cancelled'
                 and (not ('확인필요' = any (i.tags)) or i.created_by = p_actor)
               group by i.id
              having min(e.embedding <=> s.embedding) <= 0.72
               order by dist, i.id desc
               limit 20) x),
    top as (
      select coalesce(k.id, v.id) as id, coalesce(1.0 / (60 + k.r), 0) + coalesce(1.0 / (60 + v.r), 0) as score
        from kw k
        full join vec v on v.id = k.id
       order by score desc, id desc
       limit 5)
    select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'title', i.title, 'kind', i.props ->> '종류',
                                                 'confirmed', not ('확인필요' = any (i.tags)))
                              order by t.score desc, t.id desc), '[]')
      from top t
      join core.items i on i.id = t.id);
end $function$;
