CREATE OR REPLACE FUNCTION core.check_project_id()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  if new.kind = 'project' or not exists (select 1 from core.items where id = new.project_id and kind = 'project'
                                                       and subkind <> all (core.who_kinds())) then
    raise exception 'kb_reject:not_a_project';
  end if;
  return new;
end $function$;
