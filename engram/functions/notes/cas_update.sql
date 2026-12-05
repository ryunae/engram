CREATE OR REPLACE FUNCTION notes.cas_update(p_self_host text, p_epoch integer, p_path text, p_expected_version integer, p_body text, p_author text, p_reason text)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare v_id bigint; v_folder text; v_new integer; v_sha text := encode(sha256(convert_to(p_body, 'UTF8')), 'hex');
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  select folder into v_folder from notes.notes where path = p_path;
  if not found then raise exception 'kb_reject:not_found'; end if;
  perform notes.assert_folder_db(v_folder);
  update notes.notes
     set body = p_body, sha256 = v_sha, version = version + 1, updated_by = p_author, updated_at = now()
   where path = p_path and version = p_expected_version
  returning id, version into v_id, v_new;
  if v_id is null then raise exception 'kb_reject:version_conflict'; end if;
  insert into notes.note_versions (note_id, version, body, sha256, author, reason)
  values (v_id, v_new, p_body, v_sha, p_author, p_reason);
  return v_new;
end $function$;
