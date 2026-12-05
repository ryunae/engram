-- 071: 원고 본문에서 정확히 찾기와 찾아 바꾸기. 함수만 더한다. 표와 있던 데이터는 그대로다.
-- 순위 검색(/ms/find)은 후보를 200건에서 자르고 비슷한 글도 섞어 바꾸기의 바탕이 못 된다. 여기는 나무를 다 훑어 글자가 그대로 나온 곳만 센다.
-- 찾는 글은 원고(또는 자료집) 나무에서 휴지통에 들지 않은 원고 글(틀 「원고 글」)이다. 시트도 든다(인물 이름을 바꾸면 시트도 같이 바뀌어야 한다).
-- 찾는 곳은 본문뿐이다. 제목과 줄거리는 찾지도 바꾸지도 않는다. 정규식은 받지 않는다(찾을 말은 글자 그대로다).
-- 본문에 like 를 걸지 않는다(pgroonga 색인이 끼어든다). 값에 정규식 함수를 쓰고, 찾을 말은 '***=' 로 글자 그대로 읽힌다.

-- 찾을 말: 1자부터 100자, 줄바꿈 없이, 빈칸만은 안 된다. 앞뒤 빈칸은 뜻이 있을 수 있어 자르지 않는다.
create function manuscript.find_ok(p_find text) returns void
language plpgsql immutable as $$
begin
  if p_find is null or char_length(p_find) not between 1 and 100 or btrim(p_find, E' \t') = '' or p_find ~ '[\n\r]' then
    raise exception 'kb_reject:invalid_change';
  end if;
end $$;

-- 휴지통에 들지 않은 원고 글. 취소한 글과 그 아래는 뺀다. path 는 차례 순서다(manuscript.tree 와 같다).
-- p_root 가 원고·자료집이 아니면 not_manuscript, 없으면 not_found.
create function manuscript.live_notes(p_root bigint) returns table (id bigint, path numeric[])
language plpgsql stable as $$
declare root core.items;
begin
  select * into root from core.items i where i.id = p_root;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if root.kind <> 'project' or (root.type is distinct from '원고' and root.type is distinct from manuscript.shelf_frame()) then
    raise exception 'kb_reject:not_manuscript';
  end if;
  return query
    with recursive t (id, path) as (
      select p_root, '{}'::numeric[]
      union all
      select l.from_id, t.path || coalesce(manuscript.n_of(l.props), 'infinity') || l.id::numeric
        from t join core.links l on l.to_id = t.id and l.kind = 'in'
               left join core.state_at('infinity') s on s.id = l.from_id
       where coalesce(s.status, '') <> 'cancelled')
    select t.id, t.path from t join core.items i on i.id = t.id
     where t.id <> p_root and i.kind = 'note' and i.type is not distinct from manuscript.note_frame();
end $$;

-- 정확히 찾기(읽기만). p_case 가 참이면 대소문자를 가린다.
-- 결과 {"find", "case", "items": [{"id", "title", "version", "hits", "chars", "big", "spots": [{"before", "hit", "after"}]}], "notes", "hits"}.
-- items 는 차례 순서이고 본문에 그 말이 한 번이라도 나온 글 전부다(자르지 않는다). spots 는 앞의 세 곳이고 앞뒤 20자를 같이 싣는다.
-- big 은 본문이 4만 자를 넘는 글이다. 이런 글은 바꾸기가 건너뛴다(화면에서 고칠 수 있는 길이를 넘는다).
create function manuscript.find_exact(p_root bigint, p_find text, p_case boolean) returns jsonb
language plpgsql stable as $$
declare v_re text; v_flags text; v_len integer; v_items jsonb; v_notes integer; v_hits bigint;
begin
  perform manuscript.find_ok(p_find);
  v_re := '***=' || p_find;
  v_flags := case when coalesce(p_case, false) then 'c' else 'i' end;
  v_len := char_length(p_find);
  with h as (
    select n.id, n.path, i.title, i.version, i.body, char_length(i.body) as chars, regexp_count(i.body, v_re, 1, v_flags) as hits
      from manuscript.live_notes(p_root) n join core.items i on i.id = n.id
     where i.body <> '')
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', h.id, 'title', h.title, 'version', h.version, 'hits', h.hits, 'chars', h.chars, 'big', h.chars > 40000,
           'spots', (select jsonb_agg(jsonb_build_object(
                              'before', substr(h.body, greatest(p.pos - 20, 1), least(20, p.pos - 1)),
                              'hit', substr(h.body, p.pos, v_len),
                              'after', substr(h.body, p.pos + v_len, 20)) order by p.k)
                       from (select k, regexp_instr(h.body, v_re, 1, k, 0, v_flags) as pos from generate_series(1, least(h.hits, 3)) k) p))
           order by h.path), '[]'),
         count(*), coalesce(sum(h.hits), 0)
    into v_items, v_notes, v_hits
    from h where h.hits > 0;
  return jsonb_build_object('find', p_find, 'case', coalesce(p_case, false), 'items', v_items, 'notes', v_notes, 'hits', v_hits);
end $$;

