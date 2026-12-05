-- DB 가 정본인 노트. 쓰기는 create_note·cas_update 두 함수뿐이고, 둘 다 문지기 → 폴더 정본 확인 → 쓰기 → 이력 추가 순서다.
create schema notes;

create table notes.notes (
  id         bigint generated always as identity primary key,
  path       text not null unique,
  folder     text not null,
  title      text not null,
  body       text not null,
  sha256     text not null,
  sensitive  boolean not null default true,
  version    integer not null check (version >= 1),
  updated_by text not null,
  updated_at timestamptz not null default now()
);

create table notes.note_versions (
  note_id    bigint not null references notes.notes (id),
  version    integer not null,
  body       text not null,
  sha256     text not null,
  author     text not null,
  reason     text,
  created_at timestamptz not null default now(),
  primary key (note_id, version)
);

create function notes.forbid_history_change() returns trigger
language plpgsql as $$
begin
  raise exception 'kb_reject:history_append_only';
end $$;

create trigger note_versions_append_only
  before update or delete on notes.note_versions
  for each row execute function notes.forbid_history_change();

create function notes.assert_folder_db(p_folder text) returns void
language plpgsql as $$
begin
  perform 1 from kb.folder_authority where folder = p_folder and authority = 'db';
  if not found then raise exception 'kb_reject:folder_not_db'; end if;
end $$;

create function notes.create_note(
  p_self_host text, p_epoch integer, p_path text, p_folder text, p_title text,
  p_body text, p_sensitive boolean, p_author text, p_reason text
) returns integer
language plpgsql as $$
declare v_id bigint; v_sha text := encode(sha256(convert_to(p_body, 'UTF8')), 'hex');
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform notes.assert_folder_db(p_folder);
  insert into notes.notes (path, folder, title, body, sha256, sensitive, version, updated_by)
  values (p_path, p_folder, p_title, p_body, v_sha, p_sensitive, 1, p_author)
  on conflict (path) do nothing
  returning id into v_id;
  if v_id is null then raise exception 'kb_reject:already_exists'; end if;
  insert into notes.note_versions (note_id, version, body, sha256, author, reason)
  values (v_id, 1, p_body, v_sha, p_author, p_reason);
  return 1;
end $$;

create function notes.cas_update(
  p_self_host text, p_epoch integer, p_path text, p_expected_version integer,
  p_body text, p_author text, p_reason text
) returns integer
language plpgsql as $$
declare v_id bigint; v_folder text; v_new integer; v_sha text := encode(sha256(convert_to(p_body, 'UTF8')), 'hex');
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  select folder into v_folder from notes.notes where path = p_path;
  if not found then raise exception 'kb_reject:not_found'; end if;
  perform notes.assert_folder_db(v_folder);
  update notes.notes
     set body = p_body, sha256 = v_sha, version = version + 1, updated_by = p_author, updated_at = now()
   where path = p_path and version = p_expected_version
  returning id, version into v_id, v_new;
  if v_id is null then raise exception 'kb_reject:version_conflict'; end if;
  insert into notes.note_versions (note_id, version, body, sha256, author, reason)
  values (v_id, v_new, p_body, v_sha, p_author, p_reason);
  return v_new;
end $$;
