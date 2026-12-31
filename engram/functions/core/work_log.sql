CREATE OR REPLACE FUNCTION core.work_log(p_self_host text, p_epoch integer, p_actor text, p_key text, p_id bigint, p_project bigint, p_text text, p_op text)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare
  v_line text := split_part(p_text, E'\n', 1);
  v_first text := btrim(v_line, E' \t\r');
  v_cut boolean := char_length(v_first) > 120;
  v_rest text := case when v_cut then p_text else substr(p_text, char_length(v_line) + 1) end;
  v_doc bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_op is null or p_op not in ('claim', 'post', 'done', 'release') then raise exception 'kb_reject:invalid_change'; end if;
  -- 원문은 덧붙이기만 한다. 넣을 때 fill_via 가 이 설정을 칸에 옮긴다.
  perform set_config('engram.work_item_id', p_id::text, true);
  perform set_config('engram.work_op', p_op, true);
  v_doc := (core.capture(p_self_host, p_epoch, p_actor, coalesce(p_key, gen_random_uuid()::text), 'bot', p_text,
    jsonb_build_array(jsonb_build_object(
      'kind', 'log', 'title', case when v_cut then rtrim(left(v_first, 117)) || '...' else v_first end,
      'body', btrim(v_rest || E'\n\n[[#' || p_id || ']]', E' \t\r\n'),
      'tags', jsonb_build_array('작업일지'), 'project_id', p_project)), null) ->> 'document_id')::bigint;
  perform set_config('engram.work_item_id', '', true);
  perform set_config('engram.work_op', '', true);
  return v_doc;
end $function$;
