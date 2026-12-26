CREATE OR REPLACE FUNCTION core.proposal_get(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare p core.proposals; it jsonb; v_body text; v_at integer; v_find text; v_live boolean;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into p from core.proposals where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  it := core.item(p.item_id);
  v_body := coalesce(it ->> 'body', '');
  v_live := p.status = 'open' and it ->> 'status' is distinct from 'cancelled'
            and (p.kind <> 'memory' or coalesce(it -> 'tags', '[]') ? '확인필요')
            and (p.kind <> 'split' or core.star_top(p.item_id));
  -- 본문은 싣지 않는다(길 수 있다). 기억은 본문이 곧 제안 글이라 앞 4000자, 본문 바꾸기는 찾는 글 앞뒤 300자를 싣는다
  it := (it - 'body') || jsonb_build_object('body_chars', char_length(v_body));
  if p.kind = 'memory' then
    it := it || jsonb_build_object('body', left(v_body, 4000));
  elsif p.kind = 'text' then
    v_find := p.change ->> 'find';
    v_at := strpos(v_body, v_find);
    it := it || jsonb_build_object('found', (char_length(v_body) - char_length(replace(v_body, v_find, ''))) / char_length(v_find),
      'before', case when v_at > 0 then right(left(v_body, v_at - 1), 300) end,
      'after', case when v_at > 0 then left(substr(v_body, v_at + char_length(v_find)), 300) end);
  elsif p.kind = 'split' then
    -- 나누기 제안은 지금 고르면 옮겨질 노트 수와 새것 제목 다섯, 별의 나누기 형편(core.star_split_state)을 싣는다
    it := it || jsonb_build_object('split', core.star_split_state(p.item_id) || jsonb_build_object(
      'count', (select count(*) from core.star_pick(p.item_id, p.change)),
      'titles', (select coalesce(jsonb_agg(z.title order by z.occurred_at desc, z.id desc), '[]')
                   from (select i.id, i.title, i.occurred_at from core.star_pick(p.item_id, p.change) x(id)
                           join core.items i on i.id = x.id order by i.occurred_at desc, i.id desc limit 5) z)));
  end if;
  return core.proposal_head(to_jsonb(p)) || jsonb_build_object('item', it, 'live', v_live,
    'later', p.status = 'open' and p.later_until is not null and p.later_until > now());
end $function$;
