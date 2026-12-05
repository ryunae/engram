-- 051: 원문을 넣은 실제 호출자. 칸은 비어 있어도 되고 기본값은 없다.
-- 옛 행은 고치지 않는다. null 은 이 칸이 생기기 전이다.
-- 쓰기가 engram.via 를 안 세우면 direct, JSON 을 세우면 gateway 다.

alter table core.documents
  add column via            text check (via in ('direct', 'gateway')),
  add column via_agent_id   text check (via_agent_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'),
  add column via_id_source  text check (via_id_source in ('env', 'declared')),
  add column on_behalf_of   text check (on_behalf_of <> '');

create function core.fill_via() returns trigger
language plpgsql as $$
declare v jsonb := nullif(current_setting('engram.via', true), '')::jsonb;
begin
  if v is null then new.via := 'direct';
  else
    new.via := 'gateway';
    new.via_agent_id := v ->> 'agent_id';
    new.via_id_source := v ->> 'id_source';
    new.on_behalf_of := v ->> 'on_behalf_of';
  end if;
  return new;
end $$;

create trigger documents_fill_via before insert on core.documents
  for each row execute function core.fill_via();

create or replace function core.item(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select (to_jsonb(i) - 'raw_frontmatter') || to_jsonb(s) || jsonb_build_object(
            'said_by', d.said_by, 'areas', core.areas_of(s.id),
            'via', d.via, 'via_agent_id', d.via_agent_id, 'via_id_source', d.via_id_source, 'on_behalf_of', d.on_behalf_of)
            from core.state_at('infinity') s join core.items i on i.id = s.id left join core.documents d on d.id = i.document_id
           where s.id = p_id);
end $$;
