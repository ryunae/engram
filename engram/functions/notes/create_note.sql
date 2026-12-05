CREATE OR REPLACE FUNCTION notes.create_note(p_self_host text, p_epoch integer, p_path text, p_folder text, p_title text, p_body text, p_sensitive boolean, p_author text, p_reason text)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare v_id bigint; v_sha text := encode(sha256(convert_to(p_body, 'UTF8')), 'hex');
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform notes.assert_folder_db(p_folder);
  insert into notes.notes (path, folder, title, body, sha256, sensitive, version, updated_by)
  values (p_path, p_folder, p_title, p_body, v_sha, p_sensitive, 1, p_author)
  on conflict (path) do nothing
  returning id into v_id;
  if v_id is null then raise exception 'kb_reject:already_exists'; end if;
  insert into notes.note_versions (note_id, version, body, sha256, author, reason)
  values (v_id, 1, p_body, v_sha, p_author, p_reason);
  return 1;
end $function$;
