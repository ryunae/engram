-- 공유 링크 공개 쪽(engram-share)의 DB 역할. 관리자 계정(이 맥 사용자, 로컬 소켓)으로 한 번 돌린다. 다시 돌려도 된다.
-- 앱 계정(knowledge_app)은 역할을 못 만들어서 마이그레이션이 아니라 여기 둔다.
--   psql -X -v ON_ERROR_STOP=1 -d knowledge -v role=engram_share -v pw="$(cat ~/.secrets/postgres-engram_share.pw)" -f engram/share-role.sql
-- 이 역할은 스키마 share 를 쓰고 share.view·share.image·share.submit 세 함수만 부를 수 있다. 표는 하나도 못 읽는다.
-- share.submit 은 받는 링크에 한 줄을 넣는 함수다(마이그레이션 097). 이 함수가 생긴 배포 뒤에 이 파일을 한 번 다시 돌린다.
-- 읽는 링크 끝의 의견 칸(2026-12-15)도 share.submit 으로 받는다. 함수가 늘지 않아 그때는 다시 돌리지 않아도 된다.
-- 그러려고 이 DB 에서 두 가지를 바꾼다(앱 계정은 스키마 share 의 주인으로 알아낸다):
--   1) 스키마 public(확장 vector·pgroonga 의 함수가 있다)을 아무나 쓰지 못하게 한다. 앱 계정에는 따로 준다.
--   2) 앱 계정이 앞으로 만드는 함수는 아무나 부르지 못하게 한다. 스키마 하나에만 거는 기본 권한으로는 못 막아서 DB 전체에 건다.
-- 되돌리기: revoke all on schema share from engram_share; drop owned by engram_share; drop role engram_share;
--   grant usage on schema public to public; alter default privileges for role <앱 계정> grant execute on functions to public;
--   (거둔 함수 실행 권한은 마이그레이션 103 의 되돌리기와 같다)
\set ON_ERROR_STOP on
select format('create role %I login', :'role') where not exists (select 1 from pg_roles where rolname = :'role') \gexec
select format('alter role %I with login nosuperuser nocreatedb nocreaterole noinherit noreplication nobypassrls connection limit 8', :'role') \gexec
select format('alter role %I password %L', :'role', :'pw') where :'pw' <> '' \gexec
select format('alter role %I set statement_timeout = %L', :'role', '5s') \gexec
select format('alter role %I set search_path = %L', :'role', 'pg_catalog') \gexec
revoke all on schema share from public;
revoke execute on all functions in schema share from public;
select format('grant usage on schema public to %I', pg_get_userbyid(nspowner)) from pg_namespace where nspname = 'share' \gexec
revoke usage on schema public from public;
select format('alter default privileges for role %I revoke execute on functions from public', pg_get_userbyid(nspowner)) from pg_namespace where nspname = 'share' \gexec
-- 그 전에 있던 함수도 거둔다(마이그레이션 103 과 같은 거름). 새로 깐 DB 는 함수 파일이 마이그레이션 뒤에 만든 함수가 있어서 여기서도 한다
select format('revoke execute on function %s from public', p.oid::regprocedure) from pg_proc p join pg_namespace n on n.oid = p.pronamespace
 where p.proowner = (select nspowner from pg_namespace where nspname = 'share')
   and n.nspname <> 'information_schema' and n.nspname not like 'pg\_%'
   and not exists (select 1 from pg_depend d where d.classid = 'pg_proc'::regclass and d.objid = p.oid and d.deptype = 'e') \gexec
select format('grant usage on schema share to %I', :'role') \gexec
select format('grant execute on function share.view(text), share.image(text, integer), share.submit(text, jsonb) to %I', :'role') \gexec
