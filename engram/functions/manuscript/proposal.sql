CREATE OR REPLACE FUNCTION manuscript.proposal(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare p manuscript.proposals;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into p from manuscript.proposals where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  return manuscript.proposal_head(p) || jsonb_build_object('before_text', p.before_text, 'proposed_text', p.proposed_text,
                                                           'applied_text', p.applied_text);
end $function$;
