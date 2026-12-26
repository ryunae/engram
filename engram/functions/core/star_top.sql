-- 나눌 수 있는 별인가: 살아 있는(계획중·진행중) 영역이고 위에 영역이 없다(맨 위 별). 영역은 두 단계라 아래 별은 더 나누지 않는다.
CREATE OR REPLACE FUNCTION core.star_top(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  select exists (
    select 1 from core.items a join core.state_at('infinity') t on t.id = a.id
     where a.id = p_id and a.kind = 'project' and a.subkind = 'area'
       and core.stage_of(a.type, t.status) in ('계획중', '진행중')
       and not exists (select 1 from core.links l join core.items b on b.id = l.to_id and b.subkind = 'area'
                        where l.from_id = a.id and l.kind = 'parent'))
$function$;
