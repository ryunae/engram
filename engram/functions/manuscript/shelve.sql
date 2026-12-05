CREATE OR REPLACE FUNCTION manuscript.shelve(p_self_host text, p_epoch integer, p_actor text, p_book bigint, p_library bigint, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare book core.items; shelf core.items; v_rows jsonb; v_id bigint; v_linked boolean;
begin
  if p_apply then
    perform core.gate(p_self_host, p_epoch);
    perform pg_advisory_xact_lock(hashtext('core.links'));
  end if;
  select * into book from core.items where id = p_book;
  if not found then raise exception 'kb_reject:not_found'; end if;
  select * into shelf from core.items where id = p_library;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if book.kind <> 'project' or book.type is distinct from '원고'
     or shelf.kind <> 'project' or shelf.type is distinct from manuscript.shelf_frame() then
    raise exception 'kb_reject:not_manuscript';
  end if;
  select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'title', i.title, 'role', i.props -> 'role',
                                               'parent', jsonb_build_object('id', par.id, 'title', par.title)) order by t.path), '[]')
    into v_rows
    from manuscript.tree(p_book) t join core.items i on i.id = t.id join core.items par on par.id = t.parent
   where i.kind = 'note' and manuscript.is_sheet(i.props);
  v_linked := exists (select 1 from core.links l where l.from_id = p_book and l.to_id = p_library and l.kind = 'bookmark');
  if p_apply then
    for v_id in select (x ->> 'id')::bigint from jsonb_array_elements(v_rows) with ordinality a(x, k) order by k loop
      perform manuscript.move(p_self_host, p_epoch, p_actor, v_id, p_library, null);
    end loop;
    if not v_linked then
      perform core.add_link(p_self_host, p_epoch, p_actor, p_book, p_library, 'bookmark', '{}', null);
      v_linked := true;
    end if;
  end if;
  return jsonb_build_object('book', jsonb_build_object('id', book.id, 'title', book.title),
                            'library', jsonb_build_object('id', shelf.id, 'title', shelf.title),
                            'applied', p_apply, 'linked', v_linked, 'sheets', v_rows);
end $function$;
