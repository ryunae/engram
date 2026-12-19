CREATE OR REPLACE FUNCTION core.repeat_next(p_self_host text, p_epoch integer, p_actor text, p_item jsonb, p_occ timestamp with time zone, p_occurred_at text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_id bigint := (p_item ->> 'id')::bigint;
  v_rule jsonb := p_item -> 'repeat';
  -- 회차 수는 남은 횟수다(이 할 일도 센다). 날짜는 횟수 없이 계산하고, 다음 회차에는 하나 줄여 넘긴다
  v_left integer := (v_rule ->> 'count')::integer - 1;
  v_key text := 'repeat:' || v_id;
  v_n integer := coalesce((v_rule ->> 'interval')::integer, 1);
  v_done date := (p_occ at time zone core.tz())::date;
  -- 날짜 없는 할 일은 끝낸 날이 기준이다
  v_first date := coalesce((p_item ->> 'day')::date, v_done);
  -- 늦게 끝냈으면 지나간 회차는 건너뛴다. 다음 회차는 그 할 일의 날짜와 끝낸 날 둘 다보다 뒤다
  v_from date := greatest(v_first, v_done) + 1;
  -- ponytail: 실행마다 달라지는 작업 칸만 뺀다. 자기 틀에 같은 이름의 칸을 둔 할 일이 생기면 틀의 칸 목록으로 가른다
  v_props jsonb := coalesce(p_item -> 'props', '{}') - array['pr', 'evidence', 'branch', 'blocked_on', 'kind'];
  v_day date; v_got jsonb; v_new bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  -- 출처 키는 이름표마다 따로라, 누가 끝내든 한 번만 만들도록 이름표 없이 본다. 할 일 줄은 update_item 이 잠가 뒀다
  if exists (select 1 from core.documents d where d.source_key = v_key) or v_left < 1 then return null; end if;
  v_rule := v_rule - 'count';
  -- 그 날이 없는 달·해는 건너뛰므로(31일, 2월 29일) 매달·매년은 넉넉히 뒤까지 본다
  select min(d) into v_day
    from core.event_starts(v_first, v_rule, v_from,
           (v_from + case v_rule ->> 'every' when 'day' then make_interval(days => v_n)
                                              when 'week' then make_interval(days => 7 * v_n + 6)
                                              when 'month' then make_interval(months => 48 * v_n)
                                              else make_interval(years => 8 * v_n) end)::date) d;
  -- 끝 날짜(until)를 넘겼으면 반복이 끝났다(횟수를 다 채운 것은 위에서 끝났다)
  if v_day is null then return null; end if;
  v_got := core.capture(p_self_host, p_epoch, p_actor, v_key, 'bot', p_item ->> 'title',
    jsonb_build_array(jsonb_build_object('kind', 'task', 'type', p_item -> 'type', 'title', p_item -> 'title', 'body', p_item -> 'body',
        'tags', p_item -> 'tags', 'project_id', p_item -> 'project_id', 'day', v_day,
        'repeat', v_rule || case when v_left is null then '{}' else jsonb_build_object('count', v_left) end)
      || case when v_props = '{}' then '{}' else jsonb_build_object('props', v_props) end),
    p_occurred_at);
  v_new := (v_got #>> '{items,0,id}')::bigint;
  perform core.add_link(p_self_host, p_epoch, p_actor, v_new, l.to_id, l.kind, '{}', p_occurred_at)
     from core.links l where l.from_id = v_id and l.kind in ('area', 'with');
  return jsonb_build_object('id', v_new, 'day', v_day, 'document_id', v_got -> 'document_id');
end $function$;
