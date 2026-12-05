CREATE OR REPLACE FUNCTION core.image_add(p_self_host text, p_epoch integer, p_actor text, p_mime text, p_hex text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  raw bytea;
  h   text;
  got bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_hex is null or p_hex !~ '^[0-9a-f]+$' or length(p_hex) % 2 = 1 then raise exception 'kb_reject:bad_image'; end if;
  if length(p_hex) > 2 * 2097152 then raise exception 'kb_reject:image_too_big'; end if;
  raw := decode(p_hex, 'hex');
  if not coalesce(case p_mime
        when 'image/png' then substring(raw from 1 for 8) = '\x89504e470d0a1a0a'::bytea
        when 'image/jpeg' then substring(raw from 1 for 3) = '\xffd8ff'::bytea
        when 'image/gif' then substring(raw from 1 for 6) in ('\x474946383761'::bytea, '\x474946383961'::bytea)
        when 'image/webp' then substring(raw from 1 for 4) = '\x52494646'::bytea and substring(raw from 9 for 4) = '\x57454250'::bytea
      end, false) then
    raise exception 'kb_reject:bad_image';
  end if;
  h := encode(sha256(raw), 'hex');
  insert into core.images (sha256, mime, bytes, created_by) values (h, p_mime, raw, p_actor)
  on conflict (sha256) do update set unused_since = null returning id into got;
  return jsonb_build_object('id', got, 'bytes', octet_length(raw));
end $function$;
