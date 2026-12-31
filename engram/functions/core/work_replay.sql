CREATE OR REPLACE FUNCTION core.work_replay(p_actor text, p_key text, p_text text, p_id bigint, p_op text)
 RETURNS bigint
 LANGUAGE plpgsql
 STABLE
AS $function$
declare d core.documents;
begin
  if p_key is null then return null; end if;
  select * into d from core.documents where actor = p_actor and source_key = p_key;
  if not found then return null; end if;
  if p_text is not null and position(p_text in d.text) = 0 then raise exception 'kb_reject:source_key_reused'; end if;
  -- 같은 키는 같은 항목·같은 연산의 재시도에만 쓴다. 부분 문자열 허용도 그때만이다.
  if d.work_item_id is not null then
    if d.work_item_id is distinct from p_id or d.work_op is distinct from p_op then
      raise exception 'kb_reject:source_key_reused';
    end if;
  elsif not exists (
    select 1 from core.items i
     where i.document_id = d.id and i.kind = 'log' and position('[[#' || p_id || ']]' in i.body) > 0
  ) then
    raise exception 'kb_reject:source_key_reused';
  end if;
  return d.id;
end $function$;
