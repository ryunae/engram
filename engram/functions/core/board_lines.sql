CREATE OR REPLACE FUNCTION core.board_lines(p_module text, p_since timestamptz, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 「할 일」에 붙는 론도의 끝난 일(core.link_jobs 의 보이는 줄). 론도가 마지막으로 움직인 때(at)가 p_since 이후인 것만,
  -- 새것부터 p_limit(1~200) 개. p_since 가 null 이면 모두. total 은 자르기 전의 수다. 주인 화면에서만 부른다.
  with shown as (
    select l.job, l.title, l.repo, l.pr, l.url, l.at from core.link_jobs l
     where l.module = p_module and l.shown and (p_since is null or l.at >= p_since))
  select jsonb_build_object(
    'total', (select count(*) from shown),
    'lines', coalesce((select jsonb_agg(jsonb_build_object('job', x.job, 'title', x.title, 'repo', x.repo, 'pr', x.pr, 'url', x.url,
                                                           'at', x.at) order by x.at desc, x.job collate "C")
                         from (select * from shown s order by s.at desc, s.job collate "C"
                                limit greatest(1, least(coalesce(p_limit, 20), 200))) x), '[]'::jsonb))
$function$;
