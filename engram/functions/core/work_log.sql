CREATE OR REPLACE FUNCTION core.work_log(p_self_host text, p_epoch integer, p_actor text, p_key text, p_id bigint, p_project bigint, p_text text)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare
  v_line text := split_part(p_text, E'\n', 1);
  v_first text := btrim(v_line, E' \t\r');
  v_cut boolean := char_length(v_first) > 120;
  v_rest text := case when v_cut then p_text else substr(p_text, char_length(v_line) + 1) end;
begin
  return (core.capture(p_self_host, p_epoch, p_actor, coalesce(p_key, gen_random_uuid()::text), 'bot', p_text,
    jsonb_build_array(jsonb_build_object(
      'kind', 'note', 'title', case when v_cut then rtrim(left(v_first, 117)) || '...' else v_first end,
      'body', btrim(v_rest || E'\n\n[[#' || p_id || ']]', E' \t\r\n'),
      'tags', jsonb_build_array('작업일지'), 'project_id', p_project)), null) ->> 'document_id')::bigint;
end $function$;
