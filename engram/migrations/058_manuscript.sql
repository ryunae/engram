-- 058: 원고. 장면·장·시트는 틀 「원고 글」이 붙은 note 이고 원고는 project 다. 새 kind 는 없다.
-- 코어에 더하는 것은 연결 종류 넷과 날짜 화면에서 가리기 한 줄이다. 틀 둘은 행이 아니라 manuscript.init 이 core.put_type 으로 올린다.
-- 스냅샷과 제안은 원고에만 맞는 표라 모듈 스키마 manuscript 에 둔다. 같은 DB 라 매시 덤프에 들어간다.
-- 이 스키마를 지워도 코어의 접수와 읽기는 그대로 돈다(/ms 경로만 멈춘다).

-- 나무 연결 in 은 자식 → 그릇. 부모 하나와 고리 거절은 core.add_link 가 one_per_from 으로 이미 한다.
-- 형제 차례는 연결 props 의 n 이다. 연결 props 를 고치는 길이 없어 차례를 바꿀 때는 끊고 다시 잇는다(manuscript.place).
insert into core.link_kinds (name, label, inverse_label, from_kinds, to_kinds, one_per_from) values
  ('in', '그릇', '안의 글', '{note}', '{note,project}', true),
  ('bookmark', '참조', '참조됨', '{note,project}', core.kinds(), false),
  ('cast', '등장인물', '나오는 글', '{note}', '{note}', false),
  ('setting', '장소', '이 장소의 글', '{note}', '{note}', false);
create unique index links_one_in on core.links (from_id) where kind = 'in';

-- 원고 글은 날짜 화면(하루·기간)에 내지 않는다. 가져온 장면 수백 개가 그날 보기에 한꺼번에 뜨지 않게.
create or replace function core.day_hidden(p_id bigint, p_tags text[]) returns boolean
language sql stable as $$
  select '봇용' = any (p_tags) or exists (select 1 from core.items i where i.id = p_id and i.type in ('볼트 노트', '원고 글'))
$$;

create schema manuscript;

create function manuscript.note_frame() returns text language sql immutable as $$ select '원고 글'::text $$;

-- 원고 틀 둘을 올린다. 이미 있는 틀은 건드리지 않는다(사람이 더한 선택지를 덮지 않게).
-- 라벨·진행 상태 목록은 틀의 select 선택지다. 바꾸려면 PUT /type 으로 이 틀의 options 를 고친다.
-- include 는 참·거짓 형식이 없어 select 다. 비어 있으면 포함으로 센다.
create function manuscript.init(p_self_host text, p_epoch integer, p_actor text) returns jsonb
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.types where name = '원고') then
    perform core.put_type(p_self_host, p_epoch, p_actor, '원고', 'project', '{project}', '[]', '[
      {"name": "draft_target", "format": "number"}, {"name": "notes", "format": "text"}]', null);
  end if;
  if not exists (select 1 from core.types where name = manuscript.note_frame()) then
    perform core.put_type(p_self_host, p_epoch, p_actor, manuscript.note_frame(), 'note', '{}', '[]', '[
      {"name": "role", "format": "select", "options": ["scene", "chapter", "folder", "character", "place"]},
      {"name": "synopsis", "format": "text"},
      {"name": "label", "format": "select", "options": ["빨강", "주황", "노랑", "초록", "파랑", "보라"]},
      {"name": "scene_status", "format": "select", "options": ["구상", "초고", "수정", "완성"]},
      {"name": "include", "format": "select", "options": ["포함", "제외"]},
      {"name": "notes", "format": "text"},
      {"name": "target_words", "format": "number"},
      {"name": "pov", "format": "text"},
      {"name": "place", "format": "text"},
      {"name": "story_date", "format": "date"}]', null);
  end if;
  return (select jsonb_build_object('types', jsonb_agg(jsonb_build_object('name', name, 'kind', kind, 'version', version) order by name))
            from core.types where name in ('원고', manuscript.note_frame()));
end $$;

-- 항목을 지우면(purge) 그 본문을 담은 스냅샷과 제안도 같이 지워진다.
create table manuscript.snapshots (
  id           bigint generated always as identity primary key,
  item_id      bigint not null references core.items (id) on delete cascade,
  taken_at     timestamptz not null default now(),
  actor        text not null check (actor <> ''),
  label        text not null default '',
  title        text not null,
  body         text not null,
  memo         text,
  item_version integer not null
);
create index snapshots_item on manuscript.snapshots (item_id, id);

