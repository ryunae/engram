-- 노트 하나의 받는 링크 만들기(소유자만, API 가 확인). share.create 와 같은 검사를 하되 본문·그림 사본은 두지 않는다
-- (노트의 표에는 남이 넣은 줄이 있다). 받는 사람은 제목과 칸만 본다. 「민감」 태그가 붙은 노트는 share_sensitive.
-- 링크 글자(토큰, URL 글자 43자)는 부른 쪽이 만든다. 글자와 그 sha256 을 함께 둔다(share.create 와 같다).
-- p_fields: [{name, format, options, required}] 1~20칸. format 은 text·longtext·number·date·select, select 는 options 가 있어야 한다.
CREATE OR REPLACE FUNCTION share.form_create(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_token text, p_days integer, p_fields jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it    core.items;
  v_row share.links;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_token is null or p_token !~ '^[A-Za-z0-9_-]{43}$' then raise exception 'kb_reject:bad_share_token'; end if;
  if p_days is not null and (p_days < 1 or p_days > 366) then raise exception 'kb_reject:bad_share_days'; end if;
  if jsonb_typeof(p_fields) is distinct from 'array' or jsonb_array_length(p_fields) not between 1 and 20 then
    raise exception 'kb_reject:bad_share_fields';
  end if;
  if exists (select 1 from jsonb_array_elements(p_fields) f
              where jsonb_typeof(f -> 'name') is distinct from 'string' or btrim(f ->> 'name') = '' or length(f ->> 'name') > 60
                 or f ->> 'name' ~ '[|\n\r]'
                 or coalesce(f ->> 'format' not in ('text', 'longtext', 'number', 'date', 'select'), true)
                 or jsonb_typeof(coalesce(f -> 'required', 'false')) <> 'boolean'
                 or jsonb_typeof(coalesce(f -> 'options', 'null')) not in ('array', 'null')
                 or (f ->> 'format' = 'select') <> (jsonb_typeof(f -> 'options') is not distinct from 'array'))
     or exists (select 1 from jsonb_array_elements(p_fields) f, jsonb_array_elements(coalesce(nullif(f -> 'options', 'null'), '[]')) o
                 where jsonb_typeof(o) <> 'string' or btrim(o #>> '{}') = '' or length(o #>> '{}') > 60)
     or exists (select 1 from jsonb_array_elements(p_fields) f
                 where f ->> 'format' = 'select' and jsonb_array_length(f -> 'options') not between 1 and 30)
     or (select count(distinct f ->> 'name') <> count(*) from jsonb_array_elements(p_fields) f) then
    raise exception 'kb_reject:bad_share_fields';
  end if;
  select * into it from core.items where id = p_item_id and kind = 'note' and type is distinct from '원고 글' for key share;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if '민감' = any (it.tags) then raise exception 'kb_reject:share_sensitive'; end if;
  if (select count(*) from share.links where item_id = it.id) >= 20 then raise exception 'kb_reject:share_limit'; end if;

  insert into share.links (sha256, token, item_id, item_version, title, body, created_by, expires_at, kind)
  values (sha256(convert_to(p_token, 'UTF8')), p_token, it.id, it.version, it.title, '', p_actor,
          case when p_days is null then null else now() + make_interval(days => p_days) end, 'form')
  returning * into v_row;
  insert into share.forms (link_id, fields) values (v_row.id, p_fields);
  return jsonb_build_object('id', v_row.id, 'item_id', v_row.item_id, 'title', v_row.title, 'kind', 'form',
                            'created_at', v_row.created_at, 'expires_at', v_row.expires_at, 'fields', p_fields);
end $function$;
