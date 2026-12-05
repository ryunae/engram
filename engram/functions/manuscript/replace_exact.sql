CREATE OR REPLACE FUNCTION manuscript.replace_exact(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_find text, p_with text, p_case boolean, p_rows jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_re text; v_flags text; v_with text := coalesce(p_with, ''); v_live bigint[]; v_label text;
  r record; it core.items; s manuscript.snapshots; v_new text; v_n integer; v_out jsonb;
  v_done jsonb := '[]'; v_skip jsonb := '[]'; v_hits bigint := 0; v_why text;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  perform manuscript.find_ok(p_find);
  if char_length(v_with) > 100 or v_with ~ '[\n\r]' or v_with = p_find then raise exception 'kb_reject:invalid_change'; end if;
  if jsonb_typeof(p_rows) is distinct from 'array' or jsonb_array_length(p_rows) not between 1 and 500 then
    raise exception 'kb_reject:invalid_change';
  end if;
  select coalesce(array_agg(n.id), '{}') into v_live from manuscript.live_notes(p_root) n;
  v_re := '***=' || p_find;
  v_flags := case when coalesce(p_case, false) then 'c' else 'i' end;
  v_label := left(format('바꾸기 전 | %s -> %s', p_find, v_with), 200);
  -- 잠그는 차례를 id 순으로 맞춘다
  for r in select distinct (x ->> 0)::bigint as id, (x ->> 1)::integer as version from jsonb_array_elements(p_rows) x order by 1 loop
    v_why := null;
    select * into it from core.items i where i.id = r.id for update;
    if not found or not (r.id = any (v_live)) then
      v_why := 'gone';
    elsif it.version <> r.version then
      v_why := 'changed';
    elsif char_length(it.body) > 40000 then
      v_why := 'big';
    else
      v_n := regexp_count(it.body, v_re, 1, v_flags);
      v_new := regexp_replace(it.body, v_re, replace(v_with, '\', '\\'), 'g' || v_flags);
      if v_n = 0 or v_new = it.body then v_why := 'none';
      elsif char_length(v_new) > 40000 then v_why := 'big';
      end if;
    end if;
    if v_why is not null then
      v_skip := v_skip || jsonb_build_object('id', r.id, 'title', coalesce(it.title, ''), 'reason', v_why);
      continue;
    end if;
    s := manuscript.take(p_actor, it, v_label, null);
    v_out := manuscript.apply(p_self_host, p_epoch, p_actor, it.id, it.version, 'body', v_new, s.id);
    v_done := v_done || jsonb_build_object('id', it.id, 'title', it.title, 'hits', v_n, 'snapshot', s.id,
                                            'version', (v_out -> 'item' ->> 'version')::integer);
    v_hits := v_hits + v_n;
  end loop;
  return jsonb_build_object('find', p_find, 'with', v_with, 'done', v_done, 'skipped', v_skip, 'hits', v_hits);
end $function$;
