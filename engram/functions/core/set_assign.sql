-- 봇 묶음 번호 붙이기(마이그레이션 117). 주인 쓰기(engram.owner)가 아닌 항목 변경과 연결 변경에 묶음 번호를 붙인다.
-- 같은 이름표가 10분 안에 다시 쓰면 그 묶음에 잇고, 아니면 새 묶음을 연다. 한 트랜잭션 안의 쓰기는 같은 묶음이다(engram.set).
-- 붙이지 않는 것: 글 속 언급 연결(본문을 따라 바뀐다), 지우기가 다시 넣는 줄(engram.purge), 되돌리기가 쓰는 줄(engram.set = off).
-- 되돌린 묶음에는 더 잇지 않는다. 쓰기 길을 가리지 않게 트리거로 돈다(API 밖 SQL 도 같다).
-- 주인 쓰기는 묶지 않는다. 다만 주인 길이 묶음을 열어 engram.owner_set 에 적었으면(별 나누기 core.star_split, 2026-12-26)
-- 그 묶음에 넣는다. 그래야 사람이 한 나누기도 묶음 화면과 core.set_revert 로 통째로 되돌린다.
-- 되돌리기가 뗀 연결을 다시 붙일 때는 그 연결을 처음 붙인 묶음을 engram.set_back 에 적는다(별 고치기, 2026-12-26). 그 줄은
-- 그 묶음 것으로 남아, 사람이 고친 것을 되돌린 뒤 봇 묶음을 되돌려도 봇이 붙인 연결이 떨어진다.
CREATE OR REPLACE FUNCTION core.set_assign()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  v_gap constant interval := interval '10 minutes';
  v_cur text := current_setting('engram.set', true);
  v_set bigint; v_back text;
begin
  if new.set_id is not null or current_setting('engram.purge', true) = txid_current()::text then
    return new;
  end if;
  if v_cur = 'off' then
    if tg_table_name = 'link_events' then
      v_back := current_setting('engram.set_back', true);
      if v_back ~ '^[0-9]{1,18}$' then new.set_id := v_back::bigint; end if;
    end if;
    return new;
  end if;
  -- new.kind 는 연결 변경에만 있다. 한 식에 두면 항목 변경에서도 그 칸을 찾다 실패한다
  if tg_table_name = 'link_events' then
    if new.kind = 'mention' then return new; end if;
  end if;
  if current_setting('engram.owner', true) = 'on' then
    v_cur := current_setting('engram.owner_set', true);
    if v_cur ~ '^[0-9]{1,18}$' then
      select s.id into v_set from core.change_sets s where s.id = v_cur::bigint and s.actor = new.actor and s.reverted_at is null;
    end if;
    if v_set is null then return new; end if;
    update core.change_sets set last_at = greatest(last_at, now()), changes = changes + 1 where id = v_set;
    new.set_id := v_set;
    return new;
  end if;
  perform pg_advisory_xact_lock(hashtext('core.change_sets'), hashtext(new.actor));
  if v_cur ~ '^[0-9]{1,18}$' then
    select s.id into v_set from core.change_sets s where s.id = v_cur::bigint and s.actor = new.actor and s.reverted_at is null;
  end if;
  if v_set is null then
    select s.id into v_set from core.change_sets s
     where s.actor = new.actor and s.reverted_at is null and s.last_at > now() - v_gap
     order by s.last_at desc, s.id desc limit 1;
  end if;
  if v_set is null then
    insert into core.change_sets (actor) values (new.actor) returning id into v_set;
  end if;
  update core.change_sets set last_at = greatest(last_at, now()), changes = changes + 1 where id = v_set;
  perform set_config('engram.set', v_set::text, true);
  new.set_id := v_set;
  return new;
end $function$;

-- 트리거는 묶음 표(117)가 있을 때만 단다. 117 앞의 DB 에 함수 파일만 깔면(engram-migrate --functions-only, 옛 판에서 시작하는 시험)
-- 없는 표와 칸을 불러 모든 쓰기가 막힌다. 끝까지 올리면 마이그레이션 뒤에 함수 파일을 깔아 그때 달린다.
drop trigger if exists set_assign on core.item_events;
drop trigger if exists set_assign on core.link_events;
do $$
begin
  if to_regclass('core.change_sets') is not null then
    create trigger set_assign before insert on core.item_events for each row execute function core.set_assign ();
    create trigger set_assign before insert on core.link_events for each row execute function core.set_assign ();
  end if;
end $$;
