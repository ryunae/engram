-- 067: 원고를 보관하지 않고도 완전히 지운다. 066 의 purge_book 에서 단계 「보관」 검사만 뺀다. 나머지는 그대로다.
-- 원고 화면에서 바로 지우는 길(바인더의 「원고 삭제」)이 쓴다. 샘플로 만든 원고를 보관부터 거치지 않고 지울 때다.
-- 지우기 스위치, 소유자 검사(API), 본 글 수 확인(p_inside), core.purges 기록은 그대로다.
-- 틀 「원고」의 프로젝트가 아니면 not_manuscript, 없으면 not_found.
create or replace function manuscript.purge_book(
  p_host text, p_epoch integer, p_actor text, p_book bigint, p_inside integer, p_reason text, p_apply boolean
) returns jsonb
language plpgsql as $$
declare
  book core.items; v_tree bigint[]; v_kept bigint[]; v_stray bigint[]; v_sheets integer; v_out jsonb; m record;
begin
  if p_apply then
    perform pg_advisory_xact_lock(hashtext('core.purge'));
    perform core.gate(p_host, p_epoch);
    perform pg_advisory_xact_lock(hashtext('core.links'));
    select * into book from core.items where id = p_book for update;
  else
    select * into book from core.items where id = p_book;
  end if;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if book.kind <> 'project' or book.type is distinct from '원고' then raise exception 'kb_reject:not_manuscript'; end if;

  v_tree := array(select distinct t.id from manuscript.tree(p_book) t join core.items i on i.id = t.id
                   where t.id <> p_book and i.kind = 'note' order by t.id);
  if p_apply and p_inside is not null and p_inside <> cardinality(v_tree) then raise exception 'kb_reject:purge_changed'; end if;
  v_kept := array(select id from core.items where project_id = p_book and id <> all (v_tree) order by id);
  v_stray := array(select id from core.items where id = any (v_tree) and project_id is distinct from p_book order by id);
  select count(*) into v_sheets from core.items where id = any (v_kept) and kind = 'note' and manuscript.is_sheet(props);

  if p_apply then
    for m in select id, version from core.items where id = any (v_kept) order by id loop
      perform core.update_item(p_host, p_epoch, p_actor, m.id, m.version, '{"project_id": null}'::jsonb, null, null, null);
    end loop;
    for m in select id, version from core.items where id = any (v_stray) order by id loop
      perform core.update_item(p_host, p_epoch, p_actor, m.id, m.version, jsonb_build_object('project_id', p_book), null, null, null);
    end loop;
    v_out := core.purge_item(p_host, p_epoch, p_actor, p_book, true, cardinality(v_tree), p_reason, true);
  else
    v_out := jsonb_build_object('item', jsonb_build_object('id', book.id, 'kind', book.kind, 'subkind', book.subkind, 'title', book.title),
                                'applied', false);
  end if;
  return v_out || jsonb_build_object('inside', cardinality(v_tree), 'kept', cardinality(v_kept), 'kept_sheets', v_sheets);
end $$;
