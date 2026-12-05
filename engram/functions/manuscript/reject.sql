CREATE OR REPLACE FUNCTION manuscript.reject(p_self_host text, p_epoch integer, p_actor text, p_proposal bigint, p_note text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare p manuscript.proposals;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  update manuscript.proposals set status = 'rejected', decided_by = p_actor, decided_at = now(), decision_note = p_note
   where id = p_proposal and status = 'open' returning * into p;
  if not found then
    raise exception 'kb_reject:%', case when exists (select 1 from manuscript.proposals where id = p_proposal)
                                        then 'proposal_closed' else 'not_found' end;
  end if;
  return manuscript.proposal_head(p);
end $function$;
