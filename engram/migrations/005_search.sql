-- 제목과 본문 검색. 보이는 범위는 search.docs 와 같다. 본문은 돌려주지 않는다.
create index mirror_files_text_pgroonga on mirror.files using pgroonga (title, body);
create index notes_text_pgroonga on notes.notes using pgroonga (title, body);

create function search.find(p_query text, p_limit integer)
returns table (source text, path text, folder text, title text, score double precision)
language plpgsql stable as $$
declare
  q text := btrim(p_query);
  n integer := least(greatest(coalesce(p_limit, 20), 1), 50);
begin
  if q is null or q = '' then
    raise exception 'kb_reject:empty_query';
  end if;
  return query
  select h.source, h.path, h.folder, h.title, h.score
    from (
      select 'file'::text as source, f.path, f.folder, f.title,
             pgroonga_score(f.tableoid, f.ctid)::double precision as score
        from mirror.files f
        join kb.folder_authority a on a.folder = f.folder and a.authority = 'file'
       where f.title &@~ q or f.body &@~ q
      union all
      select 'db'::text, nt.path, nt.folder, nt.title,
             pgroonga_score(nt.tableoid, nt.ctid)::double precision
        from notes.notes nt
        join kb.folder_authority a on a.folder = nt.folder and a.authority = 'db'
       where not nt.sensitive
         and (nt.title &@~ q or nt.body &@~ q)
    ) h
   order by h.score desc, h.path
   limit n;
end $$;
