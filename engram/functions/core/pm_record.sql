CREATE OR REPLACE FUNCTION core.pm_record(p_self_host text, p_epoch integer, p_actor text, p_source_key text, p_project bigint, p_kind text, p_title text, p_body text, p_at text, p_hide text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- PM 에서 사람이 확정한 점검과 정한 결정을 그 프로젝트의 작업일지 한 줄로 남긴다(POST /pm/record). 한 방향이다: PM 이 원본이고
-- 엔그램의 줄을 고쳐도 PM 은 바뀌지 않는다. 접수(core.capture)를 그대로 써서 같은 source_key 는 한 번만 들고, 내용이 다르면 source_key_reused 다.
-- 태그: 점검(check)은 '점검', 결정(decision)은 '결정기록'(시작 안내의 결정 장부에 든다).
-- said_by 는 bot 이다. 사람이 확정했어도 기계가 옮긴 줄이라, 사람이 마지막으로 손댄 때(core.project_lists 의 last_at)를 새로 고치지 않는다.
-- 없는 번호, 프로젝트가 아닌 번호, 가린 프로젝트는 not_found 다.
declare
  v_doc jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_kind is null or p_kind not in ('check', 'decision') then
    raise exception 'kb_reject:invalid_change';
  end if;
  if not exists (select 1 from core.items i where i.id = p_project and i.kind = 'project' and i.subkind = 'project')
     or core.area_hidden(p_project, p_hide) then
    raise exception 'kb_reject:not_found';
  end if;
  v_doc := core.capture(p_self_host, p_epoch, p_actor, p_source_key, 'bot', p_title,
    jsonb_build_array(jsonb_build_object('kind', 'log', 'title', p_title, 'body', p_body, 'project_id', p_project,
      'tags', jsonb_build_array(case p_kind when 'check' then '점검' else '결정기록' end))), p_at);
  return jsonb_build_object('id', v_doc #> '{items,0,id}', 'replayed', v_doc -> 'replayed');
end $function$;
