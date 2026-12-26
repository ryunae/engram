-- 별 이름 바꾸기(새 화면 별 판, 2026-12-26). 주인 쓰기(engram.owner)만 한다. 봇은 제안만 한다(화면이 막는다).
-- 새 이름은 core.star_name_ok(키보드 글자, 가운뎃점 안 됨)를 지켜야 하고, 이름표는 프로젝트·영역·사람이 같이 쓰므로
-- 다른 곳이 쓰는 이름이면 alias_taken 이다(core.claim_alias). 옛 이름은 별칭으로 남아 옛 이름으로도 찾힌다.
-- 바꾸기 하나는 묶음(core.change_sets) 하나라 알림과 묶음 화면에서 되돌린다(이름이 돌아오고 새 이름 별칭은 떨어진다).
-- 봇 묶음이 만든 별이나 이름을 바꾼 별을 사람이 다시 바꾸면, 그 봇 묶음을 되돌려도 사람이 정한 이름은 그대로다
-- (core.set_revert 가 그 칸을 kept 로 남긴다). 노션 영역 페이지 이름은 바꾸지 않는다(동기화는 페이지 번호로 짝을 짓는다).
CREATE OR REPLACE FUNCTION core.star_rename(p_self_host text, p_epoch integer, p_actor text, p_star bigint, p_name text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_name text := btrim(coalesce(p_name, '')); it core.items; v_set bigint; s core.change_sets; v_parent jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  if current_setting('engram.owner', true) is distinct from 'on' then raise exception 'kb_reject:not_owner'; end if;
  select * into it from core.items where id = p_star and kind = 'project' and subkind = 'area';
  if not found then raise exception 'kb_reject:not_found'; end if;
  if not core.star_name_ok(v_name) then raise exception 'kb_reject:bad_star_name'; end if;
  if it.title = v_name then raise exception 'kb_reject:same_name'; end if;
  insert into core.change_sets (actor, why, source)
  values (p_actor, left(format('''%s'' 이름 바꾸기: ''%s''', it.title, v_name), 500), '별 이름 바꾸기')
  returning id into v_set;
  perform set_config('engram.owner_set', v_set::text, true);
  perform core.update_item(p_self_host, p_epoch, p_actor, it.id, it.version, jsonb_build_object('title', v_name), null, null, null, 'user');
  perform set_config('engram.owner_set', '', true);
  select jsonb_build_object('id', b.id, 'name', b.title) into v_parent
    from core.links l join core.items b on b.id = l.to_id and b.subkind = 'area'
   where l.from_id = p_star and l.kind = 'parent' order by l.id limit 1;
  select * into s from core.change_sets where id = v_set;
  return jsonb_build_object('set', core.set_head(to_jsonb(s)),
                            'star', jsonb_build_object('id', it.id, 'name', v_name, 'old', it.title, 'parent', v_parent));
end $function$;
