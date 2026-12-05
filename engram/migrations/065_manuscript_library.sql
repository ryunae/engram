-- 065: 공용 자료집. 함수만 더하고 고친다. 표, 연결 종류, 있던 데이터는 그대로다.
-- 인물·장소·아이템·설정 시트를 원고 밖 「자료집」(틀 「자료집」의 프로젝트)에 한 장씩 두고 여러 원고가 같이 쓴다.
-- 시트는 지금처럼 틀 「원고 글」의 노트이고 자료집 아래에 in 으로 놓인다. 원고는 자료집을 bookmark 로 잇는다(058 의 연결 그대로).
-- 글에서 시트로는 cast(인물), setting(장소), bookmark(아이템·설정)다.
-- 운영 DB 의 틀은 이 마이그레이션이 건드리지 않는다. 「자료집」은 /ms/init 이, 역할 item·lore 는 PUT /type 이 올린다.

create function manuscript.shelf_frame() returns text language sql immutable as $$ select '자료집'::text $$;

-- 시트 역할인가. 시트는 어디에 놓여도 글자 수에 세지 않는다.
create function manuscript.is_sheet(p_props jsonb) returns boolean
language sql immutable as $$ select coalesce(p_props ->> 'role', '') in ('character', 'place', 'item', 'lore') $$;

-- 본문의 빈 줄이 아닌 첫 줄, 많아야 p_max 자.
create function manuscript.first_line(p_body text, p_max integer) returns text
language sql immutable as $$
  select left(btrim(split_part(ltrim(coalesce(p_body, ''), E' \t\r\n'), E'\n', 1), E' \t\r'), p_max)
$$;

-- 058 의 counted 에 시트를 더한다. 제외로 표시했거나 취소한 글, 그리고 시트는 세지 않는다.
create or replace function manuscript.counted(p_id bigint) returns boolean
language sql stable as $$
  select coalesce(i.props ->> 'include', '') <> '제외' and coalesce(s.status, '') <> 'cancelled'
         and not (i.kind = 'note' and manuscript.is_sheet(i.props))
    from core.items i join core.state_at('infinity') s on s.id = i.id where i.id = p_id
$$;

-- 답의 틀 순서는 DB 의 글자 정렬과 상관없이 같다(collate "C": 원고, 원고 글, 자료집).
-- 틀 셋. 062 의 init 에 틀 「자료집」과 역할 item(아이템)·lore(설정)를 더한다. 이미 있는 틀은 건드리지 않는다(058 과 같다).
create or replace function manuscript.init(p_self_host text, p_epoch integer, p_actor text) returns jsonb
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.types where name = '원고') then
    perform core.put_type(p_self_host, p_epoch, p_actor, '원고', 'project', '{project}', '[]', '[
      {"name": "draft_target", "format": "number"}, {"name": "notes", "format": "text"},
      {"name": "episode_target", "format": "number"}]', null);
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

-- 그릇 아래의 시트를 바인더 순서로. 취소한 시트는 뺀다. p_from 이 있으면 그 글에서 이 시트로 건 연결(cast, setting, bookmark 순으로 하나)을 linked 에 싣는다.
create function manuscript.sheets(p_root bigint, p_from bigint) returns jsonb
language sql stable as $$
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', i.id, 'title', i.title, 'version', i.version, 'role', i.props -> 'role',
           'summary', manuscript.first_line(i.body, 120), 'chars', manuscript.chars(i.body),
           'linked', (select jsonb_build_object('link', l.id, 'kind', l.kind) from core.links l
                       where l.from_id = p_from and l.to_id = i.id and l.kind in ('cast', 'setting', 'bookmark')
                       order by array_position(array['cast', 'setting', 'bookmark'], l.kind::text), l.id limit 1)) order by t.path), '[]')
    from manuscript.tree(p_root) t join core.items i on i.id = t.id join core.state_at('infinity') s on s.id = i.id
   where t.id <> p_root and i.kind = 'note' and manuscript.is_sheet(i.props) and coalesce(s.status, '') <> 'cancelled'
