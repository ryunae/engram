CREATE OR REPLACE FUNCTION manuscript.find_add(p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_version integer, p_rows jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it core.items; r jsonb; v_kind text; v_quote text; v_note text; v_against bigint; f manuscript.findings;
  v_made jsonb := '[]'; v_same integer := 0;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  it := manuscript.note(p_item, true);
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if jsonb_typeof(p_rows) is distinct from 'array' or jsonb_array_length(p_rows) not between 1 and 50 then
    raise exception 'kb_reject:invalid_change';
  end if;
  for r in select x from jsonb_array_elements(p_rows) x loop
    if jsonb_typeof(r) is distinct from 'object'
       or jsonb_typeof(r -> 'kind') is distinct from 'string' or jsonb_typeof(r -> 'quote') is distinct from 'string'
       or coalesce(jsonb_typeof(r -> 'note'), 'null') not in ('string', 'null')
       or coalesce(jsonb_typeof(r -> 'against'), 'null') not in ('number', 'null') then
      raise exception 'kb_reject:invalid_change';
    end if;
    v_kind := r ->> 'kind';
    v_quote := r ->> 'quote';
    v_note := nullif(btrim(coalesce(r ->> 'note', '')), '');
    if v_kind not in ('setting', 'time', 'voice', 'thread')
       or char_length(v_quote) not between 1 and 500 or btrim(v_quote, E' \t\n\r') = ''
       or strpos(it.body, v_quote) = 0
       or char_length(coalesce(v_note, '')) > 1000 then
      raise exception 'kb_reject:invalid_change';
    end if;
    v_against := null;
    if jsonb_typeof(r -> 'against') = 'number' then
      if (r ->> 'against') !~ '^[0-9]{1,18}$' then raise exception 'kb_reject:invalid_change'; end if;
      v_against := (r ->> 'against')::bigint;
      if v_against = p_item or not exists (select 1 from core.items a where a.id = v_against and a.kind = 'note') then
        raise exception 'kb_reject:invalid_change';
      end if;
    end if;
    if exists (select 1 from manuscript.findings x
                where x.item_id = p_item and x.status = 'open' and x.kind = v_kind and x.quote = v_quote) then
      v_same := v_same + 1;
      continue;
    end if;
    insert into manuscript.findings (item_id, base_version, kind, quote, against, note, actor)
    values (p_item, it.version, v_kind, v_quote, v_against, v_note, p_actor)
    returning * into f;
    v_made := v_made || manuscript.finding_head(f);
  end loop;
  return jsonb_build_object('items', v_made, 'same', v_same);
end $function$;
