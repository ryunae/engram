-- 공개 쪽(engram-share)이 받는 링크에 한 줄을 넣는다. 공개 역할이 부르는 단 하나의 쓰기다. share.rows 에만 쓰고 core 는 읽지도 쓰지도 않는다.
-- 의견 칸을 켠 읽는 링크(share.comment_open)도 같은 길로 받는다. 받는 링크와 같이 칸 정의(share.forms)가 있는 링크만 받고, 한도와 값 검사도 같다.
-- p_values: 칸 차례대로 적은 글자 배열. 칸 수보다 짧으면 뒤 칸은 빈 것으로 본다.
--   또는 칸 이름을 키로 한 객체(받는 링크의 JSON 보내기). 여기서 칸 차례 배열로 바꾼다. 없는 칸 이름이 하나라도 있으면 bad 다(조용히 버리지 않는다).
--   이름이 같은 칸이 둘이면 둘 다 같은 값을 받는다.
-- 답: 없는·끝난 링크와 칸 정의가 없는 링크(의견 칸을 켜지 않은 읽는 링크)면 null. 아니면 {"ok": true} 또는 {"ok": false, "error": …}.
--   closed(마감) · full(받을 줄 수를 채움) · busy(잠시 뒤에: 링크 하나 분당 10줄, 전체 분당 60줄) · bad(칸에 안 맞는 값)
-- 공개 서버가 뚫려도 이 검사를 건너뛰지 못하게 한도와 값 검사를 모두 여기서 한다.
CREATE OR REPLACE FUNCTION share.submit(p_sha_hex text, p_values jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 SECURITY DEFINER
 SET search_path TO 'pg_catalog', 'pg_temp'
AS $function$
declare
  l share.links; f share.forms; v_n integer; v_vals jsonb;
begin
  if p_sha_hex is null or p_sha_hex !~ '^[0-9a-f]{64}$' then return null; end if;
  select * into l from share.links
   where sha256 = decode(p_sha_hex, 'hex') and (expires_at is null or expires_at > now());
  if not found then return null; end if;
  -- 같은 링크의 넣기를 줄 세운다(받은 줄 수와 한도를 정확히 센다)
  select * into f from share.forms where link_id = l.id for update;
  if not found then return null; end if; -- 칸 정의가 없는 읽는 링크, 그사이 끊긴 링크
  if l.closed_at is not null then return jsonb_build_object('ok', false, 'error', 'closed'); end if;
  if f.received >= f.max_rows then return jsonb_build_object('ok', false, 'error', 'full'); end if;
  v_n := jsonb_array_length(f.fields);
  if jsonb_typeof(p_values) = 'object' then
    if exists (select 1 from jsonb_object_keys(p_values) k
                where not exists (select 1 from jsonb_array_elements(f.fields) d where d ->> 'name' = k)) then
      return jsonb_build_object('ok', false, 'error', 'bad');
    end if;
    select coalesce(jsonb_agg(coalesce(p_values -> (d.def ->> 'name'), '""'::jsonb) order by d.i), '[]'::jsonb) into p_values
      from jsonb_array_elements(f.fields) with ordinality d(def, i);
  end if;
  if jsonb_typeof(p_values) is distinct from 'array' or jsonb_array_length(p_values) > v_n or octet_length(p_values::text) > 16384
     or exists (select 1 from jsonb_array_elements(p_values) v where jsonb_typeof(v) <> 'string') then
    return jsonb_build_object('ok', false, 'error', 'bad');
  end if;
  -- 칸마다: 앞뒤 공백을 떼고, 긴 글이 아니면 줄 바꿈을 빈칸으로. 칸 수에 맞춰 빈 글자로 채운다
  select jsonb_agg(case when d.def ->> 'format' = 'longtext' then x.v else regexp_replace(x.v, '\s+', ' ', 'g') end order by d.i)
    into v_vals
    from jsonb_array_elements(f.fields) with ordinality d(def, i),
         lateral (select btrim(coalesce(p_values ->> (d.i - 1)::integer, ''), E' \t\r\n') as v) x;
  if exists (
    select 1 from jsonb_array_elements(f.fields) with ordinality d(def, i),
                  lateral (select v_vals ->> (d.i - 1)::integer as v) x
     where length(x.v) > case when d.def ->> 'format' = 'longtext' then 2000 else 500 end
        or (x.v = '' and coalesce((d.def ->> 'required')::boolean, false))
        or (x.v <> '' and case d.def ->> 'format'
              when 'number' then x.v !~ '^-?[0-9]{1,15}(\.[0-9]{1,6})?$'
              when 'date' then x.v !~ '^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$'
              when 'select' then not d.def -> 'options' ? x.v
              else false end)) then
    return jsonb_build_object('ok', false, 'error', 'bad');
  end if;
  if (select count(*) from share.rows where link_id = l.id and received_at > now() - interval '1 minute') >= 10
     or (select count(*) from share.rows where received_at > now() - interval '1 minute') >= 60 then
    return jsonb_build_object('ok', false, 'error', 'busy');
  end if;
  insert into share.rows (link_id, vals) values (l.id, v_vals);
  update share.forms set received = received + 1 where link_id = l.id;
  return jsonb_build_object('ok', true);
end $function$;
