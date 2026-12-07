-- 공유 링크 공개 쪽(engram-share)의 DB 역할. 관리자 계정(이 맥 사용자, 로컬 소켓)으로 한 번 돌린다. 다시 돌려도 된다.
-- 앱 계정(knowledge_app)은 역할을 못 만들어서 마이그레이션이 아니라 여기 둔다.
--   psql -X -v ON_ERROR_STOP=1 -d knowledge -v role=engram_share -v pw="$(cat ~/.secrets/postgres-engram_share.pw)" -f engram/share-role.sql
-- 이 역할은 스키마 share 를 쓰고 share.view·share.image 두 함수만 부를 수 있다. 표는 하나도 못 읽는다.
-- 되돌리기: revoke all on schema share from engram_share; drop owned by engram_share; drop role engram_share;
\set ON_ERROR_STOP on
select format('create role %I login', :'role') where not exists (select 1 from pg_roles where rolname = :'role') \gexec
select format('alter role %I with login nosuperuser nocreatedb nocreaterole noinherit noreplication nobypassrls connection limit 8', :'role') \gexec
select format('alter role %I password %L', :'role', :'pw') where :'pw' <> '' \gexec
select format('alter role %I set statement_timeout = %L', :'role', '5s') \gexec
select format('alter role %I set search_path = %L', :'role', 'pg_catalog') \gexec
revoke all on schema share from public;
revoke execute on all functions in schema share from public;
select format('grant usage on schema share to %I', :'role') \gexec
select format('grant execute on function share.view(text), share.image(text, integer) to %I', :'role') \gexec
