CREATE OR REPLACE FUNCTION core.file_sweep(p_self_host text, p_epoch integer, p_apply boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_used bigint[]; v_marked integer := 0; v_deleted integer := 0; v_bytes bigint := 0;
begin
  -- core.image_sweep 와 같은 규칙이다. 지금 본문(core.items.body)에 `/file/번호` 가 없으면 표식을 달고, 유예가 지나면 지운다.
  -- 모듈이 꽂아 둔 파일(core.file_pins, 081, 장부 영수증 등)은 본문에 없어도 쓰이는 파일로 본다
  perform core.gate(p_self_host, p_epoch);
  v_used := array(select core.file_refs() union select file_id from core.file_pins);
  if coalesce(p_apply, false) then
    update core.files set unused_since = null where unused_since is not null and id = any (v_used);
    update core.files set unused_since = now() where unused_since is null and id <> all (v_used);
    get diagnostics v_marked = row_count;
    with gone as (delete from core.files where unused_since <= now() - core.image_keep() and id <> all (v_used)
                  returning octet_length(bytes) as n)
    select count(*), coalesce(sum(n), 0) into v_deleted, v_bytes from gone;
  end if;
  return jsonb_build_object(
    'applied', coalesce(p_apply, false), 'keep_days', extract(day from core.image_keep())::integer,
    'marked', v_marked, 'deleted', v_deleted, 'deleted_bytes', v_bytes,
    'unused', (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'name', name, 'bytes', octet_length(bytes), 'since', unused_since,
                                                            'created_at', created_at) order by id), '[]')
                 from core.files where id <> all (v_used)));
end $function$;
