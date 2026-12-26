CREATE OR REPLACE FUNCTION core.brief_memories(p_hide text[], p_actor text, p_area bigint, p_project bigint DEFAULT NULL, p_tag text DEFAULT NULL)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 시작 안내(GET /brief)의 기억 칸. core.brief 와 따로 둔 것은 그 인자를 바꾸지 않으려고다(옛 실행 파일이 그대로 돈다).
  -- memories: 확인된 기억(틀 기억 + 지식, core.memory_hidden 이 아닌 것)을 종류별로. 칸 「고정」이 켜진 것 먼저,
  --   그다음 글(제목·본문·칸)을 최근에 고친 순으로 본문 500자까지, 예산 안에서 싣고 넘친 수는 cut.
  --   태그·프로젝트·상태만 바뀐 변경 기록은 고친 때로 치지 않는다(봇이 태그를 붙였다 떼어 순서를 못 바꾸게).
  --   넘친 기억은 번호와 제목(60자)만 cut_list 로 20개까지 같은 순서로 낸다. 예산은 둘이고 서로 밀어내지 않는다: 칸 「프로젝트 전용」이 없는 기억은 10,000자,
  --   켜진 기억(이번 프로젝트 것)은 4,000자. cut 은 둘의 합이고 그 가운데 프로젝트 전용 몫이 cut_project. 영역(p_area)을 주면 그 영역(core.member_ids)과 영역 없는 기억만.
  --   가릴 태그(p_hide, 바깥 문)가 있으면 core.area_hidden 으로 가린 영역과 가릴 태그의 기억을 뺀다.
  -- 칸 「프로젝트 전용」이 켜진 기억은 그 기억의 프로젝트(p_project)로 부를 때만 싣는다. 그래서 빠진 수는 elsewhere.
  --   프로젝트가 붙어 있기만 한 기억은 늘 싣는다. 세 인자로 부르는 옛 실행 파일은 p_project 가 null 이다.
  -- 태그(p_tag, 론도 연결)를 주면 그 태그가 붙은 기억만 싣고 센다(예산·cut·elsewhere 모두 그 기억 안에서). 옛 실행 파일은 null 이다.
  -- mine: 부른 봇(p_actor)이 남긴 확인 안 된 제안의 제목과 번호만(본문은 안 싣는다). 30일 넘은 것은 수(mine_old)만.
  with live as (
    select i.id, i.title, i.body, i.props, i.tags, i.created_by, i.received_at, i.project_id,
           coalesce((select max(e.occurred_at) from core.item_events e
                      where e.item_id = i.id and e.changes ?| array['title', 'body', 'props']), i.received_at) as touched
      from core.items i
     where i.kind = 'note' and '지식' = any (i.tags)
       and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                      where s.item_id = i.id and s.changes_slim ? 'status'
                      order by s.occurred_at desc, s.version desc limit 1), '') <> 'cancelled'
       and not core.area_hidden(i.id, p_hide)),
  seen as (
    select l.*, coalesce(l.props -> '프로젝트 전용' = 'true', false) and l.project_id is distinct from p_project as elsewhere
      from live l
      join core.items i on i.id = l.id
     where i.type = '기억' and not core.memory_hidden(l.id) and (p_tag is null or p_tag = any (l.tags))
       and (p_area is null or l.id in (select * from core.member_ids(p_area)) or core.areas_of(l.id) = '[]'::jsonb)),
  mem as (
    select l.*, left(l.body, 500) as cut_body, case when l.own then 4000 else 10000 end as cap,
           sum(char_length(l.title) + least(char_length(l.body), 500))
             over (partition by l.own order by l.fixed desc, l.touched desc, l.id desc) as run
      from (select s.*, coalesce(s.props -> '프로젝트 전용' = 'true', false) as own,
                   coalesce(s.props -> '고정' = 'true', false) as fixed
              from seen s where not s.elsewhere) l),
  mine as (
    select l.id, l.title, l.received_at >= now() - interval '30 days' as fresh
      from live l
     where p_actor is not null and l.created_by = p_actor and '확인필요' = any (l.tags))
  select jsonb_build_object(
    'memories', (select coalesce(jsonb_object_agg(k.kind, k.rows), '{}') from (
                   select coalesce(m.props ->> '종류', '사실') as kind,
                          jsonb_agg(jsonb_build_object('id', m.id, 'title', m.title, 'body', m.cut_body, 'by', m.created_by,
                                                       'day', (m.touched at time zone core.tz())::date,
                                                       'review', m.props ->> '다시 볼 날') order by m.fixed desc, m.touched desc, m.id desc) as rows
                     from mem m where m.run <= m.cap group by 1) k),
    'cut', (select count(*) from mem where run > cap),
    'cut_project', (select count(*) from mem where run > cap and own),
    'cut_list', (select coalesce(jsonb_agg(jsonb_build_object('id', c.id, 'title', left(c.title, 60))
                                           order by c.own, c.fixed desc, c.touched desc, c.id desc), '[]')
                   from (select * from mem where run > cap order by own, fixed desc, touched desc, id desc limit 20) c),
    'elsewhere', (select count(*) from seen where elsewhere),
    'mine', (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'title', title) order by id desc), '[]') from mine where fresh),
    'mine_old', (select count(*) from mine where not fresh))
$function$;
