-- 틀의 기본 보기를 정한다(틀 항목 표가 주소에 view 가 없을 때 여는 보기). p_view 는 ''(표), board, cards, cal, p_by 는 묶는 칸·날짜 칸 이름(없으면 '').
-- 틀 정의가 아니라서 판 번호를 올리지 않고 type_events 에도 남기지 않는다. p_by 가 틀에 있는 칸인지는 보지 않는다(칸이 바뀌면 화면이 첫 칸으로 연다).
CREATE OR REPLACE FUNCTION core.set_type_view(p_self_host text, p_epoch integer, p_actor text, p_name text, p_view text, p_by text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if p_view is null or p_view not in ('', 'board', 'cards', 'cal') or length(coalesce(p_by, '')) > 200 then
    raise exception 'kb_reject:invalid_type';
  end if;
  update core.types set view = jsonb_build_object('view', p_view, 'by', coalesce(p_by, ''))
   where name = p_name and name <> core.work_frame();
  if not found then raise exception 'kb_reject:not_found'; end if;
end $function$;
