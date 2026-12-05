CREATE OR REPLACE FUNCTION core.tag_apply(p_self_host text, p_epoch integer, p_actor text, p_op text, p_tags text[], p_target text, p_scope text[], p_q text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  op_id bigint;
  n integer := 0;
  r record;
  next_tags text[];
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform core.tag_check(p_op, p_tags, p_target, p_scope, p_q);
  insert into core.tag_ops (op, actor, tags, target, scope, q) values (p_op, p_actor, p_tags, p_target, p_scope, p_q) returning id into op_id;
  for r in select * from core.tag_scope(p_op, p_tags, p_target, p_scope, p_q) loop
    next_tags := core.tag_after(p_op, p_tags, p_target, r.tags);
    perform core.update_item(p_self_host, p_epoch, p_actor, r.id, r.version, jsonb_build_object('tags', to_jsonb(next_tags)), null, null, null);
    insert into core.tag_op_items (op_id, item_id, before, after) values (op_id, r.id, r.tags, next_tags);
    n := n + 1;
  end loop;
  if p_op in ('rename', 'merge') then
    delete from core.tag_aliases a where a.alias = p_target;
    update core.tag_aliases a set tag = p_target where a.tag = any (p_tags);
    insert into core.tag_aliases (alias, tag, op_id) select t, p_target, op_id from unnest(p_tags) t
      on conflict (alias) do update set tag = excluded.tag, op_id = excluded.op_id;
  end if;
  return jsonb_build_object('applied', true, 'op_id', op_id, 'count', n);
end $function$;
