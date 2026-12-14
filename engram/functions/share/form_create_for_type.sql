-- 틀로 받는 링크 만들기(소유자만, API 가 확인). 질문이 틀 p_type 의 칸이 되고, 받은 줄은 share.accept 가 그 틀의 항목으로 만든다.
-- 칸 정의는 지금 틀에서 떠 둔다: 맨 앞에 「제목」(꼭 채움), 그 뒤로 틀의 칸을 차례대로. 숨긴 칸과 다른 항목을 가리키는 칸(ref)은 뺀다.
--   text·url·multiselect → 글(여러 개 고르기는 쉼표로 나눠 적는다) · number → 숫자 · date → 날짜
--   select → 고르기(고를 것이 정해지지 않은 칸은 글) · check → 고르기(예, 아니오)
-- 받는 쪽 검사(share.submit)는 이 칸 정의만 본다. 틀의 검사(core.validate_props)는 넣을 때 한다.
-- 못 쓰는 틀은 share_type_unfit: 없는 틀, 안에서만 쓰는 작업판 틀, 노트·할 일이 아닌 틀, 꼭 채우는 칸이 ref 인 틀,
-- 칸 이름이 「제목」이거나 | 가 들었거나 60자를 넘는 틀, 칸이 19개를 넘는 틀, 고를 것이 30개를 넘는 칸이 있는 틀.
CREATE OR REPLACE FUNCTION share.form_create_for_type(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_token text, p_days integer, p_type text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  t core.types; v_fields jsonb; v_out jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into t from core.types where name = p_type and name <> core.work_frame() and kind in ('note', 'task');
  if not found or exists (select 1 from jsonb_array_elements(t.props) p
                           where p ->> 'format' = 'ref' and coalesce((p ->> 'required')::boolean, false)) then
    raise exception 'kb_reject:share_type_unfit';
  end if;
  select jsonb_build_array(jsonb_build_object('name', '제목', 'format', 'text', 'required', true))
         || coalesce(jsonb_agg(
              jsonb_build_object('name', p ->> 'name', 'required', coalesce((p ->> 'required')::boolean, false))
              || case when p ->> 'format' = 'check' then '{"format": "select", "options": ["예", "아니오"]}'::jsonb
                      when p ->> 'format' = 'select' and jsonb_array_length(coalesce(nullif(p -> 'options', 'null'), '[]')) > 0
                        then jsonb_build_object('format', 'select', 'options', p -> 'options')
                      when p ->> 'format' in ('number', 'date') then jsonb_build_object('format', p ->> 'format')
                      else '{"format": "text"}'::jsonb end
              order by n), '[]')
    into v_fields
    from jsonb_array_elements(t.props) with ordinality x(p, n)
   where p ->> 'format' <> 'ref' and not coalesce((p ->> 'hidden')::boolean, false);
  begin
    v_out := share.form_create(p_self_host, p_epoch, p_actor, p_item_id, p_token, p_days, v_fields);
  exception when raise_exception then
    if sqlerrm = 'kb_reject:bad_share_fields' then raise exception 'kb_reject:share_type_unfit'; end if;
    raise;
  end;
  update share.forms set type = t.name where link_id = (v_out ->> 'id')::bigint;
  return v_out || jsonb_build_object('type', t.name);
end $function$;
