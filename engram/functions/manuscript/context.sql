CREATE OR REPLACE FUNCTION manuscript.context(p_id bigint, p_job text, p_budget integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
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
                        lateral (select case u.k when 'book' then '작품 고정부' when 'arcs' then '아크 요약' when 'sheets' then '인물, 장소, 설정'
                                                 when 'state' then '지금 시점 상태' when 'threads' then '열린 복선' when 'recent' then '직전 글'
                                                 when 'past' then '관련 과거 대목' when 'now' then '이번 글' end as title,
                                        case u.k when 'book' then v_book when 'arcs' then v_arcs when 'sheets' then v_sheets
                                                 when 'recent' then v_recent when 'now' then v_now else '[]'::jsonb end as items) s));
end $function$;
