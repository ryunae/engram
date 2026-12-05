CREATE OR REPLACE FUNCTION mirror.apply_scan(p_self_host text, p_epoch integer, p_folders text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_ins integer; v_upd integer; v_del integer; v_total integer;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  insert into kb.folder_authority (folder, authority)
  select unnest(p_folders), 'file' on conflict (folder) do nothing;

  delete from pg_temp.scan_in s
   where not exists (select 1 from kb.folder_authority a where a.folder = s.j->>'folder' and a.authority = 'file');
  select count(*) into v_total from pg_temp.scan_in;

  delete from mirror.files f where not exists (select 1 from pg_temp.scan_in s where s.j->>'path' = f.path);
  get diagnostics v_del = row_count;

  create temp table scan_changed on commit drop as
  select s.j, (f.path is null) as is_new
    from pg_temp.scan_in s left join mirror.files f on f.path = s.j->>'path'
   where f.path is null or f.sha256 <> s.j->>'sha256';
  select count(*) filter (where is_new), count(*) filter (where not is_new) into v_ins, v_upd from scan_changed;

  insert into mirror.files (path, folder, title, fm_raw, fm, body, sha256, bytes, mtime)
  select j->>'path', j->>'folder', j->>'title', j->>'fm_raw', coalesce(j->'fm', '{}'), j->>'body',
         j->>'sha256', (j->>'bytes')::integer, (j->>'mtime')::timestamptz
    from scan_changed
  on conflict (path) do update
     set folder = excluded.folder, title = excluded.title, fm_raw = excluded.fm_raw, fm = excluded.fm,
         body = excluded.body, sha256 = excluded.sha256, bytes = excluded.bytes, mtime = excluded.mtime,
         scanned_at = now();

  delete from mirror.sections m using scan_changed c where m.path = c.j->>'path';
  insert into mirror.sections (path, ord, level, heading, body)
  select c.j->>'path', (e.value->>'ord')::integer, (e.value->>'level')::integer, e.value->>'heading', e.value->>'body'
    from scan_changed c, jsonb_array_elements(c.j->'sections') e;

  drop table scan_changed;
  return jsonb_build_object('scanned', v_total, 'inserted', v_ins, 'updated', v_upd,
                            'unchanged', v_total - v_ins - v_upd, 'deleted', v_del);
end $function$;
