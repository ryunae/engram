CREATE OR REPLACE FUNCTION agent.spend_month(p_modules text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare since timestamptz;
begin
  -- 이달(core.tz 의 달) API 키로 돈 것의 어림 비용 합계. 러너가 한도를 셀 때와 화면이 같은 값을 본다
  perform set_config('TimeZone', core.tz(), true);
  since := date_trunc('month', now());
  return jsonb_build_object(
    'month', to_char(since, 'YYYY-MM'),
    'seats', (select coalesce(jsonb_agg(jsonb_build_object(
                 'module', m.module,
                 'usd', coalesce((select sum(r.cost_usd) from agent.runs r where r.module = m.module and r.auth = 'api' and r.at >= since), 0),
                 'runs', (select count(*) from agent.runs r where r.module = m.module and r.auth = 'api' and r.at >= since))
               order by m.n), '[]')
                from unnest(p_modules) with ordinality as m(module, n)));
end $function$;