-- 제안은 본문과 다른 행이다. 수락된 제안에는 적용 전 스냅샷이 꼭 있다.
create table manuscript.proposals (
  id            bigint generated always as identity primary key,
  item_id       bigint not null references core.items (id) on delete cascade,
  field         text not null default 'body' check (field in ('body', 'synopsis')),
  base_version  integer not null,
  before_text   text not null,
  proposed_text text not null,
  note          text,
  status        text not null default 'open' check (status in ('open', 'accepted', 'rejected')),
  actor         text not null check (actor <> ''),
  created_at    timestamptz not null default now(),
  decided_by    text,
  decided_at    timestamptz,
  decision_note text,
  applied_text  text,
  snapshot_id   bigint references manuscript.snapshots (id),
  check (status <> 'accepted' or snapshot_id is not null),
  check ((status = 'open') = (decided_by is null))
);
create index proposals_item on manuscript.proposals (item_id, id);

create function manuscript.words(p text) returns integer
language sql immutable as $$ select count(*)::integer from regexp_split_to_table(p, '\s+') w where w <> '' $$;

create function manuscript.chars(p text) returns integer
language sql immutable as $$ select length(regexp_replace(p, '\s', '', 'g')) $$;

-- 원고 글 한 줄. 없으면 not_found, 원고 글이 아니면 not_manuscript.
create function manuscript.note(p_id bigint, p_lock boolean default false) returns core.items
language plpgsql as $$
declare it core.items;
begin
  if p_lock then select * into it from core.items where id = p_id for update;
  else select * into it from core.items where id = p_id; end if;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if it.kind <> 'note' or it.type is distinct from manuscript.note_frame() then raise exception 'kb_reject:not_manuscript'; end if;
  return it;
end $$;

create function manuscript.n_of(p_props jsonb) returns numeric
language sql immutable as $$ select case when jsonb_typeof(p_props -> 'n') = 'number' then (p_props ->> 'n')::numeric end $$;

-- 그릇 바로 아래. n 순이고 n 없는 연결(link add 로 그냥 이은 것)은 뒤에 연결 id 순으로 선다.
create function manuscript.kids(p_parent bigint) returns table (id bigint, link bigint, n numeric, pos bigint)
language sql stable as $$
  select l.from_id, l.id, manuscript.n_of(l.props), row_number() over (order by manuscript.n_of(l.props) nulls last, l.id)
    from core.links l where l.to_id = p_parent and l.kind = 'in'
$$;

-- 글자 수에 드는가. 제외로 표시했거나 취소한(휴지통) 글은 세지 않는다.
create function manuscript.counted(p_id bigint) returns boolean
language sql stable as $$
  select coalesce(i.props ->> 'include', '') <> '제외' and coalesce(s.status, '') <> 'cancelled'
    from core.items i join core.state_at('infinity') s on s.id = i.id where i.id = p_id
$$;

-- 그릇과 그 아래 전부. path 로 줄 세우면 바인더 순서다. 제외·취소한 그릇 아래는 counted 가 거짓이다.
create function manuscript.tree(p_root bigint) returns table (id bigint, parent bigint, depth integer, path numeric[], counted boolean)
language sql stable as $$
  with recursive t (id, parent, depth, path, counted) as (
    select i.id, null::bigint, 0, '{}'::numeric[], manuscript.counted(i.id) from core.items i where i.id = p_root
    union all
    select l.from_id, t.id, t.depth + 1, t.path || coalesce(manuscript.n_of(l.props), 'infinity') || l.id::numeric,
           t.counted and manuscript.counted(l.from_id)
      from t join core.links l on l.to_id = t.id and l.kind = 'in')
  select * from t
$$;

