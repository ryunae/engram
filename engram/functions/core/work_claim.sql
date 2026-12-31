CREATE OR REPLACE FUNCTION core.work_claim(p_self_host text, p_epoch integer, p_actor text, p_session text, p_id bigint, p_ttl integer, p_force boolean, p_key text, p_text text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; c core.claims; v_status text; v_who text; v_doc bigint; v_from text; v_already boolean; v_ttl integer;
  v_force boolean := coalesce(p_force, false);
  v_text text := nullif(btrim(p_text, E' \t\r\n'), '');
begin
  perform core.gate(p_self_host, p_epoch);
  perform core.work_lock(p_actor, p_session);
  perform set_config('TimeZone', core.tz(), true);
  if p_ttl is not null and p_ttl not between 60 and 259200 then raise exception 'kb_reject:invalid_change'; end if;
  select * into it from core.items where id = p_id and kind = 'task' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  v_doc := core.work_replay(p_actor, p_key, v_text, p_id, 'claim');
  if v_doc is not null then return core.work_reply(p_id, v_doc, '{"replayed": true}'); end if;

  select s.status, s.assignee into v_status, v_who from core.state_at('infinity') s where s.id = p_id;
  if v_status in ('done', 'cancelled') then raise exception 'kb_reject:done'; end if;
  if v_status = 'blocked' then raise exception 'kb_reject:blocked'; end if;
  if exists (select 1 from core.links l join core.state_at('infinity') p on p.id = l.to_id
              where l.from_id = p_id and l.kind = 'depends_on' and p.status not in ('done', 'cancelled')) then
    raise exception 'kb_reject:waiting';
  end if;
  if not v_force and it.props ->> 'for' <> p_actor then raise exception 'kb_reject:reserved'; end if;
  select * into c from core.claims where item_id = p_id;
  v_already := coalesce(c.until > now() and c.actor = p_actor and c.session = p_session, false);
  if not v_force and not v_already and c.until > now() then raise exception 'kb_reject:claimed'; end if;

  v_ttl := coalesce(p_ttl, case when v_already then c.ttl_seconds end, extract(epoch from core.claim_ttl())::integer);
  v_from := nullif(v_who, p_actor);
  if not v_already then delete from core.claims where item_id = p_id; end if;
  if v_who is distinct from p_actor then
    perform core.update_item(p_self_host, p_epoch, p_actor, p_id, it.version, jsonb_build_object('assignee', p_actor), null, null, null);
  end if;
  insert into core.claims (item_id, actor, session, until, ttl_seconds)
  values (p_id, p_actor, p_session, now() + make_interval(secs => v_ttl), v_ttl)
  on conflict (item_id) do update set actor = excluded.actor, session = excluded.session, until = excluded.until,
    ttl_seconds = excluded.ttl_seconds, claimed_at = case when v_already then core.claims.claimed_at else now() end;

  if v_from is not null then v_text := v_from || '에게서 넘겨받음' || coalesce(E'\n\n' || v_text, ''); end if;
  if v_text is not null then v_doc := core.work_log(p_self_host, p_epoch, p_actor, p_key, p_id, it.project_id, v_text, 'claim'); end if;
  perform core.work_extend(p_actor, p_session, null);
  return core.work_reply(p_id, v_doc, jsonb_build_object('already', v_already, 'took_from', v_from));
end $function$;
