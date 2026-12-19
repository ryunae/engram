CREATE OR REPLACE FUNCTION core."normalize"(p_kind text, p_type text, p_changes jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare k text; v jsonb; s text; out jsonb := '{}';
begin
  if jsonb_typeof(p_changes) is distinct from 'object' or p_changes = '{}' or (p_changes ? 'project' and p_changes ? 'project_id') then
    raise exception 'kb_reject:invalid_change';
  end if;
  for k, v in select * from jsonb_each(p_changes) loop
    s := case when jsonb_typeof(v) = 'string' then v #>> '{}' end;
    if k = 'title' and p_kind = 'project' and s is not null then
      s := btrim(normalize(s, NFC));
      v := to_jsonb(s);
    end if;
    if k = 'project' then
      if s is null and v <> 'null' then raise exception 'kb_reject:invalid_change'; end if;
      if p_kind <> 'project' and s <> '' then
        v := core.resolve_project(s) -> 'id';
        if v is null then raise exception 'kb_reject:unknown_project'; end if;
      end if;
      k := 'project_id';
    end if;
    if k = 'status' and p_kind = 'project' then perform core.status_stage(p_type, s); end if;
    v := case
      when k = 'title' and s <> '' then v
      when k = 'body' and s is not null then v
      when k = 'project_id' and p_kind <> 'project'
           and (v = 'null' or (jsonb_typeof(v) = 'number' and v #>> '{}' ~ '^[0-9]{1,18}$')) then v
      when k = 'tags' and jsonb_typeof(v) = 'array'
           and not exists (select 1 from jsonb_array_elements(v) t where jsonb_typeof(t) <> 'string' or t #>> '{}' = '') then v
      when k = 'status' and s = any (core.statuses(p_kind, p_type)) then v
      when k = 'day' and v = 'null' and p_kind in ('task', 'project') then v
      when k = 'day' then to_jsonb(core.as_date(s))
      when k in ('starts_at', 'ends_at') and p_kind = 'event' then
        case when v = 'null' then v else to_jsonb(core.as_time(s)) end
      when k = 'end_day' and p_kind = 'event' then
        case when v = 'null' then v else to_jsonb(core.as_date(s)) end
      when k = 'repeat' and p_kind = 'event' then
        case when v = 'null' then v else core.as_repeat(v) end
      -- 할 일의 반복은 뺀 날이 없다. 끝내면 다음 회차 하나가 생기고 회차 수(count)는 하나씩 줄어 넘어간다(core.repeat_next)
      when k = 'repeat' and p_kind = 'task' then
        case when v = 'null' then v when v ? 'skip' then null else core.as_repeat(v) end
      when k = 'tz' and p_kind = 'event' then
        case when v = 'null' or s = core.tz() then 'null' else to_jsonb(core.as_tz(s)) end
      when k = 'props' then case p_kind when 'task' then core.validate_task_props(p_type, v)
                                         when 'project' then core.validate_project_props(p_type, v)
                                         else core.validate_props(p_type, v) end
      when k = 'type' and p_kind = 'project'
           and (v = 'null' or exists (select 1 from core.types t where t.name = s and t.kind = 'project')) then v
      when k = 'subkind' and p_kind = 'project' and s = any (core.subkinds()) then v
      when k = 'archived_date' then case when v = 'null' then v else to_jsonb(core.as_date(s)) end
      when k in ('original_folder', 'return_target') and (s <> '' or v = 'null') then v
      when k = 'recyclable' and (s in ('no', 'partial', 'yes') or v = 'null') then v
      when k = 'assignee' and p_kind = 'task' and (v = 'null' or s is not null) then
        to_jsonb(case when v = 'null' or btrim(s) = '' then '' else btrim(s) end)
    end;
    if v is null then raise exception 'kb_reject:invalid_change'; end if;
    out := out || jsonb_build_object(k, v);
  end loop;
  return out;
end $function$;
