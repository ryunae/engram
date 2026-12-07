CREATE OR REPLACE FUNCTION core.item(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select (to_jsonb(i) - 'raw_frontmatter') || to_jsonb(s) || jsonb_build_object(
            'said_by', d.said_by, 'areas', core.areas_of(s.id), 'with', core.with_of(s.id),
            'via', d.via, 'via_agent_id', d.via_agent_id, 'via_id_source', d.via_id_source, 'on_behalf_of', d.on_behalf_of)
            from core.state_at('infinity') s join core.items i on i.id = s.id left join core.documents d on d.id = i.document_id
           where s.id = p_id);
end $function$;