$$;

-- 원고(또는 원고 글 하나)가 쓰는 자료. 화면의 자료 서랍과 CLI 가 읽는다. 읽기만 한다.
-- book 은 맨 위 그릇이 프로젝트일 때 그 프로젝트다(그릇 없는 글이면 null 이고 자료집도 없다).
-- libraries 는 book 이 bookmark 로 이은 자료집을 이은 차례로: 그 안 시트와, 같은 자료집을 잇는 다른 원고(books).
-- local 은 book 나무 안에 놓인 시트다(자료집으로 옮기지 않은 옛 시트).
-- p_id 가 글이면 시트마다 그 글에서 건 연결이 linked 에 든다. 없으면 not_found.
create function manuscript.library(p_id bigint) returns jsonb
language plpgsql as $$
declare it core.items; root core.items; v_from bigint;
begin
  select * into it from core.items where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if it.kind not in ('note', 'project') then raise exception 'kb_reject:not_manuscript'; end if;
  with recursive up (id) as (select p_id union all select l.to_id from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select i.* into root from up u join core.items i on i.id = u.id
   where not exists (select 1 from core.links l where l.from_id = u.id and l.kind = 'in');
  v_from := case when it.kind = 'note' then p_id end;
  if root.kind <> 'project' then
    return jsonb_build_object('id', p_id, 'book', null, 'libraries', '[]'::jsonb, 'local', '[]'::jsonb);
  end if;
  return jsonb_build_object(
    'id', p_id,
    'book', jsonb_build_object('id', root.id, 'title', root.title, 'type', root.type),
    'libraries', (select coalesce(jsonb_agg(jsonb_build_object(
                           'id', b.id, 'title', b.title, 'version', b.version, 'link', l.id,
                           'books', (select coalesce(jsonb_agg(jsonb_build_object('id', o.id, 'title', o.title) order by o.id), '[]')
                                       from core.links ol join core.items o on o.id = ol.from_id
                                      where ol.to_id = b.id and ol.kind = 'bookmark' and o.kind = 'project' and o.id <> root.id),
                           'sheets', manuscript.sheets(b.id, v_from)) order by l.id), '[]')
                    from core.links l join core.items b on b.id = l.to_id
                   where l.from_id = root.id and l.kind = 'bookmark' and b.kind = 'project'
                     and b.type is not distinct from manuscript.shelf_frame()),
    'local', case when root.type is not distinct from manuscript.shelf_frame() then '[]'::jsonb else manuscript.sheets(root.id, v_from) end);
end $$;

-- 원고 나무 안의 시트를 자료집으로 옮긴다. p_apply 가 거짓이면 옮길 시트만 보여 주고 아무것도 쓰지 않는다.
-- 줄마다 지금 그릇(parent)이 있다. 되돌릴 때 이 줄대로 manuscript.move 를 다시 부른다.
-- 옮기면 바인더 순서대로 자료집 맨 뒤에 놓이고, 원고에서 자료집으로 bookmark 가 없으면 하나 건다(linked 는 옮긴 뒤에 이어져 있는가).
-- 글에서 시트로 건 연결(cast 등)은 그대로다. 시트의 project_id 는 바꾸지 않는다.
-- p_book 이 틀 「원고」, p_library 가 틀 「자료집」의 프로젝트가 아니면 not_manuscript, 없으면 not_found.
create function manuscript.shelve(
  p_self_host text, p_epoch integer, p_actor text, p_book bigint, p_library bigint, p_apply boolean
) returns jsonb
language plpgsql as $$
declare book core.items; shelf core.items; v_rows jsonb; v_id bigint; v_linked boolean;
begin
  if p_apply then
    perform core.gate(p_self_host, p_epoch);
    perform pg_advisory_xact_lock(hashtext('core.links'));
  end if;
  select * into book from core.items where id = p_book;
  if not found then raise exception 'kb_reject:not_found'; end if;
  select * into shelf from core.items where id = p_library;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if book.kind <> 'project' or book.type is distinct from '원고'
     or shelf.kind <> 'project' or shelf.type is distinct from manuscript.shelf_frame() then
    raise exception 'kb_reject:not_manuscript';
  end if;
  select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'title', i.title, 'role', i.props -> 'role',
                                               'parent', jsonb_build_object('id', par.id, 'title', par.title)) order by t.path), '[]')
    into v_rows
    from manuscript.tree(p_book) t join core.items i on i.id = t.id join core.items par on par.id = t.parent
   where i.kind = 'note' and manuscript.is_sheet(i.props);
  v_linked := exists (select 1 from core.links l where l.from_id = p_book and l.to_id = p_library and l.kind = 'bookmark');
  if p_apply then
    for v_id in select (x ->> 'id')::bigint from jsonb_array_elements(v_rows) with ordinality a(x, k) order by k loop
      perform manuscript.move(p_self_host, p_epoch, p_actor, v_id, p_library, null);
    end loop;
    if not v_linked then
      perform core.add_link(p_self_host, p_epoch, p_actor, p_book, p_library, 'bookmark', '{}', null);
      v_linked := true;
    end if;
  end if;
  return jsonb_build_object('book', jsonb_build_object('id', book.id, 'title', book.title),
                            'library', jsonb_build_object('id', shelf.id, 'title', shelf.title),
                            'applied', p_apply, 'linked', v_linked, 'sheets', v_rows);
