-- 틀의 본문 틀을 정한다. 그 틀로 본문 없이 만든 항목의 본문에 채워진다(core.create_item). 빈 글이면 채우지 않는다.
-- 자리 표시는 core.type_body 가 바꾼다. 프로젝트 틀과 작업판 틀은 받지 않고, 길이는 노트 본문과 같이 4만 자까지다.
-- 틀 정의가 아니라서 판 번호를 올리지 않고 type_events 에도 남기지 않는다. 이미 있는 항목의 본문은 바뀌지 않는다.
CREATE OR REPLACE FUNCTION core.set_type_body(p_self_host text, p_epoch integer, p_actor text, p_name text, p_body text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if p_body is null or char_length(p_body) > 40000
     or exists (select 1 from core.types where name = p_name and kind = 'project') then
    raise exception 'kb_reject:invalid_type';
  end if;
  update core.types set body = p_body where name = p_name and name <> core.work_frame();
  if not found then raise exception 'kb_reject:not_found'; end if;
end $function$;