-- 찾아 바꾸기. p_rows 는 [[글 id, 화면이 본 버전], ...] 이다. 글마다 스냅샷("바꾸기 전 · 가 → 나")을 먼저 남기고 본문의 그 말을 모두 바꾼다.
-- 건너뛰는 글(skipped 의 reason): 나무에 없거나 휴지통에 든 글 gone, 그 사이 버전이 바뀐 글 changed, 본문이나 바꾼 본문이 4만 자를 넘는 글 big,
-- 그 말이 없거나 바꿔도 같은 글 none. 건너뛴 글은 그대로 두고 나머지는 바꾼다.
-- 결과 {"find", "with", "done": [{"id", "title", "hits", "snapshot", "version"}], "skipped": [{"id", "title", "reason"}], "hits"}.
-- done 의 snapshot 과 version(바꾼 뒤 버전)은 되돌리기(manuscript.replace_undo)에 그대로 넘긴다.
-- 바꿀 말은 100자까지이고 비어도 된다(그 말을 지운다). 찾을 말과 같으면 invalid_change. 한 번에 500개 글까지다.
create function manuscript.replace_exact(
  p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_find text, p_with text, p_case boolean, p_rows jsonb
) returns jsonb
language plpgsql as $$
declare
  v_re text; v_flags text; v_with text := coalesce(p_with, ''); v_live bigint[]; v_label text;
  r record; it core.items; s manuscript.snapshots; v_new text; v_n integer; v_out jsonb;
  v_done jsonb := '[]'; v_skip jsonb := '[]'; v_hits bigint := 0; v_why text;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  perform manuscript.find_ok(p_find);
  if char_length(v_with) > 100 or v_with ~ '[\n\r]' or v_with = p_find then raise exception 'kb_reject:invalid_change'; end if;
  if jsonb_typeof(p_rows) is distinct from 'array' or jsonb_array_length(p_rows) not between 1 and 500 then
    raise exception 'kb_reject:invalid_change';
  end if;
  select coalesce(array_agg(n.id), '{}') into v_live from manuscript.live_notes(p_root) n;
  v_re := '***=' || p_find;
  v_flags := case when coalesce(p_case, false) then 'c' else 'i' end;
  v_label := left(format('바꾸기 전 · %s → %s', p_find, v_with), 200);
  -- 잠그는 차례를 id 순으로 맞춘다
  for r in select distinct (x ->> 0)::bigint as id, (x ->> 1)::integer as version from jsonb_array_elements(p_rows) x order by 1 loop
    v_why := null;
    select * into it from core.items i where i.id = r.id for update;
    if not found or not (r.id = any (v_live)) then
      v_why := 'gone';
    elsif it.version <> r.version then
      v_why := 'changed';
    elsif char_length(it.body) > 40000 then
      v_why := 'big';
    else
      v_n := regexp_count(it.body, v_re, 1, v_flags);
      v_new := regexp_replace(it.body, v_re, replace(v_with, '\', '\\'), 'g' || v_flags);
      if v_n = 0 or v_new = it.body then v_why := 'none';
      elsif char_length(v_new) > 40000 then v_why := 'big';
      end if;
    end if;
    if v_why is not null then
      v_skip := v_skip || jsonb_build_object('id', r.id, 'title', coalesce(it.title, ''), 'reason', v_why);
      continue;
    end if;
    s := manuscript.take(p_actor, it, v_label, null);
    v_out := manuscript.apply(p_self_host, p_epoch, p_actor, it.id, it.version, 'body', v_new, s.id);
    v_done := v_done || jsonb_build_object('id', it.id, 'title', it.title, 'hits', v_n, 'snapshot', s.id,
                                            'version', (v_out -> 'item' ->> 'version')::integer);
    v_hits := v_hits + v_n;
  end loop;
  return jsonb_build_object('find', p_find, 'with', v_with, 'done', v_done, 'skipped', v_skip, 'hits', v_hits);
end $$;

-- 방금 바꾼 것 되돌리기. p_rows 는 [[스냅샷 id, 바꾼 뒤 버전], ...] 으로 replace_exact 의 done 에서 온다.
-- 글마다 그 스냅샷으로 되돌린다(manuscript.restore 와 같다. 되돌리기 전 글도 스냅샷으로 남는다).
-- 그 사이 다시 고친 글(버전이 다른 글)은 되돌리지 않고 skipped 에 changed 로 싣는다. 스냅샷이 없거나 이 나무의 글이 아니면 gone 이다.
-- 결과 {"done": [{"id", "title"}], "skipped": [{"id", "title", "reason"}]}.
create function manuscript.replace_undo(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_rows jsonb) returns jsonb
language plpgsql as $$
declare
  v_live bigint[]; r record; old manuscript.snapshots; it core.items; v_done jsonb := '[]'; v_skip jsonb := '[]';
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if jsonb_typeof(p_rows) is distinct from 'array' or jsonb_array_length(p_rows) not between 1 and 500 then
    raise exception 'kb_reject:invalid_change';
  end if;
  select coalesce(array_agg(n.id), '{}') into v_live from manuscript.live_notes(p_root) n;
  for r in select distinct (x ->> 0)::bigint as snapshot, (x ->> 1)::integer as version from jsonb_array_elements(p_rows) x order by 1 loop
    select * into old from manuscript.snapshots where id = r.snapshot;
    if not found or not (old.item_id = any (v_live)) then
      v_skip := v_skip || jsonb_build_object('id', old.item_id, 'title', coalesce(old.title, ''), 'reason', 'gone');
      continue;
    end if;
    select * into it from core.items i where i.id = old.item_id for update;
    if it.version <> r.version then
      v_skip := v_skip || jsonb_build_object('id', it.id, 'title', it.title, 'reason', 'changed');
      continue;
    end if;
    perform manuscript.restore(p_self_host, p_epoch, p_actor, old.id, it.version);
    v_done := v_done || jsonb_build_object('id', it.id, 'title', it.title);
  end loop;
  return jsonb_build_object('done', v_done, 'skipped', v_skip);
end $$;
