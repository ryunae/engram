-- 063: 봇 맥락 묶음. 함수만 더한다. 표와 코어는 그대로다.
-- 봇이 일 하나(draft·polish·check·digest)에 읽을 글을 정해진 구역 순서와 글자 예산 안에서 한 번에 준다.
-- 구역 순서는 바뀌지 않는 것이 앞, 이번 글이 맨 뒤다: book → arcs → sheets → state → threads → recent → past → now.
-- state 와 threads 는 자리만 둔다(회차 기록과 복선이 생기면 채운다). past 는 API 가 찾기로 채운다(/ms/context).
-- 058 의 manuscript.scene 은 그대로다. 화면과 CLI 가 쓴다.

-- 구역의 글자 수. 제목과 글 칸을 다 센다.
create function manuscript.ctx_chars(p_items jsonb) returns integer
language sql immutable as $$
  select coalesce(sum(length(coalesce(x ->> 'title', '')) + length(coalesce(x ->> 'text', '')) + length(coalesce(x ->> 'tail', ''))
                      + length(coalesce(x ->> 'synopsis', '')) + length(coalesce(x ->> 'notes', ''))), 0)::integer
    from jsonb_array_elements(p_items) x
$$;

-- 일마다 받는 구역과 기본 예산(글자). 모르는 일이면 줄이 없다. 예산은 실제 원고로 재 보지 않은 추정값이다.
create function manuscript.ctx_job(p_job text) returns table (keys text[], budget integer)
language sql immutable as $$
  select j.keys, j.budget from (values
    ('draft', '{book,arcs,sheets,state,threads,recent,past,now}'::text[], 24000),
    ('polish', '{book,now}'::text[], 8000),
    ('check', '{book,sheets,state,threads,past,now}'::text[], 30000),
    ('digest', '{sheets,state,threads,now}'::text[], 12000)) j(job, keys, budget)
   where j.job = p_job
$$;

-- 맥락 묶음. 원고 글이 아니면 not_manuscript, 모르는 일이나 범위 밖 예산이면 invalid_change.
-- 예산을 넘으면 sheets 를 첫 문단으로, 그래도 넘으면 arcs 를 위 그릇의 줄거리 300자로, 그래도 넘으면 recent 의 본문 꼬리를 줄인다.
-- book 과 now 는 자르지 않는다. 그래서 chars 가 budget 보다 클 수 있다. 줄인 구역은 cut 이 참이다.
-- past 가 든 일은 예산의 1/4(많아야 3,000자)을 past 몫으로 남기고 줄인다.
create function manuscript.context(p_id bigint, p_job text, p_budget integer) returns jsonb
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

  -- 이 글에 이은 글. 같은 글을 두 가지로 이었으면 cast, setting, bookmark 순으로 하나만 싣는다. digest 는 제목만 받는다.
  if 'sheets' = any (v_keys) then
    select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'version', s.version, 'title', s.title, 'link', x.kind,
                                                 'text', case when p_job = 'digest' then '' else s.body end) order by x.ord, x.link), '[]')
      into v_sheets
      from (select distinct on (l.to_id) l.to_id, l.kind, l.id as link,
                   array_position(array['cast', 'setting', 'bookmark'], l.kind::text) as ord
              from core.links l where l.from_id = p_id and l.kind in ('cast', 'setting', 'bookmark')
             order by l.to_id, array_position(array['cast', 'setting', 'bookmark'], l.kind::text), l.id) x
      join core.items s on s.id = x.to_id;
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
