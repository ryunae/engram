CREATE OR REPLACE FUNCTION core.board_read_done(p_self_host text, p_epoch integer, p_module text, p_kind text, p_answer jsonb,
                                                p_status integer, p_error text, p_detail text, p_switch_at timestamptz)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 론도 작업실에서 읽은 결과를 적는다(API, 정본 기기에서만). 스위치가 켜져 있고 그 at 이 읽기를 시작할 때(p_switch_at)와 같을 때만
-- 적는다. 그사이 껐거나 껐다 켰으면 아무것도 적지 않고 dropped 를 참으로 돌려준다. 스위치를 바꾸는 쪽(core.module_switch_set)과
-- 같은 잠금을 잡아 둘이 엇갈리지 않는다.
-- p_answer 가 있으면(engram-link BoardRead::data) 목록을 바꾸고(core.link_read_done), 같은 트랜잭션에서 끝난 일의 줄을 적는다
-- (core.link_jobs, 규칙은 마이그레이션 124). p_answer 가 없으면 실패만 적고 앞의 목록과 줄은 그대로 둔다.
-- 돌려주는 것은 core.board_read_get 의 머리(목록 없이)와 dropped.
declare
  sw jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  perform pg_advisory_xact_lock(hashtext('module_switch:' || p_module));
  sw := core.module_switch(p_module);
  if not coalesce((sw ->> 'on')::boolean, false) or p_switch_at is null or (sw ->> 'at')::timestamptz is distinct from p_switch_at then
    return core.board_read_get(p_module, p_kind, false) || jsonb_build_object('dropped', true);
  end if;
  if p_answer is not null and (jsonb_typeof(p_answer) <> 'object' or jsonb_typeof(p_answer -> 'jobs') is distinct from 'array') then
    raise exception 'kb_reject:bad_answer';
  end if;
  perform core.link_read_done(p_self_host, p_epoch, p_module, p_kind, p_answer, p_status, p_error, p_detail);
  if p_answer is not null then
    -- 처음 보는 일: 켠 때보다 뒤에 움직였으면 보이고 앞이면 본 것으로만. 이미 적힌 일: PR 이 새로 생기거나 달라졌고 켠 때보다
    -- 뒤일 때만 바꾸고 보이게 한다. 목록에 없는 줄은 건드리지 않는다
    insert into core.link_jobs as l (module, job, title, repo, pr, url, at, shown)
    select distinct on (j ->> 'job')
           p_module, j ->> 'job', coalesce(j ->> 'title', ''), coalesce(j ->> 'repo', ''), j ->> 'pr', j ->> 'url',
           (j ->> 'at')::timestamptz, (j ->> 'at')::timestamptz > p_switch_at
      from jsonb_array_elements(p_answer -> 'jobs') j
     where j ->> 'group' = 'done' and j ->> 'job' is not null
     order by j ->> 'job'
    on conflict (module, job) do update
       set title = excluded.title, repo = excluded.repo, pr = excluded.pr, url = excluded.url, at = excluded.at,
           shown = true, changed_at = now()
     where excluded.pr is not null and excluded.pr is distinct from l.pr and excluded.at > p_switch_at;
  end if;
  return core.board_read_get(p_module, p_kind, false) || jsonb_build_object('dropped', false);
end $function$;
