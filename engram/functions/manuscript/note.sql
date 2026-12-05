CREATE OR REPLACE FUNCTION manuscript.note(p_id bigint, p_lock boolean DEFAULT false)
 RETURNS core.items
 LANGUAGE plpgsql
AS $function$
declare it core.items;
begin
  if p_lock then select * into it from core.items where id = p_id for update;
  else select * into it from core.items where id = p_id; end if;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if it.kind <> 'note' or it.type is distinct from manuscript.note_frame() then raise exception 'kb_reject:not_manuscript'; end if;
  return it;
end $function$;
