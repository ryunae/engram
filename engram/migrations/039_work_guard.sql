-- post, done, release 의 쓰기 권한을 조인다. 그 일을 맡은 봇이나 소유자만 쓴다. 다른 봇은 work claim 으로 넘겨받는다.
-- 같은 봇은 세션이 달라도 기한 지난 자기 일에 쓴다. 살아 있는 잡기는 지금처럼 그 세션만 쓴다.
-- 검토 단계는 예외다. 어느 봇의 세션이든 머지된 PR 의 일을 끝내야 한다. 다른 봇이 잘못 끝내는 것은 막지 못하고 기록에 남는다.
create or replace function core.work_guard(p_id bigint, p_actor text, p_session text, p_owner boolean) returns void
language plpgsql stable as $$
declare v_who text; v_stage text;
begin
  if coalesce(p_owner, false) then return; end if;
  if exists (select 1 from core.claims c where c.item_id = p_id and c.until > now()
              and (c.actor <> p_actor or c.session <> p_session)) then
    raise exception 'kb_reject:claimed';
  end if;
  select t.assignee, t.stage into v_who, v_stage from core.work_tasks(array[p_id]) t;
  if v_who is distinct from p_actor and v_stage is distinct from 'review' then
    raise exception 'kb_reject:not_claimed';
  end if;
end $$;
