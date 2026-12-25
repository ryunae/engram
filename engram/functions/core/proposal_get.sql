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
            and (p.kind <> 'memory' or coalesce(it -> 'tags', '[]') ? '확인필요');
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
  end if;
  return core.proposal_head(to_jsonb(p)) || jsonb_build_object('item', it, 'live', v_live,
    'later', p.status = 'open' and p.later_until is not null and p.later_until > now());
end $function$;
