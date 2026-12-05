CREATE OR REPLACE FUNCTION manuscript.purge_trash(p_host text, p_epoch integer, p_actor text, p_root bigint, p_inside integer, p_reason text, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  root core.items; v_gone boolean; v_ids bigint[]; v_titles jsonb; v_chars bigint; v_snaps bigint; m bigint;
begin
  if p_apply then
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform core.gate(p_host, p_epoch);
    perform pg_advisory_xact_lock(hashtext('core.links'));
    select * into root from core.items where id = p_root for update;
  else
    select * into root from core.items where id = p_root;
  end if;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind = 'project' then
    if root.type is distinct from '원고' and root.type is distinct from manuscript.shelf_frame() then
      raise exception 'kb_reject:not_manuscript';
    end if;
    v_gone := false;
  else
    if root.kind <> 'note' or root.type is distinct from manuscript.note_frame() then raise exception 'kb_reject:not_manuscript'; end if;
    select coalesce(s.status, '') = 'cancelled' into v_gone from core.state_at('infinity') s where s.id = p_root;
    if not coalesce(v_gone, false) then raise exception 'kb_reject:invalid_change'; end if;
  end if;

  -- 지울 글을 깊은 것부터. path 는 차례 순서다(manuscript.tree 와 같다)
  with recursive t (id, depth, gone, path) as (
    select p_root, 0, v_gone, '{}'::numeric[]
    union all
    select l.from_id, t.depth + 1, t.gone or coalesce(s.status, '') = 'cancelled',
           t.path || coalesce(manuscript.n_of(l.props), 'infinity') || l.id::numeric
      from t join core.links l on l.to_id = t.id and l.kind = 'in'
             left join core.state_at('infinity') s on s.id = l.from_id),
  hit as (select t.id, t.depth, t.path, i.title, i.body
            from t join core.items i on i.id = t.id where t.gone and i.kind = 'note')
  select coalesce(array_agg(h.id order by h.depth desc, h.id), '{}'),
         coalesce((select jsonb_agg(x.title order by x.path) from (select title, path from hit order by path limit 5) x), '[]'),
         coalesce(sum(manuscript.chars_sp(h.body)), 0)
    into v_ids, v_titles, v_chars
    from hit h;
  select count(*) into v_snaps from manuscript.snapshots where item_id = any (v_ids);
  if p_apply and p_inside is not null and p_inside <> cardinality(v_ids) then raise exception 'kb_reject:purge_changed'; end if;

  if p_apply then
    foreach m in array v_ids loop
      perform core.purge_item(p_host, p_epoch, p_actor, m, false, null, p_reason, true);
    end loop;
  end if;
  return jsonb_build_object('item', jsonb_build_object('id', root.id, 'kind', root.kind, 'subkind', root.subkind, 'title', root.title),
                            'inside', cardinality(v_ids), 'chars', v_chars, 'snapshots', v_snaps, 'titles', v_titles, 'applied', p_apply);
end $function$;
