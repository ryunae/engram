CREATE OR REPLACE FUNCTION core.relink_refs()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  old_name text;
begin
  if current_setting('engram.no_names', true) = 'on' or (tg_op = 'UPDATE' and new.title = old.title) then
    return null;
  end if;
  -- 제목을 바꿔도 다른 글의 [[옛 제목]] 은 이 항목을 가리킨다: 옛 제목을 가리키는 글이 있을 때만 옛 제목을 별칭으로 남긴다.
  -- 같은 제목의 다른 항목이 있거나 그 이름이 이미 남의 별칭이면 남기지 않는다(그쪽 링크를 흐리지 않게). 본문은 고치지 않는다
  if tg_op = 'UPDATE' then
    old_name := btrim(normalize(old.title, NFC));
    if coalesce(core.norm_name(old_name), '') <> ''
       and core.norm_name(old_name) is distinct from core.norm_name(new.title)
       and core.norm_name(old_name) not in (core.norm_name('(없음)'), core.norm_name('인박스'))
       and not exists (select 1 from core.items where title = old_name and id <> new.id)
       and exists (select 1 from core.items i, unnest(core.body_refs(i.body)) r(ref)
                    where i.id <> new.id and strpos(i.body, old_name) > 0
                      and old_name in (core.ref_name(r.ref), core.ref_leaf(core.ref_name(r.ref)))) then
      with added as (insert into core.aliases (alias, item_id, created_by) values (old_name, new.id, new.created_by)
                     on conflict ((core.norm_name(alias))) do nothing
                     returning alias)
      insert into core.alias_events (op, alias, item_id, actor) select 'add', alias, new.id, new.created_by from added;
    end if;
  end if;
  perform core.sync_mentions(i.id, i.body, new.created_by, now())
     from core.items i
    where i.id <> new.id
      and (strpos(i.body, '[[' || new.title) > 0 or strpos(i.body, '/' || new.title) > 0
           or (tg_op = 'UPDATE' and (strpos(i.body, '[[' || old.title) > 0 or strpos(i.body, '/' || old.title) > 0)));
  return null;
end $function$;
