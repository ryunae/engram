CREATE OR REPLACE FUNCTION core.progress(p_owner text, p_today date)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 레벨: 주인이 끝낸 일, 남긴 노트, 루틴 체크를 하나에 1씩 세고 100개마다 한 단계다. 저장하지 않고 읽을 때마다 기록에서 센다.
  -- 주인 것은 이름표가 주인이거나(화면에서 한 일은 원문이 없다) 원문이 주인의 말(봇에게 시킴)인 것이다. 루틴 체크는 주인 이름표만 센다.
  -- 봇이 표시를 잘못 붙이거나 한꺼번에 가져와도 튀지 않게 하루에 재료마다 30 까지만 센다.
  -- ponytail: 읽을 때마다 변경 기록 전체를 훑는다(지금 1만 줄대). 느려지면 부분 색인이나 달별 합으로 바꾼다.
  with done as (
    -- 개인 할 일을 주인이 처음 끝낸 날. 다시 열었다 끝내도 한 번이다. 작업판 일은 뺀다
    select distinct on (e.item_id) (e.occurred_at at time zone core.tz())::date as day
      from core.item_events e join core.items i on i.id = e.item_id
      left join core.documents d on d.id = e.document_id
     where e.changes_slim ->> 'status' = 'done' and i.kind = 'task' and not core.work_task(i.id)
       and (e.actor = p_owner or d.said_by = 'user')
     order by e.item_id, e.occurred_at, e.version),
  notes as (
    -- 남긴 노트는 만든 판의 날짜로 센다. 가져온 노트, 원고 글, 봇용 노트는 빼고, 루틴 노트는 아래에서 칸으로 센다
    select (e.changes_slim ->> 'day')::date as day
      from core.items i join core.item_events e on e.item_id = i.id and e.version = 1
      join core.documents d on d.id = i.document_id
     where i.kind = 'note' and i.type is distinct from '루틴' and not core.day_hidden(i.id, i.tags)
       and (i.created_by = p_owner or d.said_by = 'user')),
  checks as (
    -- 루틴 칸마다 처음 「했음」이 된 판. 그 판의 이름표가 주인이고 지금도 「했음」이면 센다
    select distinct on (e.item_id, c.key) (v.changes_slim ->> 'day')::date as day, e.actor, i.props ->> c.key as cur
      from core.items i join core.item_events e on e.item_id = i.id
      join core.item_events v on v.item_id = i.id and v.version = 1
      cross join lateral jsonb_each_text(e.changes_slim -> 'props') c
     where i.kind = 'note' and i.type = '루틴' and c.value = '했음'
     order by e.item_id, c.key, e.version),
  per_day as (
    select day, least(count(*), 30) as n from done group by day
    union all
    select day, least(count(*), 30) from notes group by day
    union all
    select day, least(count(*), 30) from checks where actor = p_owner and cur = '했음' group by day),
  t as (
    select coalesce(sum(n), 0)::integer as total,
           coalesce(sum(n) filter (where day >= date_trunc('week', p_today)::date), 0)::integer as week
      from per_day where day <= p_today)
  select jsonb_build_object('total', total, 'per_level', 100, 'level', total / 100, 'into', total % 100, 'week', week) from t
$function$;
