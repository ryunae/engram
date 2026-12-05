-- 029: 캔버스에서 사람이 끌어 옮긴 구역 자리. 프로젝트나 영역 하나에 한 줄이고, 카드 자리는 저장하지 않는다.
-- 줄이 없으면 구역은 자동으로 놓인다. 자리는 구역 열쇠(open, notes, done, own, k<프로젝트 id>)마다 [x, y] 다.
create table core.board_spots (
  root       bigint primary key references core.items (id) on delete cascade,  -- 항목을 지우면(purge) 자리도 지운다
  spots      jsonb not null check (jsonb_typeof(spots) = 'object'),
  updated_by text not null,
  updated_at timestamptz not null default now()
);

create function core.set_board_spots(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_spots jsonb) returns void
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_root and kind = 'project') then
    raise exception 'kb_reject:not_found';
  end if;
  if p_spots = '{}'::jsonb then
    delete from core.board_spots where root = p_root;
  else
    insert into core.board_spots (root, spots, updated_by) values (p_root, p_spots, p_actor)
    on conflict (root) do update set spots = excluded.spots, updated_by = excluded.updated_by, updated_at = now();
  end if;
end $$;
