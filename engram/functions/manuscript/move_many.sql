CREATE OR REPLACE FUNCTION manuscript.move_many(p_self_host text, p_epoch integer, p_actor text, p_ids bigint[], p_parent bigint, p_before bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_ids bigint[]; v_id bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  perform pg_advisory_xact_lock(hashtext('core.links'));
  if p_ids is null or cardinality(p_ids) not between 1 and 200
     or cardinality(p_ids) <> (select count(distinct x) from unnest(p_ids) x) or p_before = any (p_ids) then
    raise exception 'kb_reject:invalid_change';
  end if;
  -- 글마다 맨 위 그릇까지 올라가 그 나무의 path 로 줄 세운다. 나무가 여럿이면 맨 위 그릇의 id 순이다.
  with recursive up (cur) as (
    select x from unnest(p_ids) x
    union
    select l.to_id from up join core.links l on l.from_id = up.cur and l.kind = 'in')
  select array_agg(t.id order by r.cur, t.path) into v_ids
    from up r, lateral manuscript.tree(r.cur) t
   where not exists (select 1 from core.links l where l.from_id = r.cur and l.kind = 'in') and t.id = any (p_ids);
  if v_ids is null or cardinality(v_ids) <> cardinality(p_ids) then raise exception 'kb_reject:not_found'; end if;
  foreach v_id in array v_ids loop
    perform manuscript.move(p_self_host, p_epoch, p_actor, v_id, p_parent, p_before);
  end loop;
  return jsonb_build_object('moved', to_jsonb(v_ids));
end $function$;
