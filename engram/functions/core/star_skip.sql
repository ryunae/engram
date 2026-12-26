-- 별 나누기 넘기기(2026-12-26). 사람이 별 판에서 「넘기기」를 고르면 core.star_skip_mark 로 지금 수를 남기고,
-- 그 별의 열린 나누기 제안도 그대로 두기로 닫는다. 주인 쓰기(engram.owner)만 한다.
CREATE OR REPLACE FUNCTION core.star_skip(p_self_host text, p_epoch integer, p_actor text, p_star bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_own integer; v_closed integer;
begin
  perform core.gate(p_self_host, p_epoch);
  if current_setting('engram.owner', true) is distinct from 'on' then raise exception 'kb_reject:not_owner'; end if;
  if not exists (select 1 from core.items where id = p_star and kind = 'project' and subkind = 'area') then
    raise exception 'kb_reject:not_found';
  end if;
  if not core.star_top(p_star) then raise exception 'kb_reject:not_top_star'; end if;
  v_own := core.star_skip_mark(p_star);
  update core.proposals set status = 'rejected', decided_by = p_actor, decided_at = now(), decision_note = '별 판에서 넘김'
   where item_id = p_star and kind = 'split' and status = 'open';
  get diagnostics v_closed = row_count;
  return jsonb_build_object('star', p_star, 'skip', v_own, 'again', v_own + core.star_split_at() + 1, 'closed', v_closed)
         || jsonb_build_object('split', core.star_split_state(p_star));
end $function$;
