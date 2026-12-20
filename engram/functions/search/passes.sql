CREATE OR REPLACE FUNCTION search.passes(p_id bigint, p_f jsonb)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 검색어 안 거르기에 맞는 항목인가. API 가 검색어의 tag: kind: before: after: -낱말 을 읽어 p_f 로 준다
  -- (crates/engram-api/src/query.rs). 글자 찾기(search.find_items, core.item_search)와 벡터 찾기가 모두 이 판정 하나를 쓴다.
  --   kinds  이 종류 중 하나
  --   tags   항목 자신에 이 태그가 모두 붙음(프로젝트·영역의 태그는 안 본다). 중첩 태그는 윗가지로도 맞는다: `요리` 는 `요리/메인` 도 잡는다(core.tag_paths)
  --   after  그날부터, before 그날 전까지. 날짜는 항목의 날짜(day), 없으면 만든 날(core.tz)
  --   not    이 낱말이 제목·본문과 본문이 건 첨부의 글(search.attached_text)에 없음. 할 일과 일정은 원문(처음 글과 고친 글)에도 없어야 한다
  -- area 칸은 여기서 안 본다(부르는 쪽이 core.member_ids 로 한 번에 거른다). p_f 가 null 이면 늘 참이다.
  select p_f is null or exists (
    select 1 from core.items i
     where i.id = p_id
       and (not p_f ? 'kinds' or i.kind in (select jsonb_array_elements_text(p_f -> 'kinds')))
       and core.tag_paths(i.tags) @> array(select jsonb_array_elements_text(p_f -> 'tags'))
       and (not (p_f ? 'before' or p_f ? 'after') or (
             select (not p_f ? 'before' or x.d < (p_f ->> 'before')::date)
                and (not p_f ? 'after' or x.d >= (p_f ->> 'after')::date)
               from (select coalesce(
                       (select (e.changes_slim ->> 'day')::date from core.item_events e
                         where e.item_id = i.id and e.changes_slim ? 'day'
                         order by e.occurred_at desc, e.version desc limit 1),
                       (i.occurred_at at time zone core.tz())::date) as d) x))
       -- 원문은 id 로 하나씩 집는다(or 로 묶으면 항목마다 documents 를 통째로 훑는다). NFC 인 글은 다시 정규화하지 않는다(느리다)
       and not exists (
             select 1
               from jsonb_array_elements_text(p_f -> 'not') w(x),
                    lateral (select i.title || E'\n' || i.body || search.attached_text(i.body) as t
                             union all
                             select d.text from core.documents d
                              where i.kind <> 'note'
                                and d.id in (select i.document_id
                                             union all
                                             select e.document_id from core.item_events e where e.item_id = i.id)) s
              where position(lower(normalize(w.x, NFC))
                             in lower(case when s.t is nfc normalized then s.t else normalize(s.t, NFC) end)) > 0))
$function$;
