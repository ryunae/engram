-- 128: 틀에 늘 붙는 태그(core.types.tags)와 노트 틀 「일기」.
-- 틀에 태그를 정해 두면 그 틀의 글을 만들거나 틀·태그를 고칠 때 빠진 태그를 DB 가 채운다(core.with_type_tags 를
-- core.create_item, core.update_item 이 부른다). 손으로 붙이는 것을 잊어도, 화면이나 봇이 태그를 빼고 보내도 붙는다.
-- 「일기」는 민감을 정해 둔다. 민감은 바깥 문(remote 읽기), 공유 링크, 리베레토, 다시 보기에서 글을 뺀다.
-- 맥 안에서 read 토큰을 쓰는 봇은 민감 글도 읽는다(전과 같다).
-- 같은 이름의 틀이 이미 있으면 칸은 그대로 두고 태그만 정한다. 이미 있는 글의 태그는 바꾸지 않는다.
-- 되돌릴 때: engram/functions 를 옛 커밋으로 맞춰 --functions-only --keep-missing, 그다음
--   drop function core.with_type_tags(text, jsonb);
--   alter table core.types drop column tags;
--   「일기」 틀은 그 틀로 쓴 글이 하나도 없을 때만 지운다(delete from core.types where name = '일기'). 글이 있으면 틀을 남긴다.
--   이미 붙은 민감 태그는 남는다. 옛 함수에서는 새 글에 저절로 붙지 않을 뿐이다.

alter table core.types add column tags text[] not null default '{}';

with made as (
  insert into core.types (name, kind, props, tags, updated_by)
  values ('일기', 'note', '[
    {"name": "기분", "format": "select", "options": ["평온", "행복", "신남", "성취", "걱정", "슬픔", "분노"]},
    {"name": "하이라이트", "format": "text"}
  ]', '{민감}', 'system')
  on conflict (name) do update set tags = excluded.tags
  returning *)
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props)
  from made
 where not exists (select 1 from core.type_events e where e.name = made.name and e.version = made.version);
