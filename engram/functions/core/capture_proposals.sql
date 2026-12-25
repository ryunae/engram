CREATE OR REPLACE FUNCTION core.capture_proposals(p_actor text, p_capture jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  -- 접수(core.capture)와 같은 문장에서 부른다. 확인필요가 붙은 틀 「기억」마다 기억 제안을 하나 남긴다(이미 있으면 그대로)
  perform core.assert_gated();
  insert into core.proposals (item_id, kind, base_version, actor)
  select i.id, 'memory', i.version, p_actor
    from jsonb_array_elements(coalesce(p_capture -> 'items', '[]')) x
    join core.items i on i.id = (x ->> 'id')::bigint
   where i.type = '기억' and '확인필요' = any(i.tags)
  on conflict do nothing;
  return p_capture;
end $function$;
