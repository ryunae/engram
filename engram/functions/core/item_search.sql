CREATE OR REPLACE FUNCTION core.item_search(p_q text, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  found jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  if cleaned is null then
    return '[]';
  end if;
  execute $sql$
    select coalesce(jsonb_agg(to_jsonb(x) - 'score' order by x.score desc, x.id desc), '[]')
      from (select a.id, a.kind, a.title, a.body, a.tags, a.status, a.day, a.starts_at, h.score
              from (select u.id, max(u.score) as score
                      from (select i.id, pgroonga_score(i.tableoid, i.ctid) as score
                              from core.items i
                             where i.kind in ('task', 'event', 'note') and (i.title &@~ $1 or i.body &@~ $1)
                            union all
                            -- 첨부(PDF·그림)에서 뽑은 글로 맞은 항목(search.attached_hits)
                            select i.id, a.score
                              from search.attached_hits($1) a
                              join core.items i on i.id = a.item_id and i.kind in ('task', 'event', 'note')) u
                     group by u.id) h
              join core.state_at('infinity') a on a.id = h.id
             -- 휴지통(cancelled)에 든 노트와 일정은 찾지 않는다. 취소한 할 일은 남긴다(search.find_items 와 같다)
             where a.status <> 'cancelled' or a.kind = 'task'
             order by h.score desc, a.id desc
             limit $2) x
  $sql$ into found using pgroonga_query_escape(cleaned), n;
  return found;
end $function$;

CREATE OR REPLACE FUNCTION core.item_search(p_q text, p_limit integer, p_offset integer, p_kinds text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  skip integer := least(greatest(coalesce(p_offset, 0), 0), 100000);
  kinds text[] := case when coalesce(cardinality(p_kinds), 0) = 0 then array['task', 'event', 'note'] else p_kinds end;
  found jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  if cleaned is null then
    return '[]';
  end if;
  execute $sql$
    select coalesce(jsonb_agg(to_jsonb(x) - 'score' order by x.score desc, x.id desc), '[]')
      from (select a.id, a.kind, a.title, a.body, a.tags, a.status, a.day, a.starts_at, h.score
              from (select u.id, max(u.score) as score
                      from (select i.id, pgroonga_score(i.tableoid, i.ctid) as score
                              from core.items i
                             where i.kind in ('task', 'event', 'note') and i.kind = any ($4) and (i.title &@~ $1 or i.body &@~ $1)
                            union all
                            -- 첨부(PDF·그림)에서 뽑은 글로 맞은 항목(search.attached_hits)
                            select i.id, a.score
                              from search.attached_hits($1) a
                              join core.items i on i.id = a.item_id and i.kind in ('task', 'event', 'note') and i.kind = any ($4)) u
                     group by u.id) h
              join core.state_at('infinity') a on a.id = h.id
             -- 휴지통(cancelled)에 든 노트와 일정은 찾지 않는다. 취소한 할 일은 남긴다(search.find_items 와 같다)
             where a.status <> 'cancelled' or a.kind = 'task'
             order by h.score desc, a.id desc
             limit $2 offset $3) x
  $sql$ into found using pgroonga_query_escape(cleaned), n, skip, kinds;
  return found;
end $function$;
