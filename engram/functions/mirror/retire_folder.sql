CREATE OR REPLACE FUNCTION mirror.retire_folder(p_self_host text, p_epoch integer, p_folder text)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare v_n integer;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  insert into kb.folder_authority (folder, authority) values (p_folder, 'db')
  on conflict (folder) do update set authority = 'db', changed_at = now();
  delete from mirror.files where folder = p_folder;
  get diagnostics v_n = row_count;
  return v_n;
end $function$;
