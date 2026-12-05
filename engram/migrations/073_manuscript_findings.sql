-- 073: 지적(AI 협업 4단계). 표 하나와 함수 넷을 더한다. 있던 표와 데이터는 그대로다.
-- 봇의 일관성 검사가 본문을 고친 제안 대신 "이 문장이 저 시트와 어긋난다"는 지적을 올린다. 본문은 바뀌지 않고 사람이 직접 고친다.
-- 지적은 문제 문장(quote)을 글자 그대로 가진다. 자리(몇 번째 글자)는 적어 두지 않는다. 본문이 바뀌면 자리는 어긋나지만 문장은 다시 찾을 수 있다.
-- 본문에서 그 문장을 더는 찾을 수 없으면 읽을 때 found 가 거짓이다(화면은 「글이 바뀌었어요」로 보인다). 지적은 그대로 남는다.
-- 종류(kind): setting 설정 충돌, time 시간 어긋남, voice 말투, thread 미회수 복선.
-- 상태(status): open 열림, fixed 고침, skipped 넘김. 고침·넘김은 사람이 누른 표시일 뿐 본문을 검사하지 않는다. 다시 open 으로 돌릴 수 있다.
-- 글을 지우면 그 글의 지적도 같이 지워진다. 어긋난 글(against)이 지워지면 그 칸만 빈다.

create table manuscript.findings (
  id           bigint generated always as identity primary key,
  item_id      bigint not null references core.items (id) on delete cascade,
  base_version integer not null,
  kind         text not null check (kind in ('setting', 'time', 'voice', 'thread')),
  quote        text not null check (quote <> ''),
  against      bigint references core.items (id) on delete set null,
  note         text,
  status       text not null default 'open' check (status in ('open', 'fixed', 'skipped')),
  actor        text not null check (actor <> ''),
  created_at   timestamptz not null default now(),
  decided_by   text,
  decided_at   timestamptz,
  check ((status = 'open') = (decided_by is null))
);
create index findings_item on manuscript.findings (item_id, id);

-- 지적 한 줄. found 는 지금 본문에 그 문장이 그대로 있는가, against_title 은 어긋난 글의 제목(없으면 null)이다.
-- 본문에 like 를 걸지 않는다(pgroonga 색인이 끼어든다). strpos 로 찾는다.
create function manuscript.finding_head(f manuscript.findings) returns jsonb
language sql stable as $$
  select to_jsonb(f)
         || jsonb_build_object('found', (select strpos(i.body, f.quote) > 0 from core.items i where i.id = f.item_id),
                               'against_title', (select a.title from core.items a where a.id = f.against))
$$;

-- 지적을 올린다. 본문은 그대로다. 봇이 읽은 버전(p_version)이 지금과 다르면 받지 않는다(version_conflict).
-- p_rows 는 [{"kind", "quote", "against", "note"}, ...] 이고 1~50개다. against 와 note 는 없어도 된다.
-- quote 는 1~500자이고 지금 본문에 글자 그대로 있어야 한다(없으면 invalid_change. 봇이 문장을 지어내지 못하게 한다).
-- note 는 1000자까지다. against 는 있는 글(노트)이어야 하고 자기 자신이면 안 된다.
-- 같은 글에 같은 종류·같은 문장의 열린 지적이 이미 있으면 다시 만들지 않는다(검사를 다시 돌려도 쌓이지 않는다).
-- 결과 {"items": [새로 만든 지적, ...], "same": 이미 있어 건너뛴 수}.
create function manuscript.find_add(
  p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_version integer, p_rows jsonb
) returns jsonb
language plpgsql as $$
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
end $$;

-- 한 글의 지적. 열린 것이 먼저이고 그 안에서는 본문에 나오는 차례다(못 찾은 문장은 뒤). 닫힌 것은 새로 닫은 것이 먼저다.
-- p_status 가 있으면 그 상태만 준다.
create function manuscript.finding_list(p_item bigint, p_status text) returns jsonb
language plpgsql as $$
declare it core.items;
begin
  perform set_config('TimeZone', core.tz(), true);
  it := manuscript.note(p_item);
  return (select coalesce(jsonb_agg(manuscript.finding_head(f)
                   order by (f.status <> 'open'), case when f.status = 'open' then nullif(strpos(it.body, f.quote), 0) end nulls last,
                            f.decided_at desc nulls last, f.id), '[]')
            from manuscript.findings f
           where f.item_id = p_item and (p_status is null or f.status = p_status));
end $$;

-- 지적에 표시한다. p_status 는 fixed(고침), skipped(넘김), open(다시 열기)이다. 본문은 보지도 바꾸지도 않는다.
-- 이미 그 상태면 그대로 돌려준다. 없는 지적이면 not_found.
create function manuscript.finding_set(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_status text) returns jsonb
language plpgsql as $$
declare f manuscript.findings;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if p_status is null or p_status not in ('open', 'fixed', 'skipped') then raise exception 'kb_reject:invalid_change'; end if;
  select * into f from manuscript.findings where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if f.status <> p_status then
    update manuscript.findings
       set status = p_status,
           decided_by = case when p_status = 'open' then null else p_actor end,
           decided_at = case when p_status = 'open' then null else now() end
     where id = p_id
    returning * into f;
  end if;
  return manuscript.finding_head(f);
end $$;
