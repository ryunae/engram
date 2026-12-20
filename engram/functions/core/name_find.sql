CREATE OR REPLACE FUNCTION core.name_find(p_q text, p_limit integer, p_exact boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 이름으로 항목 찾기. [{id, kind, title}]. 빠른 열기는 줄마다 project(사는 곳의 이름)와 body(앞 2000자)도 준다.
--  p_exact: [[이름]] 이 갈 곳(core.ref_target 과 같은 규칙: 제목이나 별칭이 글자까지 같은 것, 없으면 폴더 경로의 마지막 조각).
--           프로젝트와 노트가 같은 이름이면 노트만, 노트가 없으면 프로젝트만 준다(core.ref_pick).
--           화면은 하나면 그리로, 없으면 새 노트, 둘 이상이면 검색으로 보낸다.
--  아니면: 빠른 열기의 제목 찾기. 제목·별칭에 그 말이 든 것(취소한 것 빼고). 같은 제목이 맨 위, 그 아래는 노트·프로젝트가 할 일·일정보다 먼저,
--           그 안에서 앞이 같음 > 든 것, 그다음 최근 순.
declare
  q text := core.ref_name(coalesce(p_q, ''));
  n integer := least(greatest(coalesce(p_limit, 10), 1), 50);
  cand text; found jsonb;
begin
  if q = '' then return '[]'; end if;
  if p_exact then
    foreach cand in array array_remove(array[q, core.ref_leaf(q)], null) loop
      select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title) order by i.id), '[]') into found
        from core.items i
       where i.id = any(core.ref_pick(array(select id from core.items where title = cand union select item_id from core.aliases where alias = cand)))
         and i.kind <> 'log';
      exit when found <> '[]';
    end loop;
    return found;
  end if;
  execute $sql$
    select coalesce(jsonb_agg(jsonb_build_object('id', x.id, 'kind', x.kind, 'title', x.title, 'project', x.project, 'body', left(coalesce(x.body, ''), 2000))
                              order by x.rank > 0, x.later, x.rank, x.occurred_at desc, x.id desc), '[]')
      from (select y.*
              from (select a.id, a.kind, a.title, a.occurred_at, a.project, a.body, a.kind in ('task', 'event') as later,
                           case when lower(a.title) = lower($1) then 0 when strpos(lower(a.title), lower($1)) = 1 then 1 else 2 end as rank
                      from (select i.id from core.items i where i.kind in ('note', 'project', 'task', 'event') and i.title &@~ $2
                            union select x.item_id from core.aliases x where strpos(lower(x.alias), lower($1)) > 0) h
                      join core.state_at('infinity') a on a.id = h.id
                     where a.status is distinct from 'cancelled' and a.kind <> 'log') y
             order by y.rank > 0, y.later, y.rank, y.occurred_at desc, y.id desc
             limit $3) x
  $sql$ into found using q, pgroonga_query_escape(q), n;
  return found;
end $function$;
