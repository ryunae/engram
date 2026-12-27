-- 별을 합쳐 넣은 곳(2026-12-27). p_id 를 다른 별에 합쳤으면(core.star_merges, 그 묶음을 되돌리지 않았음) 그 별, 그 별도 또 합쳤으면
-- 끝까지 따라간 별이다(여덟 번까지). 합치지 않았으면 없다. 122 앞의 DB 에 함수 파일만 깔아도 되게 표가 없으면 없다로 답한다.
CREATE OR REPLACE FUNCTION core.star_merged_into(p_id bigint)
 RETURNS bigint
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v bigint := p_id; nx bigint; n integer := 0;
begin
  if p_id is null or to_regclass('core.star_merges') is null then return null; end if;
  loop
    nx := null;
    select m.to_id into nx from core.star_merges m join core.change_sets s on s.id = m.set_id and s.reverted_at is null
     where m.from_id = v order by m.set_id desc limit 1;
    exit when nx is null or nx = p_id or n >= 8;
    v := nx;
    n := n + 1;
  end loop;
  return case when v = p_id then null else v end;
end $function$;