-- 글자 수. 자기 본문과 아래 전체(자기 포함, 세는 것만). 목표는 장면이면 target_words, 원고면 draft_target.
create function manuscript.count(p_id bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object(
           'id', r.id, 'words', manuscript.words(r.body), 'chars', manuscript.chars(r.body),
           'total_words', x.words, 'total_chars', x.chars, 'docs', x.docs,
           'target', case when r.kind = 'project' then r.props -> 'draft_target' else r.props -> 'target_words' end)
    from core.items r,
         lateral (select coalesce(sum(manuscript.words(i.body)), 0) as words, coalesce(sum(manuscript.chars(i.body)), 0) as chars,
                         count(*) filter (where i.body <> '') as docs
                    from manuscript.tree(r.id) t join core.items i on i.id = t.id
                   where t.counted and i.kind = 'note') x
   where r.id = p_id
$$;

create function manuscript.children(p_parent bigint) returns jsonb
language plpgsql stable as $$
declare par core.items;
begin
  select * into par from core.items where id = p_parent;
  if not found then raise exception 'kb_reject:not_found'; end if;
  return jsonb_build_object(
    'parent', jsonb_build_object('id', par.id, 'kind', par.kind, 'title', par.title, 'version', par.version),
    'items', (select coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'link', k.link, 'n', k.n, 'pos', k.pos, 'title', i.title, 'version', i.version, 'status', s.status,
                'role', i.props -> 'role', 'synopsis', i.props -> 'synopsis', 'label', i.props -> 'label',
                'scene_status', i.props -> 'scene_status', 'include', i.props -> 'include',
                'words', manuscript.words(i.body), 'target', i.props -> 'target_words',
                'kids', (select count(*) from core.links l where l.to_id = i.id and l.kind = 'in')) order by k.pos), '[]')
                from manuscript.kids(p_parent) k join core.items i on i.id = k.id
                join core.state_at('infinity') s on s.id = i.id));
end $$;

-- 자식을 그릇의 n 자리에 둔다. 다른 그릇이나 다른 n 에 있으면 끊고 다시 잇는다(link_events 두 줄). 같으면 그대로다.
create function manuscript.place(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_parent bigint, p_n numeric) returns bigint
language plpgsql as $$
declare v_old core.links;
begin
  select * into v_old from core.links where from_id = p_id and kind = 'in';
  if found then
    if v_old.to_id = p_parent and manuscript.n_of(v_old.props) = p_n then return v_old.id; end if;
    perform core.remove_link(p_self_host, p_epoch, p_actor, v_old.id, null);
  end if;
  return core.add_link(p_self_host, p_epoch, p_actor, p_id, p_parent, 'in', jsonb_build_object('n', trim_scale(p_n)), null);
end $$;

-- 그릇의 자식을 이 차례대로 1, 2, 3 으로 매긴다. 자리가 이미 맞는 자식은 건드리지 않는다.
create function manuscript.lay(p_self_host text, p_epoch integer, p_actor text, p_parent bigint, p_ids bigint[]) returns void
language plpgsql as $$
begin
  perform manuscript.place(p_self_host, p_epoch, p_actor, x.id, p_parent, x.pos::numeric)
     from unnest(p_ids) with ordinality x(id, pos);
end $$;

-- 그릇을 바꾸거나 형제 사이 자리를 옮긴다. p_before 앞에 두고, 없으면 맨 뒤다.
-- 옮기는 글 하나만 다시 잇는다: 새 n 은 앞뒤 형제 n 의 가운데 값이다. 가운데 값이 더 안 나오면 형제 전체를 다시 매긴다.
create function manuscript.move(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_parent bigint, p_before bigint) returns jsonb
language plpgsql as $$
declare v_ids bigint[]; v_at integer; a numeric; b numeric; v_n numeric; v_clean boolean;
begin
  perform core.gate(p_self_host, p_epoch);
  -- add_link 와 같은 잠금이다. 형제를 읽고 쓰는 사이에 다른 연결 쓰기가 끼지 못한다.
  perform pg_advisory_xact_lock(hashtext('core.links'));
  if not exists (select 1 from core.items where id = p_id) or not exists (select 1 from core.items where id = p_parent) then
    raise exception 'kb_reject:not_found';
  end if;
  select coalesce(array_agg(k.id order by k.pos), '{}'), coalesce(bool_and(k.n is not null), true) into v_ids, v_clean
    from manuscript.kids(p_parent) k where k.id <> p_id;
  v_at := coalesce(array_position(v_ids, p_before), cardinality(v_ids) + 1);
  if p_before is not null and (p_before = p_id or v_at > cardinality(v_ids)) then raise exception 'kb_reject:invalid_change'; end if;
  select k.n into a from manuscript.kids(p_parent) k where k.id = v_ids[v_at - 1];
  select k.n into b from manuscript.kids(p_parent) k where k.id = v_ids[v_at];
  v_n := case when a is null and b is null then 1 when b is null then floor(a) + 1 when a is null then ceil(b) - 1 else (a + b) / 2 end;
  if v_clean and (a is null or v_n > a) and (b is null or v_n < b) then
    perform manuscript.place(p_self_host, p_epoch, p_actor, p_id, p_parent, v_n);
  else
    perform manuscript.lay(p_self_host, p_epoch, p_actor, p_parent, v_ids[1:v_at - 1] || p_id || v_ids[v_at:]);
  end if;
  return (select jsonb_build_object('id', p_id, 'parent', p_parent, 'link', k.link, 'n', k.n, 'pos', k.pos)
            from manuscript.kids(p_parent) k where k.id = p_id);
