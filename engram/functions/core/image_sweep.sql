CREATE OR REPLACE FUNCTION core.image_sweep(p_self_host text, p_epoch integer, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_used bigint[]; v_marked integer := 0; v_deleted integer := 0; v_bytes bigint := 0;
begin
  perform core.gate(p_self_host, p_epoch);
  v_used := array(select core.image_refs());
  if coalesce(p_apply, false) then
    update core.images set unused_since = null where unused_since is not null and id = any (v_used);
    update core.images set unused_since = now() where unused_since is null and id <> all (v_used);
    get diagnostics v_marked = row_count;
    with gone as (delete from core.images where unused_since <= now() - core.image_keep() and id <> all (v_used)
                  returning octet_length(bytes) as n)
    select count(*), coalesce(sum(n), 0) into v_deleted, v_bytes from gone;
  end if;
  return jsonb_build_object(
    'applied', coalesce(p_apply, false), 'keep_days', extract(day from core.image_keep())::integer,
    'marked', v_marked, 'deleted', v_deleted, 'deleted_bytes', v_bytes,
    'unused', (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'bytes', octet_length(bytes), 'since', unused_since,
                                                            'created_at', created_at) order by id), '[]')
                 from core.images where id <> all (v_used)));
end $function$;
