CREATE OR REPLACE FUNCTION core.recent_push(p_self_host text, p_epoch integer, p_actor text, p_id bigint)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  -- 최근 연 항목(2026-12-20, 노트 1-8). core.prefs 의 recent 에 번호만 새것부터 30개 둔다. 제목은 두지 않고 읽을 때 붙인다
  -- (core.recent_list. 완전 삭제한 항목의 제목이 설정에 남지 않는다). 기기마다 따로 두던 것을 맥과 폰이 같이 본다.
  -- 맨 앞이 이미 그 번호면 쓰지 않는다(같은 화면으로 돌아올 때마다 줄을 다시 쓰지 않게). 없는 번호는 버린다.
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_id) then
    return;
  end if;
  insert into core.prefs as p (name, value) values ('recent', jsonb_build_array(p_id))
  on conflict (name) do update set updated_at = now(), value = (
    select jsonb_agg(x.v order by x.o)
      from (select to_jsonb(p_id) as v, 0 as o
            union all
            (select e.v, e.o
               from jsonb_array_elements(case when jsonb_typeof(p.value) = 'array' then p.value else '[]' end) with ordinality e(v, o)
              where e.v <> to_jsonb(p_id) order by e.o limit 29)) x)
  where p.value -> 0 is distinct from to_jsonb(p_id);
end $function$;