end $$;

-- 063 의 context 에서 시트 구역만 넓힌다. 나머지는 그대로다.
create or replace function manuscript.context(p_id bigint, p_job text, p_budget integer) returns jsonb
language plpgsql as $$
declare
  it core.items := manuscript.note(p_id);
  root core.items;
  v_keys text[]; v_budget integer; v_room integer; v_total integer; v_over integer; v_len integer;
  v_up bigint[]; v_path numeric[];
  v_book jsonb := '[]'; v_arcs jsonb := '[]'; v_sheets jsonb := '[]'; v_recent jsonb := '[]'; v_now jsonb; v_short jsonb;
  v_cut text[] := '{}';
begin
  select j.keys, coalesce(p_budget, j.budget) into v_keys, v_budget from manuscript.ctx_job(p_job) j;
  if v_keys is null or v_budget not between 1000 and 200000 then raise exception 'kb_reject:invalid_change'; end if;
  v_room := v_budget - case when 'past' = any (v_keys) then least(3000, v_budget / 4) else 0 end;

  -- 뿌리부터 이 글까지. 그릇이 없는 글은 자기가 뿌리다.
  with recursive up (id, lvl) as (
    select p_id, 0 union all select l.to_id, up.lvl + 1 from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select array_agg(u.id order by u.lvl desc) into v_up from up u;
  select * into root from core.items where id = v_up[1];
  select t.path into v_path from manuscript.tree(root.id) t where t.id = p_id;

  if 'book' = any (v_keys) and root.id <> p_id and coalesce(btrim(root.props ->> 'notes'), '') <> '' then
    v_book := jsonb_build_array(jsonb_build_object('id', root.id, 'version', root.version, 'title', root.title,
                                                   'text', root.props ->> 'notes'));
  end if;

  -- 위 그릇(above)과, 위 그릇들보다 앞에 놓인 그릇의 줄거리. 바인더 순서다. 세지 않는 그릇(자료 폴더)은 뺀다.
  if 'arcs' = any (v_keys) then
    select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'version', i.version, 'title', i.title, 'text', i.props ->> 'synopsis',
                                                 'above', t.id = any (v_up)) order by t.path), '[]')
      into v_arcs
      from manuscript.tree(root.id) t join core.items i on i.id = t.id
     where t.id not in (root.id, p_id) and t.counted and i.kind = 'note' and t.parent = any (v_up) and t.path < v_path
       and coalesce(btrim(i.props ->> 'synopsis'), '') <> ''
       and exists (select 1 from core.links l where l.to_id = t.id and l.kind = 'in');
  end if;

  -- 시트 구역. 네 층이고 같은 글은 앞 층 하나로만 싣는다. 자료집 자체(원고 → 자료집 연결)는 싣지 않는다.
  --   1 이 글에 이은 글  2 위 그릇(장)에 이은 글(via above)  3 원고에 이은 글(via book): 여기까지는 본문 전체.
  --   4 원고가 이은 자료집의 나머지 시트(link library): 제목과 첫 줄 120자, 많아야 100개. digest 는 4층을 받지 않는다.
  -- 한 층 안에서는 cast, setting, bookmark 순이다. digest 는 제목만 받는다.
  if 'sheets' = any (v_keys) then
    with src as (
      select u.id, case when u.id = p_id then 1 when u.id = root.id then 3 else 2 end as lvl
        from unnest(v_up) u(id)),
    x as (
      select distinct on (l.to_id) l.to_id, l.kind, l.id as link, s.lvl,
             array_position(array['cast', 'setting', 'bookmark'], l.kind::text) as ord
        from src s join core.links l on l.from_id = s.id and l.kind in ('cast', 'setting', 'bookmark')
        join core.items t on t.id = l.to_id
       where not (t.kind = 'project' and t.type is not distinct from manuscript.shelf_frame()) and l.to_id <> p_id
       order by l.to_id, s.lvl, array_position(array['cast', 'setting', 'bookmark'], l.kind::text), l.id)
    select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'version', s.version, 'title', s.title, 'link', x.kind,
                                                 'text', case when p_job = 'digest' then '' else s.body end)
                              || case x.lvl when 2 then '{"via": "above"}'::jsonb when 3 then '{"via": "book"}'::jsonb else '{}'::jsonb end
                              order by x.lvl, x.ord, x.link), '[]')
      into v_sheets
      from x join core.items s on s.id = x.to_id;
    if p_job <> 'digest' and root.kind = 'project' and root.id <> p_id then
      select v_sheets || coalesce(jsonb_agg(jsonb_build_object('id', y.id, 'version', y.version, 'title', y.title, 'link', 'library',
                                                               'text', y.summary) order by y.shelf, y.path), '[]')
        into v_sheets
        from (select i.id, i.version, i.title, manuscript.first_line(i.body, 120) as summary, l.id as shelf, t.path
                from core.links l join core.items b on b.id = l.to_id, lateral manuscript.tree(b.id) t
                join core.items i on i.id = t.id join core.state_at('infinity') st on st.id = i.id
               where l.from_id = root.id and l.kind = 'bookmark' and b.kind = 'project'
                 and b.type is not distinct from manuscript.shelf_frame()
                 and i.kind = 'note' and manuscript.is_sheet(i.props) and coalesce(st.status, '') <> 'cancelled' and i.id <> p_id
                 and not exists (select 1 from jsonb_array_elements(v_sheets) e where (e ->> 'id')::bigint = i.id)
               order by l.id, t.path limit 100) y;
    end if;
  end if;

  -- 앞 글 셋. manuscript.scene 과 같은 규칙이다: 바인더 순서에서 같은 역할, 세는 글만. 바로 앞 글은 본문 끝 1,500자를 tail 로 싣는다.
  if 'recent' = any (v_keys) then
    with ord as materialized (
      select t.id, row_number() over (order by t.path) as rn
        from manuscript.tree(root.id) t join core.items i on i.id = t.id
       where i.kind = 'note' and (t.counted or t.id = p_id) and i.props -> 'role' is not distinct from it.props -> 'role'),
    me as (select rn from ord where id = p_id)
    select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'version', i.version, 'title', i.title,
                                                 'text', coalesce(i.props ->> 'synopsis', ''))
                              || case when o.rn = me.rn - 1 and i.body <> '' then jsonb_build_object('tail', right(i.body, 1500))
                                      else '{}'::jsonb end order by o.rn), '[]')
      into v_recent
      from ord o join me on o.rn between me.rn - 3 and me.rn - 1 join core.items i on i.id = o.id;
  end if;

  -- 목표 글자는 manuscript.count 가 주면 그것을 쓴다(062 가 먼저 들어온 DB). 없으면 글에 적힌 값이다.
  v_now := jsonb_build_array(jsonb_strip_nulls(jsonb_build_object(
             'id', it.id, 'version', it.version, 'title', it.title, 'text', it.body,
             'synopsis', it.props -> 'synopsis', 'notes', it.props -> 'notes',
             'target_chars', coalesce(manuscript.count(p_id) -> 'target_chars', it.props -> 'target_chars'),
             'target_words', it.props -> 'target_words')));

  v_total := manuscript.ctx_chars(v_book) + manuscript.ctx_chars(v_arcs) + manuscript.ctx_chars(v_sheets)
             + manuscript.ctx_chars(v_recent) + manuscript.ctx_chars(v_now);
  if v_total > v_room and p_job <> 'digest' then
    select coalesce(jsonb_agg(x || jsonb_build_object(
             'text', left(btrim(split_part(ltrim(x ->> 'text', E' \t\r\n'), E'\n', 1), E' \t\r'), 500)) order by k), '[]')
      into v_short from jsonb_array_elements(v_sheets) with ordinality a(x, k);
    if v_short <> v_sheets then
      v_total := v_total - manuscript.ctx_chars(v_sheets) + manuscript.ctx_chars(v_short);
      v_sheets := v_short;
      v_cut := v_cut || 'sheets'::text;
    end if;
  end if;
  if v_total > v_room then
    select coalesce(jsonb_agg(x || jsonb_build_object('text', left(x ->> 'text', 300)) order by k), '[]')
      into v_short from jsonb_array_elements(v_arcs) with ordinality a(x, k) where (x ->> 'above')::boolean;
    if v_short <> v_arcs then
      v_total := v_total - manuscript.ctx_chars(v_arcs) + manuscript.ctx_chars(v_short);
      v_arcs := v_short;
      v_cut := v_cut || 'arcs'::text;
    end if;
  end if;
  v_over := v_total - v_room;
  v_len := length(v_recent -> -1 ->> 'tail');
  if v_over > 0 and v_len > 0 then
    v_recent := jsonb_set(v_recent, '{-1}', case when v_len > v_over
                  then (v_recent -> -1) || jsonb_build_object('tail', right(v_recent -> -1 ->> 'tail', v_len - v_over))
                  else (v_recent -> -1) - 'tail' end);
    v_total := v_total - least(v_len, v_over);
    v_cut := v_cut || 'recent'::text;
  end if;

  return jsonb_build_object(
    'id', it.id, 'version', it.version, 'job', p_job, 'budget', v_budget, 'chars', v_total,
    'sections', (select jsonb_agg(jsonb_build_object('key', u.k, 'title', s.title, 'chars', manuscript.ctx_chars(s.items),
                                                     'cut', u.k = any (v_cut), 'items', s.items) order by u.n)
                   from unnest(v_keys) with ordinality u(k, n),
                        lateral (select case u.k when 'book' then '작품 고정부' when 'arcs' then '아크 요약' when 'sheets' then '인물·장소·설정'
                                                 when 'state' then '지금 시점 상태' when 'threads' then '열린 복선' when 'recent' then '직전 글'
                                                 when 'past' then '관련 과거 대목' when 'now' then '이번 글' end as title,
                                        case u.k when 'book' then v_book when 'arcs' then v_arcs when 'sheets' then v_sheets
                                                 when 'recent' then v_recent when 'now' then v_now else '[]'::jsonb end as items) s));
end $$;

-- 064 의 outline 이 틀 「자료집」도 받는다. 자료집을 원고 화면으로 열어 시트를 고칠 수 있게.
create or replace function manuscript.outline(p_root bigint) returns jsonb
language plpgsql as $$
declare root core.items; v_book numeric;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into root from core.items where id = p_root;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind <> 'project' or root.type is null or root.type not in ('원고', manuscript.shelf_frame()) then raise exception 'kb_reject:not_manuscript'; end if;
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
