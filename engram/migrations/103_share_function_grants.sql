-- 103: 이미 있는 함수의 「누구나 실행」(PUBLIC EXECUTE)을 거둔다.
-- engram/share-role.sql 의 기본 권한(alter default privileges … revoke execute … from public)은 그 뒤에 만든 함수에만 걸린다.
-- 그래서 그 전에 있던 함수는 공유 역할(engram_share)도 EXECUTE 가 참이었다. 스키마 USAGE 가 막혀 부르지는 못했지만 한 겹만 남은 셈이다.
-- 이 계정이 가진 함수만, 확장(vector·pgroonga)이 만든 함수는 빼고 거둔다. 주인(앱 계정)은 권한과 상관없이 부르고,
-- 공유 역할은 share.view·share.image·share.submit 을 따로 받아 그대로 부른다. 함수를 만들거나 바꾸지 않아 옛 실행 파일도 그대로 돈다.
-- 되돌리기: 같은 거름으로 `grant execute on function … to public`.
do $$
declare f regprocedure;
begin
  for f in
    select p.oid::regprocedure from pg_proc p join pg_namespace n on n.oid = p.pronamespace
     where p.proowner = (select oid from pg_roles where rolname = current_user)
       and n.nspname <> 'information_schema' and n.nspname not like 'pg\_%'
       and not exists (select 1 from pg_depend d where d.classid = 'pg_proc'::regclass and d.objid = p.oid and d.deptype = 'e')
  loop
    execute format('revoke execute on function %s from public', f);
  end loop;
end $$;
