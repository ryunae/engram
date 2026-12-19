-- 틀의 본문 틀에서 자리 표시를 바꾼 글. 본문 틀이 없으면 ''.
-- {{date}} 는 항목의 날(YYYY-MM-DD), {{weekday}} 는 그날의 요일 한 글자(월), {{time}} 은 만든 시각(HH:MM), {{title}} 은 제목이다.
-- 제목을 맨 뒤에 바꾼다. 제목에 든 {{date}} 같은 글자는 그대로 남는다.
CREATE OR REPLACE FUNCTION core.type_body(p_type text, p_title text, p_day date, p_occ timestamp with time zone)
 RETURNS text
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce((
    select replace(replace(replace(replace(t.body,
             '{{date}}', to_char(p_day, 'YYYY-MM-DD')),
             '{{weekday}}', (array['일', '월', '화', '수', '목', '금', '토'])[extract(dow from p_day)::int + 1]),
             '{{time}}', to_char(p_occ at time zone core.tz(), 'HH24:MI')),
             '{{title}}', coalesce(p_title, ''))
      from core.types t where t.name = p_type), '')
$function$;
