CREATE OR REPLACE FUNCTION core.proposal_decide(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_decision text, p_version integer, p_change jsonb, p_note text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  p core.proposals; it core.items; v_status text; v_change jsonb; v_changes jsonb; v_out jsonb; v_tags text[];
  v_add text[]; v_remove text[]; v_find text; v_replace text; v_hits integer; v_key text; v_today date;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if p_decision not in ('accept', 'reject', 'later') then raise exception 'kb_reject:invalid_change'; end if;
  if p_note is not null and char_length(p_note) > 500 then raise exception 'kb_reject:invalid_change'; end if;
  select * into p from core.proposals where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if p.status <> 'open' then raise exception 'kb_reject:proposal_closed'; end if;
  select * into it from core.items where id = p.item_id;
  select s.status into v_status from core.state_at('infinity') s where s.id = p.item_id;
  -- 항목을 그만뒀거나 기억을 옛 화면에서 이미 받아들였으면 이 제안은 끝난 것이다
  if v_status = 'cancelled' or (p.kind = 'memory' and not ('확인필요' = any(it.tags))) then
    raise exception 'kb_reject:proposal_stale';
  end if;

  if p_decision = 'later' then
    -- 다음 날 아침 8시까지 목록에서 뺀다(하루 경계는 core.tz())
    v_today := (now() at time zone core.tz())::date;
    update core.proposals set later_until = ((v_today + 1) + time '08:00') at time zone core.tz() where id = p.id returning * into p;
    return core.proposal_head(to_jsonb(p));
  end if;

  if p_decision = 'reject' then
    -- 기억 제안을 그대로 두면 그 기억은 그만둠(휴지통)이다. 다른 제안은 항목을 건드리지 않는다
    if p.kind = 'memory' then
      v_out := core.update_item(p_self_host, p_epoch, p_actor, p.item_id, coalesce(p_version, it.version),
                                '{"status": "cancelled"}'::jsonb, null, null, null, 'user');
    end if;
    update core.proposals set status = 'rejected', decided_by = p_actor, decided_at = now(), decision_note = nullif(btrim(p_note), '')
     where id = p.id returning * into p;
    return core.proposal_head(to_jsonb(p)) || case when v_out is null then '{}'::jsonb else jsonb_build_object('item', v_out -> 'item') end;
  end if;

  -- 받아들이기: 사람이 본 판(p_version)에 바꿀 것을 얹는다. 「고쳐서」는 p_change 가 제안의 값을 바꾼다
  if p_version is null then raise exception 'kb_reject:invalid_change 판(version)이 없어요'; end if;
  if p_change is not null and jsonb_typeof(p_change) <> 'object' then raise exception 'kb_reject:invalid_change'; end if;
  -- 고칠 수 있는 칸은 종류마다 정해져 있다
  if exists (select 1 from jsonb_object_keys(coalesce(p_change, '{}')) k
              where k <> all (case p.kind when 'memory' then array['title', 'body'] when 'tags' then array['add', 'remove']
                                          when 'text' then array['replace'] else array['title', 'day', 'starts_at', 'props'] end)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_change := p.change || coalesce(p_change, '{}');
  if p.kind = 'memory' then
    v_changes := jsonb_build_object('tags', to_jsonb(array_remove(it.tags, '확인필요'))) || coalesce(p_change, '{}');
  elsif p.kind = 'tags' then
    select coalesce(array_agg(e.v #>> '{}'), '{}') into v_add from jsonb_array_elements(coalesce(v_change -> 'add', '[]')) as e(v) where jsonb_typeof(e.v) = 'string';
    select coalesce(array_agg(e.v #>> '{}'), '{}') into v_remove from jsonb_array_elements(coalesce(v_change -> 'remove', '[]')) as e(v) where jsonb_typeof(e.v) = 'string';
    if exists (select 1 from unnest(v_add) t where btrim(t) = '' or char_length(t) > 50) then raise exception 'kb_reject:invalid_change'; end if;
    -- 지금 태그 차례를 지키고 뒤에 더한다
    select coalesce(array_agg(t order by n), '{}') into v_tags
      from (select t, n from unnest(coalesce(it.tags, '{}')) with ordinality u(t, n) where not (t = any(v_remove))
            union all
            select t, 100000 + n from unnest(v_add) with ordinality a(t, n) where not (t = any(coalesce(it.tags, '{}')))) x;
    v_changes := jsonb_build_object('tags', to_jsonb(v_tags));
  elsif p.kind = 'text' then
    v_find := p.change ->> 'find'; v_replace := v_change ->> 'replace';
    if v_replace is null or char_length(v_replace) > 8000 then raise exception 'kb_reject:invalid_change'; end if;
    v_hits := (char_length(coalesce(it.body, '')) - char_length(replace(coalesce(it.body, ''), v_find, ''))) / char_length(v_find);
    if v_hits <> 1 then raise exception 'kb_reject:text_moved'; end if;
    v_changes := jsonb_build_object('body', replace(it.body, v_find, v_replace));
  else
    for v_key in select jsonb_object_keys(v_change) loop
      if v_key not in ('title', 'day', 'starts_at', 'props') then raise exception 'kb_reject:invalid_change'; end if;
    end loop;
    v_changes := v_change;
    -- 틀 칸은 바꿀 칸만 온다. 나머지 칸은 지금 값을 지키고, 값이 null 인 칸은 뺀다(update_item 은 칸 전체를 바꾼다)
    if v_change ? 'props' then
      v_changes := v_changes || jsonb_build_object('props',
        (coalesce(it.props, '{}') - array(select e.k from jsonb_each(v_change -> 'props') e(k, v) where e.v = 'null'::jsonb))
        || (select coalesce(jsonb_object_agg(e.k, e.v), '{}') from jsonb_each(v_change -> 'props') e(k, v) where e.v <> 'null'::jsonb));
    end if;
  end if;
  v_out := core.update_item(p_self_host, p_epoch, p_actor, p.item_id, p_version, v_changes, null, null, null, 'user');
  update core.proposals set status = 'accepted', decided_by = p_actor, decided_at = now(), applied = v_changes,
         decision_note = nullif(btrim(p_note), '')
   where id = p.id returning * into p;
  return core.proposal_head(to_jsonb(p)) || jsonb_build_object('item', v_out -> 'item');
end $function$;
