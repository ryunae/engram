CREATE OR REPLACE FUNCTION core.ref_target(p_ref text, p_self bigint)
 RETURNS bigint
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  name text := btrim(split_part(normalize(p_ref, NFC), '#', 1)); found bigint[];
begin
  if p_ref ~ '^#[0-9]{1,18}$' then
    return (select id from core.items where id = substr(p_ref, 2)::bigint and id <> p_self);
  end if;
  if name = '' or current_setting('engram.no_names', true) = 'on' then return null; end if;   -- 볼트 가져오기는 링크를 자기 규칙으로 잇는다
  select array_agg(distinct x.id) into found from (
    select id from core.items where title = name
    union all select item_id from core.aliases where alias = name) x;
  if cardinality(found) <> 1 or found[1] = p_self then return null; end if;
  if exists (select 1 from core.links where kind = 'related' and (from_id, to_id) in ((p_self, found[1]), (found[1], p_self))) then return null; end if;
  return found[1];
end $function$;
