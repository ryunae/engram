CREATE OR REPLACE FUNCTION core.unlinked_mentions(p_id bigint, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 미연결 언급: 이 항목의 제목이나 별칭을 [[ ]] 없이 글로만 적은 다른 항목. [{id, kind, title, version, name, ctx}], 최근 순.
-- 세 글자 이상인 이름만 찾는다("회의" 같은 짧은 이름은 너무 많이 걸린다). 이미 어떤 연결이든 있는 짝, 취소한 것, 작업일지는 뺀다.
-- 화면의 "연결"은 그 줄의 첫 자리를 [[이름]] 으로 바꿔 판(version) 검사를 거쳐 저장한다
declare
  n integer := least(greatest(coalesce(p_limit, 20), 1), 50);
  names text[]; found jsonb;
begin
  select array_agg(x order by char_length(x) desc, x) into names
    from (select title from core.items where id = p_id union select alias from core.aliases where item_id = p_id) t(x)
   where char_length(btrim(coalesce(x, ''))) >= 3 and x !~ '[][|#\n]';   -- [[ ]] 안에 못 들어가는 글자가 든 이름은 이을 수 없다
  if names is null then return '[]'; end if;
  execute $sql$
    select coalesce(jsonb_agg(jsonb_build_object('id', y.id, 'kind', y.kind, 'title', y.title, 'version', y.version, 'name', y.name, 'ctx', y.ctx)
                              order by y.occurred_at desc, y.id desc), '[]')
      from (select a.id, a.kind, a.title, a.version, a.occurred_at, m.name, m.ctx
              from (select distinct i.id from core.items i, unnest($1) q(name)
                     where i.id <> $2 and i.kind in ('note', 'task', 'event') and i.body &@ q.name) h
              join core.state_at('infinity') a on a.id = h.id
              cross join lateral (select q.name, core.mention_line(a.body, q.name) as ctx
                                    from unnest($1) with ordinality q(name, o)
                                   where core.mention_line(a.body, q.name) is not null
                                   order by q.o limit 1) m
             where a.status is distinct from 'cancelled'
               and not exists (select 1 from core.links l where (l.from_id, l.to_id) in ((a.id, $2), ($2, a.id)))
             order by a.occurred_at desc, a.id desc
             limit $3) y
  $sql$ into found using names, p_id, n;
  return found;
end $function$;
