-- 틀 하나를 쓰는 항목들(화면의 틀 표 보기). 틀의 칸 정의와, 버리지 않은 항목의 제목·상태·판 번호·칸 값을 준다.
-- 안에서만 쓰는 작업판 틀(core.work_frame())은 GET /types 처럼 없는 틀로 친다.
-- cover 는 본문이 그림 한 장뿐인 문단으로 시작할 때(「# 제목」 줄 바로 아래도) 그 그림 번호다(노트 화면의 커버 mdhtml cover_first 와 같은 규칙, 카드 보기가 쓴다).
-- 그림 뒤에 글이 같은 줄이나 바로 아랫줄로 이어지면 커버가 아니다. 본문은 내줄 줄(limit 뒤)에서만 읽는다(긴 본문을 틀의 모든 항목에서 풀지 않게).
-- type.view 는 그 틀의 기본 보기다(core.set_type_view, 정한 적 없으면 {}).
-- 최근 것부터 p_limit(1~1000)개. total 은 버리지 않은 항목 전부의 수다. 없는 틀이면 type 이 null 이다.
CREATE OR REPLACE FUNCTION core.type_items(p_type text, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  with live as materialized (
    select a.id, a.kind, a.title, a.status, a.version, a.day, a.occurred_at, i.props
      from core.items i join core.state_at('infinity') a on a.id = i.id
     where i.type = p_type and p_type <> core.work_frame() and a.status is distinct from 'cancelled')
  select jsonb_build_object(
    'type', (select jsonb_build_object('name', t.name, 'kind', t.kind, 'props', t.props, 'version', t.version, 'view', t.view)
               from core.types t where t.name = p_type and t.name <> core.work_frame()),
    'total', (select count(*) from live),
    'items', (select coalesce(jsonb_agg(to_jsonb(x) order by x.occurred_at desc, x.id desc), '[]')
                from (select l.*,
                             (regexp_match(b.body, '^\s*(?:#[^\n]*\n\s*)?!\[[^\]]*\]\(/img/(\d{1,18})\)[ \t]*(?:\r?\n[ \t]*(?:\r?\n|$)|$)'))[1]::bigint as cover
                        from (select * from live order by occurred_at desc, id desc
                               limit least(greatest(coalesce(p_limit, 200), 1), 1000)) l
                        join core.items b on b.id = l.id) x))
$function$;
