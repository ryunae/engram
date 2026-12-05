CREATE OR REPLACE FUNCTION manuscript.daily(p_root bigint, p_days integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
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
end $function$;
