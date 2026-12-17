CREATE OR REPLACE FUNCTION core.ref_target(p_ref text, p_self bigint)
 RETURNS bigint
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  name text := core.ref_name(p_ref); cand text; found bigint[];
begin
  if p_ref ~ '^#[0-9]{1,18}$' then
    return (select id from core.items where id = substr(p_ref, 2)::bigint and id <> p_self);
  end if;
  if name = '' or current_setting('engram.no_names', true) = 'on' then return null; end if;   -- 볼트 가져오기는 링크를 자기 규칙으로 잇는다
  -- 이름 그대로 먼저, 아무것도 없을 때만 경로의 마지막 조각으로 찾는다
  foreach cand in array array_remove(array[name, core.ref_leaf(name)], null) loop
    select array_agg(distinct x.id) into found from (
      select id from core.items where title = cand
      union all select item_id from core.aliases where alias = cand) x;
    exit when found is not null;
  end loop;
  found := core.ref_pick(found);   -- 프로젝트와 노트가 같은 이름이면 노트로, 노트가 없으면 프로젝트로
  if cardinality(found) is distinct from 1 or found[1] = p_self then return null; end if;
  if exists (select 1 from core.links where kind = 'related' and (from_id, to_id) in ((p_self, found[1]), (found[1], p_self))) then return null; end if;
  return found[1];
end $function$;
