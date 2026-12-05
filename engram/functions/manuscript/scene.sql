CREATE OR REPLACE FUNCTION manuscript.scene(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare it core.items := manuscript.note(p_id); v_root bigint; v_rn bigint; v_prev jsonb; v_next jsonb;
begin
  with recursive up (id) as (select p_id union all select l.to_id from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select u.id into v_root from up u where not exists (select 1 from core.links l where l.from_id = u.id and l.kind = 'in');
  with ord as materialized (
    select t.id, row_number() over (order by t.path) as rn
      from manuscript.tree(v_root) t join core.items i on i.id = t.id
     where i.kind = 'note' and (t.counted or t.id = p_id) and i.props -> 'role' is not distinct from it.props -> 'role'),
  me as (select rn from ord where id = p_id)
  select (select jsonb_build_object('id', i.id, 'title', i.title, 'synopsis', i.props -> 'synopsis')
            from ord o join core.items i on i.id = o.id where o.rn = me.rn - 1),
         (select jsonb_build_object('id', i.id, 'title', i.title, 'synopsis', i.props -> 'synopsis')
            from ord o join core.items i on i.id = o.id where o.rn = me.rn + 1)
    into v_prev, v_next from me;
  return jsonb_build_object(
    'item', core.item(p_id),
    'count', manuscript.count(p_id),
    'parent', (select jsonb_build_object('id', p.id, 'kind', p.kind, 'title', p.title, 'pos', k.pos)
                 from core.links l join core.items p on p.id = l.to_id, manuscript.kids(l.to_id) k
                where l.from_id = p_id and l.kind = 'in' and k.id = p_id),
    'prev', v_prev, 'next', v_next,
    -- ponytail: 시트 본문을 통째로 싣는다. 시트가 길어 봇 문맥이 넘치면 여기서 쪽을 나눈다.
    'sheets', (select coalesce(jsonb_agg(jsonb_build_object('link', l.id, 'kind', l.kind, 'id', s.id, 'title', s.title,
                                                            'role', s.props -> 'role', 'body', s.body) order by l.kind, l.id), '[]')
                 from core.links l join core.items s on s.id = l.to_id where l.from_id = p_id and l.kind in ('cast', 'setting')),
    'bookmarks', (select coalesce(jsonb_agg(jsonb_build_object('link', l.id, 'id', b.id, 'kind', b.kind, 'title', b.title) order by l.id), '[]')
                    from core.links l join core.items b on b.id = l.to_id where l.from_id = p_id and l.kind = 'bookmark'),
    'snapshots', (select count(*) from manuscript.snapshots s where s.item_id = p_id),
    'open_proposals', (select coalesce(jsonb_agg(p.id order by p.id), '[]') from manuscript.proposals p
                        where p.item_id = p_id and p.status = 'open'));
end $function$;
