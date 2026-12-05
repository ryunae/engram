-- 072: 원고의 하루 쓴 양과 하루 목표. 함수 둘을 더하고 init 을 고친다. 표와 있던 데이터는 그대로다.
-- 적어 두는 표가 없다. 본문의 모든 판이 변경 기록(core.item_events 의 changes.body)에 남아 있어 거기서 센다.
-- 글 하나의 하루치 = 그날 마지막 판의 글자 수 − 그 전 마지막 판의 글자 수(공백 포함, manuscript.chars_sp). 날은 core.tz() 기준이다.
-- 세는 글은 지금 원고 나무에서 세는 글(manuscript.tree 의 counted: 제외·휴지통·시트를 뺀 원고 글)이다.
-- 본문과 함께 만들어진 글(가져온 글, 봇이 본문째 만든 글)의 첫 판은 쓴 양으로 치지 않고 바탕으로 삼는다.
-- 하루 합계는 글마다의 값을 더한 것이고(지운 글자는 뺀다) 0 아래로는 내리지 않는다.
-- 기록을 지운 판(완전 삭제, 기록 지우기)은 본문이 없어 세지 않는다. 지금 나무에 없는 글(옮긴 글, 지운 글)이 그날 쓴 양도 빠진다.
-- 최근 p_days 일(오늘 포함, 1~30, 없으면 30)만 본다.
-- 결과 {"id", "target", "today", "days": [{"day", "chars"}], "notes": {"<글 id>": 오늘 쓴 양}}.
-- target 은 원고의 칸 daily_target(양수, 없으면 null)이다. days 는 옛날부터 오늘까지 빠진 날 없이 p_days 개다. notes 는 오늘 글자 수가 달라진 글만 싣는다(음수일 수 있다).
-- 원고(틀 「원고」의 프로젝트)가 아니면 not_manuscript, 없으면 not_found.
create function manuscript.daily(p_root bigint, p_days integer) returns jsonb
language plpgsql as $$
declare
  root core.items; v_days integer := least(greatest(coalesce(p_days, 30), 1), 30); v_today date; v_from date; v_out jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into root from core.items where id = p_root;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind <> 'project' or root.type is distinct from '원고' then raise exception 'kb_reject:not_manuscript'; end if;
  v_today := current_date;
  v_from := v_today - (v_days - 1);
  with notes as materialized (
    select t.id from manuscript.tree(p_root) t join core.items i on i.id = t.id
     where t.counted and i.kind = 'note' and i.type is not distinct from manuscript.note_frame()),
  -- 창 안에서 본문이 바뀐 판
  ev as materialized (
    select e.item_id, e.version, (e.received_at)::date as day
      from core.item_events e join notes n on n.id = e.item_id
     where e.received_at >= v_from::timestamptz and e.changes ? 'body'),
  -- 글마다 날마다의 마지막 판
  last as (
    select distinct on (ev.item_id, ev.day) ev.item_id, ev.day, ev.version from ev order by ev.item_id, ev.day, ev.version desc),
  sized as materialized (
    select l.item_id, l.day, manuscript.chars_sp(e.changes ->> 'body') as chars
      from last l join core.item_events e on e.item_id = l.item_id and e.version = l.version),
  -- 바탕: 창 앞의 마지막 본문. 없으면 본문과 함께 만들어진 글은 첫 판, 아니면 0
  first as (select ev.item_id, min(ev.version) as version from ev group by ev.item_id),
  base as materialized (
    select f.item_id,
           coalesce((select manuscript.chars_sp(p.changes ->> 'body') from core.item_events p
                      where p.item_id = f.item_id and p.version < f.version and p.changes ? 'body'
                      order by p.version desc limit 1),
                    case when f.version = 1
                         then (select manuscript.chars_sp(p.changes ->> 'body') from core.item_events p where p.item_id = f.item_id and p.version = 1)
                         else 0 end) as chars
      from first f),
  d as (
    select s.item_id, s.day, s.chars - coalesce(lag(s.chars) over (partition by s.item_id order by s.day), b.chars) as delta
      from sized s join base b on b.item_id = s.item_id),
  per as (select d.day, greatest(sum(d.delta), 0) as chars from d group by d.day)
  select jsonb_build_object(
           'id', root.id, 'target', manuscript.pos_num(root.props -> 'daily_target'),
           'today', coalesce((select per.chars from per where per.day = v_today), 0),
           'days', (select jsonb_agg(jsonb_build_object('day', g.day::date, 'chars', coalesce(per.chars, 0)) order by g.day)
                      from generate_series(v_from::timestamp, v_today::timestamp, interval '1 day') g (day) left join per on per.day = g.day::date),
           'notes', coalesce((select jsonb_object_agg(d.item_id::text, d.delta) from d where d.day = v_today and d.delta <> 0), '{}'))
    into v_out;
  return v_out;
