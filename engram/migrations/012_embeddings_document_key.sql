do $$
begin
  if exists (select 1 from search.embeddings) then
    raise exception 'kb_reject:embeddings_not_empty';
  end if;
end $$;

drop table search.embeddings;

create table search.embeddings (
  document_id bigint not null references core.documents (id),
  chunk_no    integer not null,
  model       text not null check (model <> ''),
  embedding   vector not null,
  created_at  timestamptz not null default now(),
  primary key (document_id, chunk_no, model)
);
