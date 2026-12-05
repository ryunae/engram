-- 075: 찾기를 200건 뒤로도 넘기고 종류로 거른다. 인자 넷짜리 core.item_search 를 더한다.
-- 인자 둘짜리(020)는 그대로 둔다. 옛 실행 파일과, 처음 쪽을 거르지 않고 찾는 새 실행 파일이 그것을 부른다.
-- p_offset 은 건너뛸 줄 수, p_kinds 는 남길 종류(task, event, note)다. 비었거나 null 이면 셋 다다.
-- 한 번에 주는 줄은 여전히 200 까지다. 차례(점수, id)가 같아 offset 으로 이어 읽으면 겹치지 않는다.

create or replace function core.item_search(p_q text, p_limit integer, p_offset integer, p_kinds text[]) returns jsonb
language plpgsql as $$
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
              from (select i.id, pgroonga_score(i.tableoid, i.ctid) as score
                      from core.items i
                     where i.kind in ('task', 'event', 'note') and i.kind = any ($4) and (i.title &@~ $1 or i.body &@~ $1)) h
              join core.state_at('infinity') a on a.id = h.id
             where a.status <> 'cancelled'
             order by h.score desc, a.id desc
             limit $2 offset $3) x
  $sql$ into found using pgroonga_query_escape(cleaned), n, skip, kinds;
  return found;
end $$;
