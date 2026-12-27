-- 별자리 지도(새 화면 /about, 2026-12-26). 별은 영역(kind project, subkind area)이고, 살아 있는 별(단계 계획중·진행중)마다 수를 싣는다.
-- 수는 core.star_direct 로 세고, 큰 별은 아래 별(parent 연결) 것까지 센다(core.member_ids 와 같은 몫).
-- 세는 것: 노트(살아 있는 것, 원고 글 빼고), 남은 할 일(todo, blocked), 살아 있는 일정, 일지. today 는 날이 오늘까지 온 남은 할 일과 오늘 걸린 일정이다.
-- notes_own 은 아래 별 어디에도 없는 노트 수다(나누기 제안 기준, 사용자 결정 12/26: split_at 개를 넘으면 제안).
-- split_at 은 설정 star_split_at(core.star_split_at)이고, split_due 는 맨 위 별이고 넘긴 뒤로 기준만큼 더 늘었을 때다(core.star_split_state).
-- floating 은 어느 별에도 없는 것: 노트(기억·원고 글·그날 노트 빼고), 남은 할 일, 오늘부터의 일정. 끝난 할 일과 지난 일정은 세지 않는다.
-- memories 는 기억 노트 수(별과 상관없이). pins 는 지도에 늘 놓는 큰 별(설정 star_pins)에서 살아 있는 맨 위 별만 남긴 것이다.
-- 고정한 별을 다른 별에 합쳤으면(core.star_merged_into) 그 자리는 합친 별이 잇는다. 합치기를 되돌리면 옛 별이 저절로 돌아온다.
-- 117 앞의 DB 에 함수 파일만 깔아도 되게 plpgsql 로 둔다(본문은 부를 때 읽는다).
CREATE OR REPLACE FUNCTION core.star_map(p_today date DEFAULT NULL::date)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_today date := coalesce(p_today, (now() at time zone core.tz())::date); v jsonb; v_at integer := core.star_split_at();
  v_skip jsonb := coalesce((select f.value from core.prefs f where f.name = 'star_split_skip' and jsonb_typeof(f.value) = 'object'), '{}');
begin
  with s as materialized (
    select t.id, t.kind, t.status, t.day, coalesce(t.end_day, t.day) as last_day, t.occurred_at, i.type, i.subkind, t.title,
           coalesce(d.source_key like 'daily:%', false) as daily
      from core.state_at('infinity') t join core.items i on i.id = t.id left join core.documents d on d.id = t.document_id),
  areas as materialized (
    select a.id, a.title as name, a.status, core.stage_of(a.type, a.status) as stage,
           (select l.to_id from core.links l join core.items b on b.id = l.to_id and b.subkind = 'area'
             where l.from_id = a.id and l.kind = 'parent' order by l.id limit 1) as parent_id
      from s a where a.kind = 'project' and a.subkind = 'area'),
  direct as materialized (select * from core.star_direct(array(select id from areas))),
  scoped as materialized (
    select d.star, d.item,
           not exists (select 1 from direct c join areas ca on ca.id = c.star where ca.parent_id = d.star and c.item = d.item) as own
      from direct d
    union all
    select a.parent_id, d.item, false from direct d join areas a on a.id = d.star where a.parent_id is not null),
  sorted as materialized (
    select x.star, x.item, x.own, m.kind, m.type, m.occurred_at,
           m.kind = 'note' and m.status = 'active' and m.type is distinct from '원고 글' as note,
           m.kind = 'task' and m.status in ('todo', 'blocked') as task,
           m.kind = 'event' and m.status = 'active' as event,
           m.kind = 'log' and m.status = 'active' as log,
           (m.kind = 'task' and m.status in ('todo', 'blocked') and m.day <= v_today)
             or (m.kind = 'event' and m.status = 'active' and m.day <= v_today and m.last_day >= v_today) as today
      from scoped x join s m on m.id = x.item),
  counted as (
    select c.star,
           count(distinct c.item) filter (where c.note) as notes,
           count(distinct c.item) filter (where c.note and c.own) as notes_own,
           count(distinct c.item) filter (where c.task) as tasks,
           count(distinct c.item) filter (where c.event) as events,
           count(distinct c.item) filter (where c.log) as logs,
           count(distinct c.item) filter (where c.today) as today,
           count(distinct c.item) filter (where c.note and c.type = '기억') as memories,
           max(c.occurred_at) filter (where c.note or c.task or c.event or c.log) as last_at
      from sorted c group by c.star),
  live as materialized (select * from areas a where a.stage in ('계획중', '진행중')),
  starred as materialized (select distinct item from direct)
  select jsonb_build_object(
    'today', v_today,
    'split_at', v_at,
    'stars', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', a.id, 'name', a.name, 'status', a.status, 'stage', a.stage,
                'parent_id', (select p.id from live p where p.id = a.parent_id),
                'notes', coalesce(c.notes, 0), 'notes_own', coalesce(c.notes_own, 0), 'tasks', coalesce(c.tasks, 0),
                'events', coalesce(c.events, 0), 'logs', coalesce(c.logs, 0), 'today', coalesce(c.today, 0),
                'memories', coalesce(c.memories, 0),
                'total', coalesce(c.notes, 0) + coalesce(c.tasks, 0) + coalesce(c.events, 0) + coalesce(c.logs, 0),
                'last_at', c.last_at,
                'split_due', a.parent_id is null and coalesce(c.notes_own, 0)
                               - coalesce(case when (v_skip ->> a.id::text) ~ '^[0-9]{1,9}$' then (v_skip ->> a.id::text)::integer end, 0) > v_at)
                order by a.name collate "C", a.id), '[]')
                from live a left join counted c on c.star = a.id),
    'floating', (select jsonb_build_object(
                   'notes', count(*) filter (where m.kind = 'note' and m.status = 'active' and m.type is distinct from '원고 글'
                                               and m.type is distinct from '기억' and not m.daily),
                   'tasks', count(*) filter (where m.kind = 'task' and m.status in ('todo', 'blocked')),
                   'events', count(*) filter (where m.kind = 'event' and m.status = 'active' and m.last_day >= v_today))
                   from s m where m.kind in ('note', 'task', 'event') and not exists (select 1 from starred x where x.item = m.id)),
    'memories', (select count(*) from s m where m.kind = 'note' and m.status = 'active' and m.type = '기억'),
    'pins', (select coalesce(jsonb_agg(p.id order by p.o), '[]')
               from (select distinct on (r.id) r.id, r.o
                       from (select case when exists (select 1 from live a where a.id = (e.v #>> '{}')::bigint) then (e.v #>> '{}')::bigint
                                         else coalesce(core.star_merged_into((e.v #>> '{}')::bigint), (e.v #>> '{}')::bigint) end as id, e.o
                               from core.prefs f, jsonb_array_elements(f.value) with ordinality e(v, o)
                              where f.name = 'star_pins' and jsonb_typeof(f.value) = 'array' and jsonb_typeof(e.v) = 'number') r
                      order by r.id, r.o) p
              where exists (select 1 from live a where a.id = p.id and not exists (select 1 from live b where b.id = a.parent_id))))
    into v;
  return v;
end $function$;
