-- 볼트 파일의 읽기 전용 사본(S0~S4 한정, 파생). 쓰는 것은 정본 호스트의 스캐너 하나뿐이다.
create schema mirror;

create table mirror.files (
  path       text primary key,
  folder     text not null,
  title      text not null,
  fm_raw     text,
  fm         jsonb not null default '{}',
  body       text not null,
  sha256     text not null,
  bytes      integer not null,
  mtime      timestamptz not null,
  scanned_at timestamptz not null default now()
);

create table mirror.sections (
  path    text not null references mirror.files (path) on delete cascade,
  ord     integer not null,
  level   integer not null,
  heading text not null,
  body    text not null,
  primary key (path, ord)
);

create table mirror.entities (
  path text not null references mirror.files (path) on delete cascade,
  kind text not null,
  name text not null,
  primary key (path, kind, name)
);

-- 폴더가 DB 로 이관될 때(S2 규칙, S3 저널, S4 나머지) 부른다. 미러 행을 지우고 그 폴더의 정본을 db 로 바꾼다.
create function mirror.retire_folder(p_self_host text, p_epoch integer, p_folder text) returns integer
language plpgsql as $$
declare v_n integer;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  insert into kb.folder_authority (folder, authority) values (p_folder, 'db')
  on conflict (folder) do update set authority = 'db', changed_at = now();
  delete from mirror.files where folder = p_folder;
  get diagnostics v_n = row_count;
  return v_n;
end $$;

create view search.docs as
select 'file'::text as source, f.path, f.folder, f.title, f.body, f.sha256, f.mtime as updated_at, null::integer as version
  from mirror.files f
  join kb.folder_authority a on a.folder = f.folder and a.authority = 'file'
union all
select 'db'::text, n.path, n.folder, n.title, n.body, n.sha256, n.updated_at, n.version
  from notes.notes n
  join kb.folder_authority a on a.folder = n.folder and a.authority = 'db'
 where not n.sensitive;

-- 스캐너가 pg_temp.scan_in(j jsonb) 에 이번 스캔 결과 전체를 넣고 부른다. 결과에 없는 미러 행은 지운다(삭제·제외·범위 밖·db 폴더).
-- sha 가 바뀐 파일만 다시 쓰므로 같은 볼트로 다시 돌리면 아무것도 바뀌지 않는다.
create function mirror.apply_scan(p_self_host text, p_epoch integer, p_folders text[]) returns jsonb
language plpgsql as $$
declare v_ins integer; v_upd integer; v_del integer; v_total integer;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  insert into kb.folder_authority (folder, authority)
  select unnest(p_folders), 'file' on conflict (folder) do nothing;

  delete from pg_temp.scan_in s
   where not exists (select 1 from kb.folder_authority a where a.folder = s.j->>'folder' and a.authority = 'file');
  select count(*) into v_total from pg_temp.scan_in;

  delete from mirror.files f where not exists (select 1 from pg_temp.scan_in s where s.j->>'path' = f.path);
  get diagnostics v_del = row_count;

  create temp table scan_changed on commit drop as
  select s.j, (f.path is null) as is_new
    from pg_temp.scan_in s left join mirror.files f on f.path = s.j->>'path'
   where f.path is null or f.sha256 <> s.j->>'sha256';
  select count(*) filter (where is_new), count(*) filter (where not is_new) into v_ins, v_upd from scan_changed;

  insert into mirror.files (path, folder, title, fm_raw, fm, body, sha256, bytes, mtime)
  select j->>'path', j->>'folder', j->>'title', j->>'fm_raw', coalesce(j->'fm', '{}'), j->>'body',
         j->>'sha256', (j->>'bytes')::integer, (j->>'mtime')::timestamptz
    from scan_changed
  on conflict (path) do update
     set folder = excluded.folder, title = excluded.title, fm_raw = excluded.fm_raw, fm = excluded.fm,
         body = excluded.body, sha256 = excluded.sha256, bytes = excluded.bytes, mtime = excluded.mtime,
         scanned_at = now();

  delete from mirror.sections m using scan_changed c where m.path = c.j->>'path';
  insert into mirror.sections (path, ord, level, heading, body)
  select c.j->>'path', (e.value->>'ord')::integer, (e.value->>'level')::integer, e.value->>'heading', e.value->>'body'
    from scan_changed c, jsonb_array_elements(c.j->'sections') e;

  drop table scan_changed;
  return jsonb_build_object('scanned', v_total, 'inserted', v_ins, 'updated', v_upd,
                            'unchanged', v_total - v_ins - v_upd, 'deleted', v_del);
end $$;
