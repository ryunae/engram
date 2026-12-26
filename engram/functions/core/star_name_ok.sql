-- 새 별 이름(2026-12-26). 앞뒤 빈칸을 뗀 1~100자이고 키보드로 치는 글자(한글, ASCII 글자)만 쓴다: 가운뎃점 같은 기호는 안 된다
-- (사용자 결정 12/26 「별 이름에 가운뎃점 금지」, 화면 글자 규칙). 주소를 가르는 / 와 별 밖 판 자리인 _ 시작도 안 된다.
CREATE OR REPLACE FUNCTION core.star_name_ok(p_name text)
 RETURNS boolean
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select p_name is not null and p_name = btrim(p_name) and char_length(p_name) between 1 and 100
     and p_name ~ '^[ -~가-힣ㄱ-ㅎㅏ-ㅣ]+$' and strpos(p_name, '/') = 0 and left(p_name, 1) <> '_'
$function$;
