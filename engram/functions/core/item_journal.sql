CREATE OR REPLACE FUNCTION core.item_journal(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'body', n.body, 'tags', n.tags, 'day', n.day,
                                                 'occurred_at', n.occurred_at, 'created_by', n.created_by, 'said_by', d.said_by)
                              order by n.occurred_at, n.id), '[]')
      from core.state_at('infinity') n left join core.documents d on d.id = n.document_id
     where n.id in (select to_id from core.links where from_id = p_id union select from_id from core.links where to_id = p_id)
       and n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags));
end $function$;
