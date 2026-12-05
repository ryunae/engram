CREATE OR REPLACE FUNCTION core.tag_undo(p_self_host text, p_epoch integer, p_actor text, p_op_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  o core.tag_ops%rowtype;
  n integer := 0;
  r record;
  next_tags text[];
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  select * into o from core.tag_ops t where t.id = p_op_id for update;
  if not found then
    raise exception 'kb_reject:not_found';
  end if;
  if o.undone_at is not null then
    raise exception 'kb_reject:tag_undone';
  end if;
  for r in select x.item_id, x.before, x.after, i.tags as now_tags, i.version
             from core.tag_op_items x join core.items i on i.id = x.item_id where x.op_id = p_op_id order by x.item_id loop
    -- 그 뒤에 사람이 고친 태그는 지키고 이 작업이 바꾼 만큼만 돌린다
    next_tags := array(select t from unnest(r.now_tags) with ordinality u(t, k)
                        where not (t = any (r.after) and not t = any (r.before)) order by k)
                 || array(select t from unnest(r.before) with ordinality u(t, k)
                           where not t = any (r.after) and not t = any (r.now_tags) order by k);
    if next_tags <> r.now_tags then
      perform core.update_item(p_self_host, p_epoch, p_actor, r.item_id, r.version, jsonb_build_object('tags', to_jsonb(next_tags)), null, null, null);
      n := n + 1;
    end if;
  end loop;
  delete from core.tag_aliases a where a.op_id = p_op_id;
  update core.tag_ops t set undone_at = now() where t.id = p_op_id;
  return jsonb_build_object('op_id', p_op_id, 'count', n);
end $function$;
