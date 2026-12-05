CREATE OR REPLACE FUNCTION manuscript.accept(p_self_host text, p_epoch integer, p_actor text, p_proposal bigint, p_text text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare p manuscript.proposals; it core.items; s manuscript.snapshots; v_out jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into p from manuscript.proposals where id = p_proposal for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if p.status <> 'open' then raise exception 'kb_reject:proposal_closed'; end if;
  it := manuscript.note(p.item_id, true);
  if it.version <> p.base_version then raise exception 'kb_reject:version_conflict'; end if;
  if p_text is null or p_text = p.before_text then raise exception 'kb_reject:invalid_change'; end if;
  s := manuscript.take(p_actor, it, format('제안 #%s(%s) 적용 전', p.id, p.actor), null);
  v_out := manuscript.apply(p_self_host, p_epoch, p_actor, p.item_id, p.base_version, p.field, p_text, s.id);
  update manuscript.proposals
     set status = 'accepted', decided_by = p_actor, decided_at = now(), applied_text = p_text, snapshot_id = s.id
   where id = p.id returning * into p;
  return v_out || jsonb_build_object('proposal', manuscript.proposal_head(p), 'snapshot', manuscript.snapshot_head(s));
end $function$;
