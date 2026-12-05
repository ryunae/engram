-- 070: 스냅샷 이름 바꾸기. 함수 하나만 더한다. 표와 있던 데이터는 그대로다.
-- 이름(label)만 바꾼다. 스냅샷의 제목·본문·메모·남긴 사람·시각은 건드리지 않고, 글(core.items)도 바뀌지 않는다.
-- 빈 이름(null 이나 '')이면 이름 없는 스냅샷이 된다. 이름은 200자까지다.
-- 스냅샷이 없으면 not_found, 그 글이 원고 글이 아니면 not_manuscript 다. 결과는 manuscript.snapshot_head 모양이다.
create function manuscript.snapshot_rename(p_self_host text, p_epoch integer, p_actor text, p_snapshot bigint, p_label text) returns jsonb
language plpgsql as $$
declare s manuscript.snapshots;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if char_length(coalesce(p_label, '')) > 200 then raise exception 'kb_reject:invalid_change'; end if;
  select * into s from manuscript.snapshots where id = p_snapshot for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  perform manuscript.note(s.item_id, true);
  update manuscript.snapshots set label = coalesce(p_label, '') where id = p_snapshot returning * into s;
  return manuscript.snapshot_head(s);
end $$;
