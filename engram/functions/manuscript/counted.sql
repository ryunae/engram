CREATE OR REPLACE FUNCTION manuscript.counted(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(i.props ->> 'include', '') <> '제외' and coalesce(s.status, '') <> 'cancelled'
         and not (i.kind = 'note' and manuscript.is_sheet(i.props))
    from core.items i join core.state_at('infinity') s on s.id = i.id where i.id = p_id
$function$;
