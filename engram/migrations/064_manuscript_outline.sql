-- 064: 원고 나무를 한 번에 읽기, 원고별 요약, 여러 글 한꺼번에 옮기기. 함수 셋만 더한다. 표와 틀, 있던 함수는 그대로다.
-- 화면이 펼친 층만 읽던 것을 원고 전체로 넓힌다(/ms/tree, /ms/books, /ms/move 의 ids).
-- 나무는 058 의 manuscript.tree 를, 옮기기는 manuscript.move 를 그대로 부른다.

-- 원고 아래 전부를 바인더 순서로. 원고 자신은 root 에만 있고 줄에는 없다. 본문은 싣지 않는다.
-- depth 는 원고 바로 아래가 1, pos 는 형제 사이 자리(1부터)다. counted 는 글자 수에 드는가(제외·취소한 글과 그 아래는 거짓).
-- edited_at 은 그 글의 마지막 변경 기록(core.item_events)이 들어온 시각이다. 옮기기는 연결 기록이라 여기에 들지 않는다.
-- 틀 「원고」의 프로젝트가 아니면 not_manuscript, 없으면 not_found.
create function manuscript.outline(p_root bigint) returns jsonb
language plpgsql as $$
declare root core.items; v_book numeric;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into root from core.items where id = p_root;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind <> 'project' or root.type is distinct from '원고' then raise exception 'kb_reject:not_manuscript'; end if;
  v_book := manuscript.episode_target(p_root);
  return jsonb_build_object(
    'root', jsonb_build_object('id', root.id, 'title', root.title, 'version', root.version),
    'items', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'parent', t.parent, 'depth', t.depth, 'pos', t.pos, 'title', i.title, 'version', i.version, 'status', s.status,
                'role', i.props -> 'role', 'synopsis', i.props -> 'synopsis', 'scene_status', i.props -> 'scene_status',
                'label', i.props -> 'label', 'include', i.props -> 'include', 'pov', i.props -> 'pov', 'place', i.props -> 'place',
                'episode_no', i.props -> 'episode_no', 'chars_sp', manuscript.chars_sp(i.body),
                'target_chars', manuscript.target_chars(i.props, v_book), 'published_at', i.props -> 'published_at',
                'kids', (select count(*) from core.links l where l.to_id = i.id and l.kind = 'in'),
                'counted', t.counted,
                'edited_at', (select max(e.received_at) from core.item_events e where e.item_id = i.id),
                'cast', (select coalesce(jsonb_agg(l.to_id order by l.id), '[]') from core.links l
                          where l.from_id = i.id and l.kind = 'cast'),
                'setting', (select coalesce(jsonb_agg(l.to_id order by l.id), '[]') from core.links l
                             where l.from_id = i.id and l.kind = 'setting')) order by t.path), '[]')
                from (select x.*, row_number() over (partition by x.parent order by x.path) as pos
                        from manuscript.tree(p_root) x where x.id <> p_root) t
                join core.items i on i.id = t.id
                join core.state_at('infinity') s on s.id = i.id));
end $$;

