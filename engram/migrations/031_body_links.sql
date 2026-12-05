-- 031: 본문의 [[이름]] 도 본문 언급 연결이 된다. 지금까지는 [[#번호]] 만 연결이 됐다.
-- 이름은 항목 제목이나 별칭과 글자가 같고 하나로 정해질 때만 잇는다. 없거나 둘 이상이면 글자로 둔다.
-- 코드 상자, 인라인 코드, 첨부(![[그림]]) 안의 표기는 잇지 않는다. 이미 「관련」으로 이어진 짝은 다시 잇지 않는다.
-- ponytail: 이름마다 제목을 훑는다. 노트가 수십만이 되면 제목 색인을 더한다.
create function core.body_refs(p_body text) returns text[]
language plpgsql immutable as $$
declare
  line text; fence text := null; m text[]; out text[] := '{}'; opener text;
begin
  foreach line in array string_to_array(coalesce(p_body, ''), E'\n') loop
    opener := substring(line from '^[ \t]*(`{3,}|~{3,})');
    if fence is not null then
      if opener is not null and left(opener, 1) = left(fence, 1) and length(opener) >= length(fence) then fence := null; end if;
      continue;
    end if;
    if opener is not null then fence := opener; continue; end if;
    line := regexp_replace(regexp_replace(line, '`[^`]*`', '', 'g'), '!\[\[[^]]*\]\]', '', 'g');
    for m in select regexp_matches(line, '\[\[([^][|]+)(\|[^][]*)?\]\]', 'g') loop
      out := out || btrim(m[1]);
    end loop;
  end loop;
  return out;
end $$;

create function core.ref_target(p_ref text, p_self bigint) returns bigint
language plpgsql stable as $$
declare
  name text := btrim(split_part(normalize(p_ref, NFC), '#', 1)); found bigint[];
begin
  if p_ref ~ '^#[0-9]{1,18}$' then
    return (select id from core.items where id = substr(p_ref, 2)::bigint and id <> p_self);
  end if;
  if name = '' or current_setting('engram.no_names', true) = 'on' then return null; end if;   -- 볼트 가져오기는 링크를 자기 규칙으로 잇는다
  select array_agg(distinct x.id) into found from (
    select id from core.items where title = name
    union all select item_id from core.aliases where alias = name) x;
  if cardinality(found) <> 1 or found[1] = p_self then return null; end if;
  if exists (select 1 from core.links where kind = 'related' and (from_id, to_id) in ((p_self, found[1]), (found[1], p_self))) then return null; end if;
  return found[1];
end $$;

create or replace function core.sync_mentions(p_id bigint, p_body text, p_actor text, p_occ timestamptz) returns void
language sql as $$
  select core.assert_gated();
  with want as (select distinct t.to_id from unnest(core.body_refs(p_body)) r(ref), lateral (select core.ref_target(r.ref, p_id) as to_id) t
                 where t.to_id is not null),
  gone as (delete from core.links l where l.from_id = p_id and l.kind = 'mention' and l.to_id not in (select to_id from want)
           returning l.id, l.to_id),
  added as (insert into core.links (from_id, to_id, kind, created_by, occurred_at)
            select p_id, to_id, 'mention', p_actor, p_occ from want
            on conflict (from_id, to_id, kind) do nothing
            returning id, to_id)
  insert into core.link_events (link_id, op, from_id, to_id, kind, actor, occurred_at)
  select id, 'remove', p_id, to_id, 'mention', p_actor, p_occ from gone
  union all
  select id, 'add', p_id, to_id, 'mention', p_actor, p_occ from added
$$;
