CREATE OR REPLACE FUNCTION core.sync_mentions(p_id bigint, p_body text, p_actor text, p_occ timestamp with time zone)
 RETURNS void
 LANGUAGE sql
AS $function$
  select core.assert_gated();
  with want as (select distinct t.to_id from unnest(core.body_refs(p_body)) r(ref), lateral (select core.ref_target(r.ref, p_id) as to_id) t
                 where t.to_id is not null),
  gone as (delete from core.links l where l.from_id = p_id and l.kind = 'mention' and l.to_id not in (select to_id from want)
           returning l.id, l.to_id),
  added as (insert into core.links (from_id, to_id, kind, created_by, occurred_at)
            select p_id, to_id, 'mention', p_actor, p_occ from want
            on conflict (from_id, to_id, kind) do nothing
            returning id, to_id)
  insert into core.link_events (link_id, op, from_id, to_id, kind, actor, occurred_at)
  select id, 'remove', p_id, to_id, 'mention', p_actor, p_occ from gone
  union all
  select id, 'add', p_id, to_id, 'mention', p_actor, p_occ from added
$function$;
