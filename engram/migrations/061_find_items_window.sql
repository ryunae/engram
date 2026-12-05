-- 061: /find 가 원문 전체 대신 창만 받는다.
-- search.find_items 의 document_text 칸은 이제 리랭커에 넘길 창이다(낱말 150자 앞부터 600자). 인자와 칸 이름은 그대로라
-- 옛 실행 파일도 돈다(옛 실행 파일은 이 창에서 발췌를 만든다).
-- 발췌는 search.excerpt 로, API 가 답에 넣을 줄에만 따로 부른다.
-- 규칙은 engram-api 의 rank_window(models.rs)와 excerpt(limits.rs)를 옮긴 것이다. 다른 점 둘:
--   대소문자는 lower() 로 맞춘다(Rust 는 Python re.IGNORECASE 의 특수 글자 표까지 본다).
--   조각(2,000자)은 NFC 로 바꾼 글에서 센다(Rust 는 바꾸기 전 글에서 센다).

-- Python str.strip()·split() 이 공백으로 치는 글자(engram_core::py::is_space).
create or replace function search.spaces() returns text
language sql immutable as $$
  select U&'\0009\000A\000B\000C\000D\001C\001D\001E\001F\0020\0085\00A0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200A\2028\2029\202F\205F\3000'
$$;

-- 찾을 말의 차례: 질문 전체, 그다음 낱말을 긴 것부터(길이가 같으면 쓴 순서). 소문자 NFC 다.
create or replace function search.wants(p_term text) returns text[]
language sql immutable as $$
  with t as (select lower(normalize(p_term, NFC)) as term)
  select coalesce(array_agg(want order by k), '{}')
    from (select want, min(k) as k
            from (select term as want, array[0, 0, 0] as k from t
                  union all
                  select w, array[1, -length(w), n::integer]
                    from t, regexp_split_to_table(t.term, '[' || search.spaces() || ']+') with ordinality s(w, n)
                   where w <> '') a
           group by want) b
$$;

-- 리랭커에 넘길 글. 600자 이하면 그대로, 길면 낱말이 처음 나오는 조각에서 낱말 150자 앞부터 600자.
-- 낱말이 없으면(pgroonga 만 맞은 글) 첫 조각을 통째로 준다.
create or replace function search.rank_window(p_text text, p_term text) returns text
language plpgsql immutable as $$
declare
  t text := normalize(p_text, NFC);
  n integer := length(t);
  lo text; w text; c text; i integer; p integer;
begin
  if n <= 600 then return p_text; end if;
  lo := lower(t);
  foreach w in array search.wants(p_term) loop
    continue when position(w in lo) = 0;
    i := 0;
    while i < n loop
      c := substr(lo, i + 1, 2000);
      p := position(w in c);
      if p > 0 then
        return substr(t, i + greatest(least(p - 151, length(c) - 600), 0) + 1, 600);
      end if;
      i := i + 2000;
    end loop;
  end loop;
  return left(t, 2000);
end $$;

-- 답에 싣는 발췌. 낱말이 든 첫 줄(160자를 넘으면 낱말을 가운데 둔 160자와 …), 없으면 첫 내용 줄의 앞 160자.
create or replace function search.excerpt(p_text text, p_term text) returns text
language plpgsql immutable as $$
declare
  lines text[]; w text; line text; p integer; n integer; s integer;
begin
  select array_agg(l order by k) into lines
    from (select btrim(raw, search.spaces()) as l, k
            from unnest(string_to_array(normalize(p_text, NFC), E'\n')) with ordinality u(raw, k)) x
   where l <> '';
  if lines is null then return ''; end if;
  foreach w in array search.wants(p_term) loop
    select l, position(w in lower(l)) into line, p
      from unnest(lines) with ordinality u(l, k)
     where position(w in lower(l)) > 0
     order by k limit 1;
    continue when not found;
    n := length(line);
    if n <= 160 then return line; end if;
    s := greatest(least((2 * p - 2 + length(w)) / 2 - 80, n - 160), 0);
    return case when s > 0 then '…' else '' end || substr(line, s + 1, 160) || case when s + 160 < n then '…' else '' end;
  end loop;
  return left(lines[1], 160);
end $$;

-- 015 와 같은 줄, 같은 순서다. 원문은 고른 원문(p_limit 건)에서만 읽고 창으로 잘라 준다.
create or replace function search.find_items(p_query text, p_limit integer)
returns table (item_id bigint, document_id bigint, title text, document_text text, score double precision)
language plpgsql stable as $$
declare
  raw text := btrim(p_query);
  cleaned text := btrim(regexp_replace(raw, '[?"]', '', 'g'));
  q text;
  n integer := least(greatest(coalesce(p_limit, 200), 1), 200);
begin
  if raw is null or raw = '' or cleaned is null or cleaned = '' then
    raise exception 'kb_reject:empty_query';
  end if;
  q := pgroonga_query_escape(cleaned);
  return query execute $sql$
    with hit as (
      select d.id as document_id,
             pgroonga_score(d.tableoid, d.ctid)::double precision as score
        from core.documents d
       where d.text &@~ $1
    ),
    linked as (
      select h.document_id, h.score, i.id as item_id, i.title
        from hit h
        join core.items i on i.document_id = h.document_id
      union
      select h.document_id, h.score, i.id, i.title
        from hit h
        join core.item_events e on e.document_id = h.document_id
        join core.items i on i.id = e.item_id
       where e.document_id is not null
    ),
    picked as (
      select l.document_id
        from linked l
       group by l.document_id
       order by max(l.score) desc, l.document_id desc
       limit $2
    ),
    cut as materialized (
      select p.document_id, search.rank_window(d.text, $3) as document_text
        from picked p
        join core.documents d on d.id = p.document_id
    )
    select l.item_id, l.document_id, l.title, c.document_text, l.score
      from linked l
      join cut c on c.document_id = l.document_id
     order by l.score desc, l.document_id desc, l.item_id
  $sql$ using q, n, raw;
end $$;
