-- 봇 기억이 닿는지(GET /brief/reads). /memory 표와 띠가 읽는다.
-- rows: 읽은 이름표와 살아 있는 봇 토큰 이름표마다 마지막으로 읽은 때(last_at, 없으면 null), 오늘·7일 횟수, 토큰 있음(token).
-- stale: 살아 있는 봇 토큰(owner 범위 없는 것)이 있는데 7일 넘게 안 읽은 이름표. 토큰을 만든 지, 또는 읽기를 세기 시작한 지
--   (ops.brief_reads 의 가장 이른 날 core.tz 자정, 줄이 없으면 오늘 자정) 7일이 안 됐으면 빼고 본다.
-- old_proposals: 7일 넘게 확인 안 된 기억 제안(지식 + 확인필요, 휴지통 뺌) 수. rules: 규칙 노트(core.brief 의 rules)가 있는지.
CREATE OR REPLACE FUNCTION ops.brief_seen()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  with today as (select (now() at time zone core.tz())::date as d),
  counting as (
    select coalesce((select min(day) from ops.brief_reads), (select d from today))::timestamp at time zone core.tz() as since),
  bots as (
    select actor, min(created_at) as since from auth.tokens
     where revoked_at is null and expires_at > now() and not ('owner' = any (scopes))
     group by actor),
  reads as (
    select actor, max(last_at) as last_at,
           coalesce(sum(n) filter (where day = (select d from today)), 0) as today,
           coalesce(sum(n) filter (where day > (select d from today) - 7), 0) as week
      from ops.brief_reads group by actor),
  rows as (
    select coalesce(r.actor, b.actor) as actor, r.last_at, coalesce(r.today, 0) as today, coalesce(r.week, 0) as week,
           b.actor is not null as token, b.since
      from reads r full join bots b on b.actor = r.actor)
  select jsonb_build_object(
    'rows', (select coalesce(jsonb_agg(jsonb_build_object('actor', actor, 'last_at', last_at, 'today', today, 'week', week, 'token', token)
                                       order by last_at desc nulls last, actor), '[]') from rows),
    'stale', (select coalesce(jsonb_agg(actor order by actor), '[]') from rows
               where token and greatest(last_at, since, (select since from counting)) < now() - interval '7 days'),
    'old_proposals', (select count(*) from core.items i
                       where i.kind = 'note' and '지식' = any (i.tags) and '확인필요' = any (i.tags)
                         and i.received_at < now() - interval '7 days'
                         and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                                        where s.item_id = i.id and s.changes_slim ? 'status'
                                        order by s.occurred_at desc, s.version desc limit 1), '') <> 'cancelled'),
    'rules', jsonb_typeof(core.brief(null) -> 'rules') = 'object')
$function$;
