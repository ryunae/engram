CREATE OR REPLACE FUNCTION manuscript.propose(p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_version integer, p_field text, p_text text, p_note text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare it core.items; v_before text; p manuscript.proposals;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  it := manuscript.note(p_item, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  v_before := case p_field when 'body' then it.body when 'synopsis' then coalesce(it.props ->> 'synopsis', '') end;
  if v_before is null or p_text is null or p_text = v_before then raise exception 'kb_reject:invalid_change'; end if;
  insert into manuscript.proposals (item_id, field, base_version, before_text, proposed_text, note, actor)
  values (p_item, p_field, it.version, v_before, p_text, p_note, p_actor)
  returning * into p;
  return manuscript.proposal_head(p);
end $function$;
