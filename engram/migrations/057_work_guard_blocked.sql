-- 막힌 일은 검토 단계처럼 담당이 아닌 봇도 글을 쓰고, 풀고, 닫는다. 담당이 없거나 다른 봇인 막힌 일을 work 명령으로 풀 길이 없었다.
-- 살아 있는 남의 잡기가 있으면 지금처럼 claimed 다. 막힌 일 잡기(work_claim 의 blocked 거절)는 그대로다.
-- 누가 풀었는지는 작업일지에 남는다. 푼 뒤에는 담당이 옛 봇 그대로라 기한 지난 일이 되고, 누구나 넘겨받는다.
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
  if v_who is distinct from p_actor and v_stage not in ('review', 'blocked') then
    raise exception 'kb_reject:not_claimed';
  end if;
end $$;
