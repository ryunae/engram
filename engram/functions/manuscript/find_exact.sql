CREATE OR REPLACE FUNCTION manuscript.find_exact(p_root bigint, p_find text, p_case boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_re text; v_flags text; v_len integer; v_items jsonb; v_notes integer; v_hits bigint;
begin
  perform manuscript.find_ok(p_find);
  v_re := '***=' || p_find;
  v_flags := case when coalesce(p_case, false) then 'c' else 'i' end;
  v_len := char_length(p_find);
  with h as (
    select n.id, n.path, i.title, i.version, i.body, char_length(i.body) as chars, regexp_count(i.body, v_re, 1, v_flags) as hits
      from manuscript.live_notes(p_root) n join core.items i on i.id = n.id
     where i.body <> '')
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', h.id, 'title', h.title, 'version', h.version, 'hits', h.hits, 'chars', h.chars, 'big', h.chars > 40000,
           'spots', (select jsonb_agg(jsonb_build_object(
                              'before', substr(h.body, greatest(p.pos - 20, 1), least(20, p.pos - 1)),
                              'hit', substr(h.body, p.pos, v_len),
                              'after', substr(h.body, p.pos + v_len, 20)) order by p.k)
                       from (select k, regexp_instr(h.body, v_re, 1, k, 0, v_flags) as pos from generate_series(1, least(h.hits, 3)) k) p))
           order by h.path), '[]'),
         count(*), coalesce(sum(h.hits), 0)
    into v_items, v_notes, v_hits
    from h where h.hits > 0;
  return jsonb_build_object('find', p_find, 'case', coalesce(p_case, false), 'items', v_items, 'notes', v_notes, 'hits', v_hits);
end $function$;
