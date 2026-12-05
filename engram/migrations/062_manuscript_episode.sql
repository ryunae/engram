-- 062: 회차와 공백 포함 글자 수. 스키마 manuscript 안만 고친다(표와 코어는 그대로다).
-- 회차는 틀 「원고 글」의 역할 episode 이고 본문을 직접 가진다. 웹소설 연재는 회차마다 공백 포함 글자 수로 분량을 잰다.
-- manuscript.count 와 manuscript.children 의 답에는 열쇠를 더하기만 한다. 있던 열쇠는 이름과 뜻이 그대로라 옛 실행 파일도 돈다.
-- 틀은 새로 만들 때만 새 칸이 든다. 이미 있는 틀(운영 DB)은 이 파일이 바꾸지 않는다. 운영 틀에는 PUT /type 으로 더한다.

-- 공백 포함 글자 수. 줄바꿈만 뺀다.
-- 추정: 연재 플랫폼이 줄바꿈을 세는지는 확인하지 못했다. 세는 곳에 맞추려면 이 함수 하나만 고친다.
create function manuscript.chars_sp(p text) returns integer
language sql immutable as $$ select length(regexp_replace(p, '[\n\r]', '', 'g')) $$;

-- 0 보다 큰 숫자 칸을 정수로. 숫자가 아니거나 반올림해 0 이하면 없는 것으로 본다.
create function manuscript.pos_num(p jsonb) returns numeric
language sql immutable as $$
  select case when jsonb_typeof(p) = 'number' and round((p #>> '{}')::numeric) > 0 then round((p #>> '{}')::numeric) end
$$;

-- 회차 목표 글자 수의 기본값. 그 글이 든 원고(in 을 따라 올라간 맨 위 프로젝트)의 episode_target 이고, 없으면 5000 이다.
create function manuscript.episode_target(p_id bigint) returns numeric
language sql stable as $$
  with recursive up (id) as (select p_id union all select l.to_id from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select coalesce((select manuscript.pos_num(b.props -> 'episode_target')
                     from up u join core.items b on b.id = u.id
                    where b.kind = 'project' and not exists (select 1 from core.links l where l.from_id = u.id and l.kind = 'in')), 5000)
$$;

-- 글의 목표 글자 수(공백 포함). 글에 적힌 target_chars 가 먼저이고, 회차만 원고의 기본값(p_book)을 물려받는다.
create function manuscript.target_chars(p_props jsonb, p_book numeric) returns numeric
language sql immutable as $$
  select coalesce(manuscript.pos_num(p_props -> 'target_chars'), case when p_props ->> 'role' = 'episode' then p_book end)
$$;

-- 글자 수. 058 의 답에 chars_sp, total_chars_sp(공백 포함), target_chars 를 더한다.
create or replace function manuscript.count(p_id bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object(
           'id', r.id, 'words', manuscript.words(r.body), 'chars', manuscript.chars(r.body),
           'total_words', x.words, 'total_chars', x.chars, 'docs', x.docs,
           'target', case when r.kind = 'project' then r.props -> 'draft_target' else r.props -> 'target_words' end,
           'chars_sp', manuscript.chars_sp(r.body), 'total_chars_sp', x.chars_sp,
           'target_chars', case when r.kind = 'note' then manuscript.target_chars(r.props, manuscript.episode_target(r.id)) end)
    from core.items r,
         lateral (select coalesce(sum(manuscript.words(i.body)), 0) as words, coalesce(sum(manuscript.chars(i.body)), 0) as chars,
                         coalesce(sum(manuscript.chars_sp(i.body)), 0) as chars_sp,
                         count(*) filter (where i.body <> '') as docs
                    from manuscript.tree(r.id) t join core.items i on i.id = t.id
                   where t.counted and i.kind = 'note') x
   where r.id = p_id
$$;

-- 그릇 바로 아래. 058 의 줄에 chars_sp, episode_no, target_chars 를 더한다. 원고의 기본 목표는 그릇에서 한 번만 찾는다.
create or replace function manuscript.children(p_parent bigint) returns jsonb
language plpgsql stable as $$
declare par core.items; v_book numeric;
begin
  select * into par from core.items where id = p_parent;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_book := manuscript.episode_target(p_parent);
  return jsonb_build_object(
    'parent', jsonb_build_object('id', par.id, 'kind', par.kind, 'title', par.title, 'version', par.version),
    'items', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'link', k.link, 'n', k.n, 'pos', k.pos, 'title', i.title, 'version', i.version, 'status', s.status,
                'role', i.props -> 'role', 'synopsis', i.props -> 'synopsis', 'label', i.props -> 'label',
                'scene_status', i.props -> 'scene_status', 'include', i.props -> 'include',
                'words', manuscript.words(i.body), 'target', i.props -> 'target_words',
                'kids', (select count(*) from core.links l where l.to_id = i.id and l.kind = 'in'),
                'chars_sp', manuscript.chars_sp(i.body), 'episode_no', i.props -> 'episode_no',
                'target_chars', manuscript.target_chars(i.props, v_book)) order by k.pos), '[]')
                from manuscript.kids(p_parent) k join core.items i on i.id = k.id
                join core.state_at('infinity') s on s.id = i.id));
end $$;

-- 틀 둘. 새로 만드는 틀에만 회차 칸이 든다: 「원고」에 episode_target, 「원고 글」에 역할 episode 와 episode_no·target_chars·published_at.
-- 이미 있는 틀은 건드리지 않는다(058 과 같다).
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
      {"name": "role", "format": "select", "options": ["scene", "chapter", "folder", "character", "place", "episode"]},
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
  return (select jsonb_build_object('types', jsonb_agg(jsonb_build_object('name', name, 'kind', kind, 'version', version) order by name))
            from core.types where name in ('원고', manuscript.note_frame()));
end $$;
