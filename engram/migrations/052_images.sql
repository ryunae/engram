-- 052: 글에 붙여 넣는 이미지. 본문은 `![설명](/img/번호)` 글자만 들고, 바이트는 이 표에 둔다(백업·복원에 함께 실린다).
-- 같은 바이트는 한 번만 둔다(sha256). 항목과 묶지 않는다. 본문 글자가 가리키는 번호가 전부다.
-- 한 장은 2MB 까지, 종류는 넷(png·jpeg·gif·webp)뿐이고 머리 바이트가 적은 종류와 맞아야 한다. SVG 는 스크립트를 담을 수 있어 받지 않는다.

create table core.images (
  id         bigint generated always as identity primary key,
  sha256     text not null unique check (sha256 ~ '^[0-9a-f]{64}$'),
  mime       text not null check (mime in ('image/png', 'image/jpeg', 'image/gif', 'image/webp')),
  bytes      bytea not null check (octet_length(bytes) between 1 and 2097152),
  created_by text not null check (created_by <> ''),
  created_at timestamptz not null default now()
);

-- p_hex 는 소문자 16진 글자다. 이미 있는 바이트면 그 번호를 돌려준다.
create function core.image_add(p_self_host text, p_epoch integer, p_actor text, p_mime text, p_hex text) returns jsonb
language plpgsql as $$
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
  on conflict (sha256) do nothing returning id into got;
  if got is null then select id into got from core.images where sha256 = h; end if;
  return jsonb_build_object('id', got, 'bytes', octet_length(raw));
end $$;

-- 없는 번호면 null.
create function core.image_get(p_id bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object('id', id, 'mime', mime, 'hex', encode(bytes, 'hex')) from core.images where id = p_id
$$;
