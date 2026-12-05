-- 053: 어떤 글의 지금 본문에도 없는 그림을 치운다.
-- 그림으로 그려지는 글자는 `core.items.body` 뿐이다. 옛 판(`core.item_events`)과 원문(`core.documents`)에 남은 글자는 세지 않는다.
-- 글자를 지우자마자 지우지 않는다. 안 쓰인다고 처음 본 때(`unused_since`)부터 `core.image_keep()` 이 지나야 지운다.
-- 그 사이에 글자를 되돌리면 표식이 풀린다. 붙여 넣고 아직 저장하지 않은 그림도 같은 유예를 받는다.
-- 지운 그림은 그 뒤에 뜨는 백업부터 빠진다. 이미 떠 둔 백업에는 보관 기간만큼 남는다.

alter table core.images add column unused_since timestamptz;

create function core.image_keep() returns interval language sql immutable as $$ select interval '7 days' $$;

-- 지금 본문이 가리키는 그림 번호. 화면(mdhtml)은 `![설명](/img/번호)` 꼴만 그리지만 여기서는 `/img/번호` 글자면 쓰는 것으로 본다(덜 지우는 쪽).
-- 본문에 `like`, `~` 같은 연산자를 걸지 않는다. `items_text_pgroonga` 색인이 그 연산자를 받아 토큰으로 찾으면서 `/img/` 를 놓치고,
-- 그러면 쓰는 그림이 안 쓰는 것으로 잡힌다. 함수 호출(regexp_matches)만 쓰면 색인을 타지 않고 모든 행의 글자를 그대로 본다.
create function core.image_refs() returns setof bigint
language sql stable as $$
  select distinct m[1]::bigint
    from core.items i cross join lateral regexp_matches(i.body, '/img/([0-9]{1,18})(?![0-9])', 'g') m
$$;

-- 결과 {"applied", "keep_days", "marked", "deleted", "deleted_bytes", "unused": [{"id", "bytes", "since", "created_at"}]}.
-- p_apply 가 true 가 아니면 아무것도 바꾸지 않고 안 쓰이는 그림만 보여 준다. "unused" 는 부른 뒤에 남아 있는 것이다.
-- 지우는 사이 손으로 `/img/번호` 를 쳐 넣는 쓰기와는 줄 세우지 않는다. 붙여넣기는 core.image_add 가 표식을 풀며 행을 잠가 안전하다.
create function core.image_sweep(p_self_host text, p_epoch integer, p_apply boolean) returns jsonb
language plpgsql as $$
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
end $$;

-- 같은 바이트를 다시 붙여 넣으면 지울 표식을 푼다. 그러지 않으면 유예가 끝나 가는 그림을 다시 붙인 글이 저장 전에 그림을 잃는다.
create or replace function core.image_add(p_self_host text, p_epoch integer, p_actor text, p_mime text, p_hex text) returns jsonb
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
  on conflict (sha256) do update set unused_since = null returning id into got;
  return jsonb_build_object('id', got, 'bytes', octet_length(raw));
end $$;