-- 원고(틀 「원고」의 프로젝트)마다 한 줄. 최근에 고친 원고가 앞이다.
-- 세는 글은 그 원고 아래에서 counted 가 참인 노트뿐이다.
-- by_status 는 진행 상태별 글 수다. 회차(episode)와 장면(scene)만 세고 장·폴더·인물·장소 같은 나머지 역할은 뺀다(진행 막대가 그릇 때문에 흐려지지 않게).
-- 상태가 없는 글은 빈 이름('')에 든다.
-- episodes 는 회차 수, episodes_full 은 공백 포함 글자 수가 목표(062 의 target_chars)에 닿은 회차 수다.
-- edited_at 과 edited 는 세는 글 가운데 마지막으로 바뀐 글의 시각과 그 글이다.
create function manuscript.books() returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return jsonb_build_object('items', (
    with b as materialized (
      select p.id, p.title, p.props, manuscript.episode_target(p.id) as target
        from core.items p where p.kind = 'project' and p.type = '원고'),
    n as materialized (
      select b.id as book, i.id, i.title, coalesce(i.props ->> 'scene_status', '') as scene_status,
             coalesce(i.props ->> 'role', '') = 'episode' as episode,
             coalesce(i.props ->> 'role', '') in ('episode', 'scene') as writing,
             manuscript.chars_sp(i.body) as chars_sp, manuscript.target_chars(i.props, b.target) as target,
             (select max(e.received_at) from core.item_events e where e.item_id = i.id) as edited_at
        from b, lateral manuscript.tree(b.id) t join core.items i on i.id = t.id
       where t.counted and i.kind = 'note')
    select coalesce(jsonb_agg(jsonb_build_object(
             'id', b.id, 'name', b.title, 'notes', b.props -> 'notes',
             'episodes', a.episodes, 'episodes_full', a.episodes_full, 'total_chars_sp', a.total_chars_sp,
             'by_status', st.by_status, 'edited_at', a.edited_at, 'edited', last.edited)
             order by a.edited_at desc nulls last, b.id desc), '[]')
      from b,
           lateral (select count(*) filter (where n.episode) as episodes,
                           count(*) filter (where n.episode and n.chars_sp >= n.target) as episodes_full,
                           coalesce(sum(n.chars_sp), 0) as total_chars_sp, max(n.edited_at) as edited_at
                      from n where n.book = b.id) a,
           lateral (select coalesce(jsonb_object_agg(x.scene_status, x.c), '{}') as by_status
                      from (select n.scene_status, count(*) as c from n where n.book = b.id and n.writing group by 1) x) st,
           lateral (select (select jsonb_build_object('id', n.id, 'title', n.title) from n
                             where n.book = b.id and n.edited_at is not null
                             order by n.edited_at desc, n.id desc limit 1) as edited) last));
end $$;

-- 여러 글을 한 그릇으로. 준 글을 지금의 바인더 순서로 줄 세워 p_before 앞에(없으면 맨 뒤에) 차례로 넣는다.
-- 글 하나하나는 manuscript.move 가 옮긴다. 하나라도 거절되면 예외가 문 전체를 되돌려 아무것도 옮기지 않는다.
-- 이미 그 그릇에 있는 글은 자리만 옮긴다. 그릇과 그 아래 글을 같이 주면 아래 글도 그릇 밖으로 나와 나란히 놓인다.
-- 글은 1~200개, 겹치면 안 되고 p_before 가 그 안에 있으면 안 된다(invalid_change). 없는 글이 섞였으면 not_found.
create function manuscript.move_many(
  p_self_host text, p_epoch integer, p_actor text, p_ids bigint[], p_parent bigint, p_before bigint
) returns jsonb
language plpgsql as $$
declare v_ids bigint[]; v_id bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  perform pg_advisory_xact_lock(hashtext('core.links'));
  if p_ids is null or cardinality(p_ids) not between 1 and 200
     or cardinality(p_ids) <> (select count(distinct x) from unnest(p_ids) x) or p_before = any (p_ids) then
    raise exception 'kb_reject:invalid_change';
  end if;
  -- 글마다 맨 위 그릇까지 올라가 그 나무의 path 로 줄 세운다. 나무가 여럿이면 맨 위 그릇의 id 순이다.
  with recursive up (cur) as (
    select x from unnest(p_ids) x
    union
    select l.to_id from up join core.links l on l.from_id = up.cur and l.kind = 'in')
  select array_agg(t.id order by r.cur, t.path) into v_ids
    from up r, lateral manuscript.tree(r.cur) t
   where not exists (select 1 from core.links l where l.from_id = r.cur and l.kind = 'in') and t.id = any (p_ids);
  if v_ids is null or cardinality(v_ids) <> cardinality(p_ids) then raise exception 'kb_reject:not_found'; end if;
  foreach v_id in array v_ids loop
    perform manuscript.move(p_self_host, p_epoch, p_actor, v_id, p_parent, p_before);
  end loop;
  return jsonb_build_object('moved', to_jsonb(v_ids));
end $$;
