-- 정본 호스트·epoch·읽기 전용 표식과 폴더별 정본 플래그. 쓰기 문지기는 모든 쓰기 함수가 먼저 부른다.
create schema kb;

create table kb.meta (
  singleton    boolean primary key default true check (singleton),
  primary_host text not null check (primary_host <> ''),
  epoch        integer not null check (epoch >= 1),
  read_only    boolean not null default false,
  updated_at   timestamptz not null default now()
);

insert into kb.meta (primary_host, epoch)
values (current_setting('kb.seed_primary_host'), current_setting('kb.seed_epoch')::integer);

create table kb.folder_authority (
  folder     text primary key,
  authority  text not null check (authority in ('file', 'db')),
  changed_at timestamptz not null default now()
);

create function kb.assert_writable(p_self_host text, p_epoch integer) returns void
language plpgsql as $$
declare m kb.meta;
begin
  select * into m from kb.meta where singleton for share;
  if not found then raise exception 'kb_reject:meta_missing'; end if;
  if m.primary_host <> p_self_host then raise exception 'kb_reject:host_mismatch'; end if;
  if m.epoch <> p_epoch then raise exception 'kb_reject:epoch_mismatch'; end if;
  if m.read_only then raise exception 'kb_reject:read_only'; end if;
end $$;

create function kb.set_read_only(p_on boolean) returns void
language sql as $$
  update kb.meta set read_only = p_on, updated_at = now() where singleton;
$$;

-- 정본 이전(§6.6 6번)·승격(§6.2 3번) 때만 쓴다. 옛 epoch 를 가진 kbapi 는 그 뒤 쓰기를 거부당한다.
create function kb.bump_epoch(p_new_primary_host text) returns integer
language sql as $$
  update kb.meta
     set epoch = epoch + 1, primary_host = p_new_primary_host, updated_at = now()
   where singleton
  returning epoch;
$$;
