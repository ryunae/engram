-- 005 의 검색 함수는 plpgsql 변수를 그대로 써서 색인을 못 타고 수 초가 걸렸다.
-- EXECUTE USING 은 매개변수 계획을 쓰고, 그 계획은 pgroonga 색인을 탄다.
create or replace function search.find(p_query text, p_limit integer)
returns table (source text, path text, folder text, title text, score double precision)
language plpgsql stable as $$
declare
  q text := btrim(p_query);
  n integer := least(greatest(coalesce(p_limit, 20), 1), 50);
begin
  if q is null or q = '' then
    raise exception 'kb_reject:empty_query';
  end if;
  return query execute $sql$
    select h.source, h.path, h.folder, h.title, h.score
      from (
        select 'file'::text as source, f.path, f.folder, f.title,
               pgroonga_score(f.tableoid, f.ctid)::double precision as score
          from mirror.files f
          join kb.folder_authority a on a.folder = f.folder and a.authority = 'file'
         where f.title &@~ $1 or f.body &@~ $1
        union all
        select 'db'::text, nt.path, nt.folder, nt.title,
               pgroonga_score(nt.tableoid, nt.ctid)::double precision
          from notes.notes nt
          join kb.folder_authority a on a.folder = nt.folder and a.authority = 'db'
         where not nt.sensitive
           and (nt.title &@~ $1 or nt.body &@~ $1)
      ) h
     order by h.score desc, h.path
     limit $2
  $sql$ using q, n;
end $$;
