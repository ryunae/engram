CREATE OR REPLACE FUNCTION notes.assert_folder_db(p_folder text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform 1 from kb.folder_authority where folder = p_folder and authority = 'db';
  if not found then raise exception 'kb_reject:folder_not_db'; end if;
end $function$;
