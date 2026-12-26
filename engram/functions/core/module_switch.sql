CREATE OR REPLACE FUNCTION core.module_switch(p_module text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 연결(모듈의 door) 스위치의 지금 상태. {on, at, actor}: 마지막으로 바꾼 줄(core.module_switches).
  -- 줄이 없으면 한 번도 연 적이 없는 것이라 닫힘이다({on: false, at: null, actor: null}).
  -- last_open: 마지막으로 열었던 때(닫혀 있어도).
  select jsonb_build_object(
    'on', coalesce(s.turned_on, false),
    'at', s.changed_at,
    'actor', s.actor,
    'last_open', (select max(o.changed_at) from core.module_switches o where o.module = p_module and o.turned_on))
    from (select null) z
    left join lateral (select x.turned_on, x.changed_at, x.actor from core.module_switches x
                        where x.module = p_module order by x.id desc limit 1) s on true
$function$;
