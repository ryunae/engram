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
  -- 비슷함은 두 글자 조각(TokenBigram)을 OR 로 찾아 겹친 조각 수(pgroonga_score)로 줄 세운다. pgroonga 의 &@* 는
  -- 색인 스캔에서만 돌아 계획에 따라 오류가 나므로 쓰지 않는다. 조각은 따옴표로 싸서 OR 같은 낱말도 글자로 찾는다.
  select string_agg(distinct '"' || pgroonga_query_escape(t ->> 'value') || '"', ' OR ') into q
    from unnest(pgroonga_tokenize(left(coalesce(p_q, ''), 500), 'tokenizer', 'TokenBigram')) t
   where char_length(t ->> 'value') > 1 and t ->> 'value' !~ '\s';
  if q is null then
    return '[]';
  end if;
  return (select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'title', x.title, 'kind', x.kind, 'confirmed', x.confirmed)
                                    order by x.score desc, x.id desc), '[]')
            from (select i.id, i.title, i.props ->> '종류' as kind, not ('확인필요' = any (i.tags)) as confirmed,
                         pgroonga_score(i.tableoid, i.ctid) as score
                    from core.items i
                    join core.state_at('infinity') a on a.id = i.id
                   where (i.title &@~ q or i.body &@~ q)
                     and i.kind = 'note' and i.tags @> '{지식}' and i.id <> all (coalesce(p_not, '{}'))
                     and a.status <> 'cancelled'
                     and (not ('확인필요' = any (i.tags)) or i.created_by = p_actor)
                   order by score desc, i.id desc
                   limit 5) x);
end $function$;
