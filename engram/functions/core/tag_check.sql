CREATE OR REPLACE FUNCTION core.tag_check(p_op text, p_tags text[], p_target text, p_scope text[], p_q text)
 RETURNS void
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
begin
  if p_op = 'add' then
    if cardinality(p_scope) = 0 and p_q is null then
      raise exception 'kb_reject:tag_no_scope';
    end if;
    if p_target is null then
      raise exception 'kb_reject:invalid_change';
    end if;
    return;
  end if;
  if cardinality(p_tags) = 0 or (p_op <> 'delete' and p_target is null) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if p_tags && core.protected_tags() then
    raise exception 'kb_reject:tag_protected';
  end if;
  if p_op <> 'delete' and p_target = any (p_tags) then
    raise exception 'kb_reject:tag_same';
  end if;
end $function$;
