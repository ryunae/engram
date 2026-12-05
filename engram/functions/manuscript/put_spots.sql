CREATE OR REPLACE FUNCTION manuscript.put_spots(p_self_host text, p_epoch integer, p_actor text, p_holder bigint, p_spots jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_holder) then raise exception 'kb_reject:not_found'; end if;
  if jsonb_typeof(p_spots) is distinct from 'object'
     or exists (select 1 from jsonb_each(p_spots) s
                 where s.key !~ '^[0-9]{1,18}$'
                    or not case jsonb_typeof(s.value)
                             when 'null' then true
                             when 'array' then jsonb_array_length(s.value) = 2 and jsonb_typeof(s.value -> 0) = 'number'
                                               and jsonb_typeof(s.value -> 1) = 'number'
                             else false end) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if exists (select 1 from jsonb_each(p_spots) s
              where s.value <> 'null'
                and not exists (select 1 from core.links l where l.from_id = s.key::bigint and l.to_id = p_holder and l.kind = 'in')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  delete from manuscript.spots t using jsonb_each(p_spots) s where t.holder = p_holder and t.item = s.key::bigint and s.value = 'null';
  insert into manuscript.spots (holder, item, x, y, updated_by)
  select p_holder, s.key::bigint, (s.value ->> 0)::numeric, (s.value ->> 1)::numeric, p_actor
    from jsonb_each(p_spots) s where s.value <> 'null'
  on conflict (holder, item) do update set x = excluded.x, y = excluded.y, updated_by = excluded.updated_by, updated_at = now();
  return manuscript.spots_of(p_holder);
end $function$;