end $$;

-- 모든 원고의 하루 쓴 양. 원고 고르기 화면이 한 번에 읽는다. 결과 {"items": [manuscript.daily 의 답, ...]} 이고 notes 는 뺀다.
create function manuscript.daily_all(p_days integer) returns jsonb
language sql as $$
  select jsonb_build_object('items', coalesce(jsonb_agg(manuscript.daily(p.id, p_days) - 'notes' order by p.id), '[]'))
    from core.items p where p.kind = 'project' and p.type = '원고'
$$;

-- 틀 「원고」에 하루 목표 칸 daily_target(숫자, 공백 포함 글자 수)을 더한다. 065 의 init 과 그 한 칸만 다르다.
-- 새로 만드는 틀에만 든다. 이미 있는 틀(운영 DB)은 이 파일이 바꾸지 않는다. 운영 틀에는 PUT /type 으로 더한다(더하기 전에는 하루 목표를 저장하지 못한다).
create or replace function manuscript.init(p_self_host text, p_epoch integer, p_actor text) returns jsonb
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.types where name = '원고') then
    perform core.put_type(p_self_host, p_epoch, p_actor, '원고', 'project', '{project}', '[]', '[
      {"name": "draft_target", "format": "number"}, {"name": "notes", "format": "text"},
      {"name": "episode_target", "format": "number"}, {"name": "daily_target", "format": "number"}]', null);
  end if;
  if not exists (select 1 from core.types where name = manuscript.note_frame()) then
    perform core.put_type(p_self_host, p_epoch, p_actor, manuscript.note_frame(), 'note', '{}', '[]', '[
      {"name": "role", "format": "select", "options": ["scene", "chapter", "folder", "character", "place", "episode", "item", "lore"]},
      {"name": "synopsis", "format": "text"},
      {"name": "label", "format": "select", "options": ["빨강", "주황", "노랑", "초록", "파랑", "보라"]},
      {"name": "scene_status", "format": "select", "options": ["구상", "초고", "수정", "완성"]},
      {"name": "include", "format": "select", "options": ["포함", "제외"]},
      {"name": "notes", "format": "text"},
      {"name": "target_words", "format": "number"},
      {"name": "pov", "format": "text"},
      {"name": "place", "format": "text"},
      {"name": "story_date", "format": "date"},
      {"name": "episode_no", "format": "number"},
      {"name": "target_chars", "format": "number"},
      {"name": "published_at", "format": "date"}]', null);
  end if;
  if not exists (select 1 from core.types where name = manuscript.shelf_frame()) then
    perform core.put_type(p_self_host, p_epoch, p_actor, manuscript.shelf_frame(), 'project', '{project}', '[]', '[
      {"name": "notes", "format": "text"}]', null);
  end if;
  return (select jsonb_build_object('types', jsonb_agg(jsonb_build_object('name', name, 'kind', kind, 'version', version) order by name collate "C"))
            from core.types where name in ('원고', manuscript.note_frame(), manuscript.shelf_frame()));
end $$;
