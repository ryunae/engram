-- 틀의 기본 보기를 정한다(틀 항목 표가 주소에 view 가 없을 때 여는 보기). p_view 는 ''(표), board, cards, cal, p_by 는 묶는 칸·날짜 칸 이름(없으면 '').
-- p_by 는 그 보기가 받는 칸만 남는다: 표·카드는 늘 '', 보드는 고르기(select) 칸, 달력은 날짜(date) 칸이나 항목 날짜('.'). 다른 칸이면 거절한다.
-- 틀 정의가 아니라서 판 번호를 올리지 않고 type_events 에도 남기지 않는다. 나중에 그 칸이 없어지면 화면이 첫 칸으로 연다.
CREATE OR REPLACE FUNCTION core.set_type_view(p_self_host text, p_epoch integer, p_actor text, p_name text, p_view text, p_by text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare v_by text := case when p_view in ('board', 'cal') then coalesce(p_by, '') else '' end;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_view is null or p_view not in ('', 'board', 'cards', 'cal') or (v_by <> '' and not (p_view = 'cal' and v_by = '.')
         and not exists (select 1 from core.types t, jsonb_array_elements(t.props) p
                          where t.name = p_name and p ->> 'name' = v_by
                            and p ->> 'format' = case p_view when 'board' then 'select' else 'date' end)) then
    raise exception 'kb_reject:invalid_type';
  end if;
  update core.types set view = jsonb_build_object('view', p_view, 'by', v_by)
   where name = p_name and name <> core.work_frame();
  if not found then raise exception 'kb_reject:not_found'; end if;
end $function$;
