CREATE OR REPLACE FUNCTION core.validate_project_props(p_type text, p_props jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  v_repos jsonb; v_out jsonb;
begin
  -- 프로젝트의 칸: 틀 칸(core.props_against)에 내장 칸 「저장소」를 더한다. 틀이 없는 프로젝트도 이 칸은 둔다.
  -- 「저장소」는 이 프로젝트가 쓰는 저장소(owner/name) 목록이다. core.repo_project 가 이것을 정본으로 읽고, 주인만 바꾼다(core.project_repo_guard).
  -- 글 하나(쉼표나 빈칸으로 나눔)나 목록으로 받아, 소문자로 맞추고 겹친 것을 빼 목록으로 둔다. 비면 칸을 뺀다.
  if jsonb_typeof(p_props) is distinct from 'object' then raise exception 'kb_reject:invalid_props'; end if;
  v_out := core.props_against(p_type, p_props - '저장소');
  v_repos := p_props -> '저장소';
  if jsonb_typeof(v_repos) = 'string' then
    v_repos := to_jsonb(array_remove(regexp_split_to_array(v_repos #>> '{}', '[\s,]+'), ''));
  end if;
  if v_repos is null or v_repos in ('null', '[]') then return v_out; end if;
  if jsonb_typeof(v_repos) <> 'array'
     or exists (select 1 from jsonb_array_elements(v_repos) e
                 where jsonb_typeof(e) <> 'string' or e #>> '{}' !~ '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$') then
    raise exception 'kb_reject:invalid_props';
  end if;
  return v_out || jsonb_build_object('저장소', (select jsonb_agg(r order by r) from (select distinct lower(e) as r from jsonb_array_elements_text(v_repos) e) u));
end $function$;
