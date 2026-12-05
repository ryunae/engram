CREATE OR REPLACE FUNCTION manuscript.move(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_parent bigint, p_before bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_ids bigint[]; v_at integer; a numeric; b numeric; v_n numeric; v_clean boolean;
begin
  perform core.gate(p_self_host, p_epoch);
  -- add_link 와 같은 잠금이다. 형제를 읽고 쓰는 사이에 다른 연결 쓰기가 끼지 못한다.
  perform pg_advisory_xact_lock(hashtext('core.links'));
  if not exists (select 1 from core.items where id = p_id) or not exists (select 1 from core.items where id = p_parent) then
    raise exception 'kb_reject:not_found';
  end if;
  select coalesce(array_agg(k.id order by k.pos), '{}'), coalesce(bool_and(k.n is not null), true) into v_ids, v_clean
    from manuscript.kids(p_parent) k where k.id <> p_id;
  v_at := coalesce(array_position(v_ids, p_before), cardinality(v_ids) + 1);
  if p_before is not null and (p_before = p_id or v_at > cardinality(v_ids)) then raise exception 'kb_reject:invalid_change'; end if;
  select k.n into a from manuscript.kids(p_parent) k where k.id = v_ids[v_at - 1];
  select k.n into b from manuscript.kids(p_parent) k where k.id = v_ids[v_at];
  v_n := case when a is null and b is null then 1 when b is null then floor(a) + 1 when a is null then ceil(b) - 1 else (a + b) / 2 end;
  if v_clean and (a is null or v_n > a) and (b is null or v_n < b) then
    perform manuscript.place(p_self_host, p_epoch, p_actor, p_id, p_parent, v_n);
  else
    perform manuscript.lay(p_self_host, p_epoch, p_actor, p_parent, v_ids[1:v_at - 1] || p_id || v_ids[v_at:]);
  end if;
  return (select jsonb_build_object('id', p_id, 'parent', p_parent, 'link', k.link, 'n', k.n, 'pos', k.pos)
            from manuscript.kids(p_parent) k where k.id = p_id);
end $function$;