end $$;

-- 형제를 1, 2, 3 으로 다시 매긴다. p_order 가 있으면 그 차례이고 지금 자식과 똑같은 모음이어야 한다.
create function manuscript.renumber(p_self_host text, p_epoch integer, p_actor text, p_parent bigint, p_order bigint[]) returns jsonb
language plpgsql as $$
declare v_now bigint[];
begin
  perform core.gate(p_self_host, p_epoch);
  perform pg_advisory_xact_lock(hashtext('core.links'));
  if not exists (select 1 from core.items where id = p_parent) then raise exception 'kb_reject:not_found'; end if;
  select coalesce(array_agg(k.id order by k.pos), '{}') into v_now from manuscript.kids(p_parent) k;
  if p_order is not null and (cardinality(p_order) <> cardinality(v_now) or not (p_order @> v_now and v_now @> p_order)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  perform manuscript.lay(p_self_host, p_epoch, p_actor, p_parent, coalesce(p_order, v_now));
  return manuscript.children(p_parent);
end $$;

-- 그릇 아래 새 글. 접수(core.capture)로 만들고 같은 트랜잭션에서 in 으로 잇는다. 프로젝트는 그릇을 따른다.
create function manuscript.add(
  p_self_host text, p_epoch integer, p_actor text, p_parent bigint, p_item jsonb,
  p_source_key text, p_said_by text, p_text text, p_before bigint
) returns jsonb
language plpgsql as $$
declare par core.items; v_cap jsonb; v_id bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into par from core.items where id = p_parent;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if par.kind not in ('note', 'project') then raise exception 'kb_reject:invalid_link'; end if;
  v_cap := core.capture(p_self_host, p_epoch, p_actor, p_source_key, p_said_by, p_text, jsonb_build_array(
             p_item || jsonb_build_object('kind', 'note', 'type', manuscript.note_frame(),
                                          'project_id', case when par.kind = 'project' then par.id else par.project_id end)), null);
  v_id := (v_cap -> 'items' -> 0 ->> 'id')::bigint;
  if not (v_cap ->> 'replayed')::boolean then
    perform manuscript.move(p_self_host, p_epoch, p_actor, v_id, p_parent, p_before);
  end if;
  return jsonb_build_object('item', core.item(v_id), 'replayed', v_cap -> 'replayed', 'document_id', v_cap -> 'document_id',
                            'parent', p_parent);
end $$;

-- 장면 하나와 봇 문맥. 앞뒤는 바인더 순서에서 같은 역할의 바로 앞뒤 글이다(장이 달라도 이어진다).
create function manuscript.scene(p_id bigint) returns jsonb
language plpgsql as $$
declare it core.items := manuscript.note(p_id); v_root bigint; v_rn bigint; v_prev jsonb; v_next jsonb;
begin
  with recursive up (id) as (select p_id union all select l.to_id from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select u.id into v_root from up u where not exists (select 1 from core.links l where l.from_id = u.id and l.kind = 'in');
  with ord as materialized (
    select t.id, row_number() over (order by t.path) as rn
      from manuscript.tree(v_root) t join core.items i on i.id = t.id
     where i.kind = 'note' and (t.counted or t.id = p_id) and i.props -> 'role' is not distinct from it.props -> 'role'),
  me as (select rn from ord where id = p_id)
  select (select jsonb_build_object('id', i.id, 'title', i.title, 'synopsis', i.props -> 'synopsis')
            from ord o join core.items i on i.id = o.id where o.rn = me.rn - 1),
         (select jsonb_build_object('id', i.id, 'title', i.title, 'synopsis', i.props -> 'synopsis')
            from ord o join core.items i on i.id = o.id where o.rn = me.rn + 1)
    into v_prev, v_next from me;
  return jsonb_build_object(
    'item', core.item(p_id),
    'count', manuscript.count(p_id),
    'parent', (select jsonb_build_object('id', p.id, 'kind', p.kind, 'title', p.title, 'pos', k.pos)
                 from core.links l join core.items p on p.id = l.to_id, manuscript.kids(l.to_id) k
                where l.from_id = p_id and l.kind = 'in' and k.id = p_id),
    'prev', v_prev, 'next', v_next,
    -- ponytail: 시트 본문을 통째로 싣는다. 시트가 길어 봇 문맥이 넘치면 여기서 쪽을 나눈다.
    'sheets', (select coalesce(jsonb_agg(jsonb_build_object('link', l.id, 'kind', l.kind, 'id', s.id, 'title', s.title,
                                                            'role', s.props -> 'role', 'body', s.body) order by l.kind, l.id), '[]')
                 from core.links l join core.items s on s.id = l.to_id where l.from_id = p_id and l.kind in ('cast', 'setting')),
    'bookmarks', (select coalesce(jsonb_agg(jsonb_build_object('link', l.id, 'id', b.id, 'kind', b.kind, 'title', b.title) order by l.id), '[]')
                    from core.links l join core.items b on b.id = l.to_id where l.from_id = p_id and l.kind = 'bookmark'),
    'snapshots', (select count(*) from manuscript.snapshots s where s.item_id = p_id),
    'open_proposals', (select coalesce(jsonb_agg(p.id order by p.id), '[]') from manuscript.proposals p
                        where p.item_id = p_id and p.status = 'open'));
end $$;

create function manuscript.snapshot_head(s manuscript.snapshots) returns jsonb
language sql stable as $$
  select to_jsonb(s) - 'body' || jsonb_build_object('words', manuscript.words(s.body), 'chars', manuscript.chars(s.body))
$$;

-- 지금 제목과 본문을 그대로 남긴다. 항목은 바뀌지 않는다.
create function manuscript.take(p_actor text, it core.items, p_label text, p_memo text) returns manuscript.snapshots
language sql as $$
  insert into manuscript.snapshots (item_id, actor, label, title, body, memo, item_version)
  values (it.id, p_actor, coalesce(p_label, ''), it.title, it.body, p_memo, it.version)
  returning *
$$;

create function manuscript.snap(p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_label text, p_memo text) returns jsonb
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  return manuscript.snapshot_head(manuscript.take(p_actor, manuscript.note(p_item, true), p_label, p_memo));
end $$;

create function manuscript.snapshot_list(p_item bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  perform manuscript.note(p_item);
  return (select coalesce(jsonb_agg(manuscript.snapshot_head(s) order by s.id desc), '[]') from manuscript.snapshots s where s.item_id = p_item);
end $$;

-- 적용 길은 이것 하나다. 지금 본문과 버전을 담은 스냅샷을 대지 못하면 아무것도 바꾸지 않는다.
create function manuscript.apply(
  p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_version integer, p_field text, p_text text, p_snapshot bigint
) returns jsonb
language plpgsql as $$
declare it core.items;
begin
  perform core.gate(p_self_host, p_epoch);
  it := manuscript.note(p_item, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if not exists (select 1 from manuscript.snapshots s
                  where s.id = p_snapshot and s.item_id = p_item and s.item_version = it.version and s.body = it.body) then
    raise exception 'kb_reject:snapshot_required';
  end if;
  return core.update_item(p_self_host, p_epoch, p_actor, p_item, p_version,
           case p_field when 'body' then jsonb_build_object('body', p_text)
                        when 'synopsis' then jsonb_build_object('props', it.props || jsonb_build_object('synopsis', p_text)) end,
           null, null, null);
end $$;

create function manuscript.proposal_head(p manuscript.proposals) returns jsonb
language sql stable as $$
  select to_jsonb(p) - array['before_text', 'proposed_text', 'applied_text']
         || jsonb_build_object('before_chars', length(p.before_text), 'proposed_chars', length(p.proposed_text),
                               'stale', (select i.version <> p.base_version from core.items i where i.id = p.item_id))
$$;

-- 제안을 만든다. 본문은 그대로다. 봇이 읽은 버전(p_version)이 지금과 다르면 받지 않는다.
create function manuscript.propose(
  p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_version integer, p_field text, p_text text, p_note text
) returns jsonb
language plpgsql as $$
declare it core.items; v_before text; p manuscript.proposals;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  it := manuscript.note(p_item, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  v_before := case p_field when 'body' then it.body when 'synopsis' then coalesce(it.props ->> 'synopsis', '') end;
  if v_before is null or p_text is null or p_text = v_before then raise exception 'kb_reject:invalid_change'; end if;
  insert into manuscript.proposals (item_id, field, base_version, before_text, proposed_text, note, actor)
  values (p_item, p_field, it.version, v_before, p_text, p_note, p_actor)
  returning * into p;
  return manuscript.proposal_head(p);
end $$;

create function manuscript.proposal(p_id bigint) returns jsonb
language plpgsql as $$
declare p manuscript.proposals;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into p from manuscript.proposals where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  return manuscript.proposal_head(p) || jsonb_build_object('before_text', p.before_text, 'proposed_text', p.proposed_text,
                                                           'applied_text', p.applied_text);
end $$;

create function manuscript.proposal_list(p_item bigint, p_status text) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  perform manuscript.note(p_item);
  return (select coalesce(jsonb_agg(manuscript.proposal_head(p) order by p.id desc), '[]') from manuscript.proposals p
           where p.item_id = p_item and (p_status is null or p.status = p_status));
end $$;

-- 수락. p_text 는 고른 조각만 넣은 글이다. 스냅샷을 먼저 남기고 같은 트랜잭션에서 넣는다. 어느 하나라도 안 되면 둘 다 없던 일이다.
create function manuscript.accept(p_self_host text, p_epoch integer, p_actor text, p_proposal bigint, p_text text) returns jsonb
language plpgsql as $$
declare p manuscript.proposals; it core.items; s manuscript.snapshots; v_out jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into p from manuscript.proposals where id = p_proposal for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if p.status <> 'open' then raise exception 'kb_reject:proposal_closed'; end if;
  it := manuscript.note(p.item_id, true);
  if it.version <> p.base_version then raise exception 'kb_reject:version_conflict'; end if;
  if p_text is null or p_text = p.before_text then raise exception 'kb_reject:invalid_change'; end if;
  s := manuscript.take(p_actor, it, format('제안 #%s(%s) 적용 전', p.id, p.actor), null);
  v_out := manuscript.apply(p_self_host, p_epoch, p_actor, p.item_id, p.base_version, p.field, p_text, s.id);
  update manuscript.proposals
     set status = 'accepted', decided_by = p_actor, decided_at = now(), applied_text = p_text, snapshot_id = s.id
   where id = p.id returning * into p;
  return v_out || jsonb_build_object('proposal', manuscript.proposal_head(p), 'snapshot', manuscript.snapshot_head(s));
end $$;

create function manuscript.reject(p_self_host text, p_epoch integer, p_actor text, p_proposal bigint, p_note text) returns jsonb
language plpgsql as $$
declare p manuscript.proposals;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  update manuscript.proposals set status = 'rejected', decided_by = p_actor, decided_at = now(), decision_note = p_note
   where id = p_proposal and status = 'open' returning * into p;
  if not found then
    raise exception 'kb_reject:%', case when exists (select 1 from manuscript.proposals where id = p_proposal)
                                        then 'proposal_closed' else 'not_found' end;
  end if;
  return manuscript.proposal_head(p);
end $$;

-- 스냅샷의 본문으로 되돌린다. 되돌리기 전의 지금 글을 먼저 스냅샷으로 남긴다. 본문이 이미 같으면 아무것도 하지 않는다.
create function manuscript.restore(p_self_host text, p_epoch integer, p_actor text, p_snapshot bigint, p_version integer) returns jsonb
language plpgsql as $$
declare old manuscript.snapshots; it core.items; s manuscript.snapshots;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into old from manuscript.snapshots where id = p_snapshot;
  if not found then raise exception 'kb_reject:not_found'; end if;
  it := manuscript.note(old.item_id, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if it.body = old.body then return jsonb_build_object('item', core.item(it.id), 'noop', true, 'snapshot', null); end if;
  s := manuscript.take(p_actor, it, format('스냅샷 #%s 되돌리기 전', old.id), null);
  return manuscript.apply(p_self_host, p_epoch, p_actor, it.id, p_version, 'body', old.body, s.id)
         || jsonb_build_object('snapshot', manuscript.snapshot_head(s));
end $$;
