-- 032: 노트가 생기거나 제목이 바뀌면 그 이름을 [[ ]] 로 쓴 기존 글의 연결을 다시 맞춘다.
-- 지금까지는 대상이 없을 때 쓴 [[이름]] 은 그 글을 다시 저장해야 이어졌다.
-- ponytail: 항목이 생길 때마다 본문을 훑는다. 노트 수십만이면 pgroonga 색인으로 바꾼다.
create function core.relink_refs() returns trigger
language plpgsql as $$
begin
  if current_setting('engram.no_names', true) = 'on' or (tg_op = 'UPDATE' and new.title = old.title) then
    return null;
  end if;
  perform core.sync_mentions(i.id, i.body, new.created_by, now())
     from core.items i
    where i.id <> new.id
      and (strpos(i.body, '[[' || new.title) > 0 or (tg_op = 'UPDATE' and strpos(i.body, '[[' || old.title) > 0));
  return null;
end $$;

create trigger items_relink_refs after insert or update of title on core.items
  for each row execute function core.relink_refs();
