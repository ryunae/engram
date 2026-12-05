-- 066: 원고 완전 삭제. 함수 하나만 더한다. 표, 연결 종류, 있던 데이터는 그대로다.
-- 보관한 원고(틀 「원고」의 프로젝트, 단계 「보관」)와 그 나무(in 으로 놓인 글 전부, 휴지통의 글도)를 지운다.
-- 지우는 일 자체는 core.purge_item 이 한다(지우기 스위치, core.purges 기록, 원문·스냅샷·제안 정리가 그대로다).
-- core.purge_item 은 안의 항목을 project_id 로 찾는데 원고의 글은 in 으로 놓여 있고 옮겨도 project_id 가 그대로라
-- (manuscript.move, manuscript.shelve) 둘이 어긋날 수 있다. 그래서 지우기 전에 project_id 를 나무에 맞춘다.
--   나무 밖인데 project_id 가 이 원고인 항목(자료집으로 옮긴 공용 시트, 다른 원고로 옮긴 글, 원고에 단 할 일)은
--   지우지 않고 project_id 만 비운다. 놓인 자리(in)와 글에서 건 연결은 그대로다.
--   나무 안인데 project_id 가 다른 글은 이 원고로 맞춘 뒤 같이 지운다.
-- p_apply 가 거짓이면 아무것도 쓰지 않고 수만 돌려준다. p_inside 를 주면 나무의 글 수가 그와 다를 때 지우지 않는다
-- (확인하는 사이 글이 늘었을 때). 결과 {"item", "inside", "kept", "kept_sheets", "applied"} 에 지웠으면 core.purge_item 의 답이 더해진다.
-- 틀 「원고」의 프로젝트가 아니면 not_manuscript, 보관하지 않은 원고면 invalid_change, 없으면 not_found.
create function manuscript.purge_book(
  p_host text, p_epoch integer, p_actor text, p_book bigint, p_inside integer, p_reason text, p_apply boolean
) returns jsonb
language plpgsql as $$
declare
  book core.items; v_status text; v_tree bigint[]; v_kept bigint[]; v_stray bigint[]; v_sheets integer; v_out jsonb; m record;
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
  select s.status into v_status from core.state_at('infinity') s where s.id = p_book;
  if core.stage_of(book.type, v_status) is distinct from '보관' then raise exception 'kb_reject:invalid_change'; end if;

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
