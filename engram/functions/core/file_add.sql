CREATE OR REPLACE FUNCTION core.file_add(p_self_host text, p_epoch integer, p_actor text, p_name text, p_mime text, p_hex text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  raw  bytea;
  h    text;
  got  bigint;
  nm   text := btrim(coalesce(p_name, ''));
  mt   text := lower(btrim(coalesce(p_mime, '')));
begin
  perform core.gate(p_self_host, p_epoch);
  if p_hex is null or p_hex !~ '^[0-9a-f]+$' or length(p_hex) % 2 = 1 then raise exception 'kb_reject:bad_file'; end if;
  if length(p_hex) > 2 * 10485760 then raise exception 'kb_reject:file_too_big'; end if;
  if length(nm) not between 1 and 200 or nm ~ '[\x01-\x1f\x7f/\\]' then raise exception 'kb_reject:bad_file_name'; end if;
  if mt !~ '^[a-z0-9][a-z0-9.+-]{0,63}/[a-z0-9][a-z0-9.+-]{0,63}$' then mt := 'application/octet-stream'; end if;
  raw := decode(p_hex, 'hex');
  h := encode(sha256(raw), 'hex');
  -- 같은 바이트·이름을 다시 붙이면 지울 표식을 푼다(그림의 core.image_add 와 같다)
  insert into core.files (sha256, name, mime, bytes, created_by) values (h, nm, mt, raw, p_actor)
  on conflict (sha256, name) do update set unused_since = null returning id into got;
  return jsonb_build_object('id', got, 'bytes', octet_length(raw), 'name', nm);
end $function$;
