CREATE OR REPLACE FUNCTION core.propose(p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_kind text, p_change jsonb, p_why text, p_source_key text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  p core.proposals; it record; v_change jsonb := coalesce(p_change, '{}'); v_add text[]; v_remove text[];
  v_find text; v_replace text; v_hits integer; v_key text;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  -- 같은 열쇠로 다시 보내면 처음 것을 돌려준다. 내용이 다르면 거절한다
  if p_source_key is not null then
    select * into p from core.proposals where source_key = p_source_key;
    if found then
      if p.item_id <> p_item or p.kind <> p_kind or p.change <> v_change or p.actor <> p_actor
         or p.why is distinct from nullif(btrim(p_why), '') then
        raise exception 'kb_reject:source_key_reused';
      end if;
      return core.proposal_head(to_jsonb(p)) || jsonb_build_object('replayed', true);
    end if;
  end if;
  select s.id, s.kind, s.status, s.version, s.body, s.tags into it from core.state_at('infinity') s where s.id = p_item;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if it.status = 'cancelled' then raise exception 'kb_reject:item_closed'; end if;
  if jsonb_typeof(v_change) <> 'object' then raise exception 'kb_reject:invalid_change'; end if;
  if p_why is not null and (btrim(p_why) = '' or char_length(p_why) > 500) then
    raise exception 'kb_reject:invalid_change 까닭은 500자까지예요';
  end if;
  -- 기억 제안은 기억을 남길 때(접수) 생긴다. 직접 만들지 않는다
  if p_kind = 'tags' then
    if exists (select 1 from jsonb_object_keys(v_change) k where k not in ('add', 'remove')) then raise exception 'kb_reject:invalid_change'; end if;
    if (v_change ? 'add' and jsonb_typeof(v_change -> 'add') <> 'array') or (v_change ? 'remove' and jsonb_typeof(v_change -> 'remove') <> 'array') then
      raise exception 'kb_reject:invalid_change';
    end if;
    select coalesce(array_agg(e.v #>> '{}'), '{}') into v_add from jsonb_array_elements(coalesce(v_change -> 'add', '[]')) as e(v)
     where jsonb_typeof(e.v) = 'string';
    select coalesce(array_agg(e.v #>> '{}'), '{}') into v_remove from jsonb_array_elements(coalesce(v_change -> 'remove', '[]')) as e(v)
     where jsonb_typeof(e.v) = 'string';
    if cardinality(v_add) <> jsonb_array_length(coalesce(v_change -> 'add', '[]')) or cardinality(v_remove) <> jsonb_array_length(coalesce(v_change -> 'remove', '[]'))
       or cardinality(v_add) + cardinality(v_remove) = 0 or cardinality(v_add) > 20 or cardinality(v_remove) > 20
       or exists (select 1 from unnest(v_add || v_remove) t where btrim(t) = '' or t <> btrim(t) or char_length(t) > 50 or t = '확인필요')
       or v_add && v_remove then
      raise exception 'kb_reject:invalid_change';
    end if;
    -- 이미 그런 태그면 바꿀 것이 없다
    if v_add <@ coalesce(it.tags, '{}') and not (v_remove && coalesce(it.tags, '{}')) then raise exception 'kb_reject:invalid_change 이미 그 태그예요'; end if;
  elsif p_kind = 'text' then
    if exists (select 1 from jsonb_object_keys(v_change) k where k not in ('find', 'replace'))
       or jsonb_typeof(v_change -> 'find') is distinct from 'string' or jsonb_typeof(v_change -> 'replace') is distinct from 'string' then
      raise exception 'kb_reject:invalid_change';
    end if;
    v_find := v_change ->> 'find'; v_replace := v_change ->> 'replace';
    if v_find = '' or char_length(v_find) > 2000 or char_length(v_replace) > 8000 or v_find = v_replace then raise exception 'kb_reject:invalid_change'; end if;
    v_hits := (char_length(coalesce(it.body, '')) - char_length(replace(coalesce(it.body, ''), v_find, ''))) / char_length(v_find);
    if v_hits = 0 then raise exception 'kb_reject:text_not_found'; end if;
    if v_hits > 1 then raise exception 'kb_reject:text_ambiguous'; end if;
  elsif p_kind = 'change' then
    if v_change = '{}' then raise exception 'kb_reject:invalid_change'; end if;
    for v_key in select jsonb_object_keys(v_change) loop
      if v_key not in ('title', 'day', 'starts_at', 'props') then raise exception 'kb_reject:invalid_change %는 바꿀 수 없어요', v_key; end if;
    end loop;
    if v_change ? 'props' and jsonb_typeof(v_change -> 'props') <> 'object' then raise exception 'kb_reject:invalid_change'; end if;
    if v_change ? 'title' and (jsonb_typeof(v_change -> 'title') <> 'string' or btrim(v_change ->> 'title') = '') then raise exception 'kb_reject:invalid_change'; end if;
  elsif p_kind = 'split' then
    -- 별 나누기 제안(119, 2026-12-26 사용자 결정: 봇은 제안만 한다). 맨 위 별의 아래 별 밖 노트가 기준을 넘었을 때만, 별마다 하나
    if not core.star_pick_ok(v_change) or jsonb_typeof(v_change -> 'name') is distinct from 'string' then
      raise exception 'kb_reject:invalid_change';
    end if;
    perform pg_advisory_xact_lock(hashtextextended('core.star_split:' || p_item, 0));
    if not core.star_top(p_item) then raise exception 'kb_reject:not_top_star'; end if;
    if not core.star_name_ok(v_change ->> 'name') then raise exception 'kb_reject:bad_star_name'; end if;
    if not exists (select 1 from core.star_pick(p_item, v_change)) then raise exception 'kb_reject:nothing_to_split'; end if;
    if not (core.star_split_state(p_item) ->> 'due')::boolean then raise exception 'kb_reject:split_not_due'; end if;
    if exists (select 1 from core.proposals where item_id = p_item and kind = 'split' and status = 'open') then
      raise exception 'kb_reject:split_open';
    end if;
  else
    raise exception 'kb_reject:invalid_change kind 는 tags, text, change, split';
  end if;
  -- 한 이름표가 쥘 수 있는 열린 제안 수
  if (select count(*) from core.proposals where actor = p_actor and status = 'open') >= 200 then
    raise exception 'kb_reject:too_many_proposals';
  end if;
  insert into core.proposals (item_id, kind, change, why, base_version, actor, source_key)
  values (p_item, p_kind, v_change, nullif(btrim(p_why), ''), it.version, p_actor, p_source_key)
  returning * into p;
  return core.proposal_head(to_jsonb(p)) || jsonb_build_object('replayed', false);
end $function$;
