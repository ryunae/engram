CREATE OR REPLACE FUNCTION manuscript.init(p_self_host text, p_epoch integer, p_actor text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.types where name = '원고') then
    perform core.put_type(p_self_host, p_epoch, p_actor, '원고', 'project', '{project}', '[]', '[
      {"name": "draft_target", "format": "number"}, {"name": "notes", "format": "text"},
      {"name": "episode_target", "format": "number"}, {"name": "daily_target", "format": "number"}]', null);
  end if;
  if not exists (select 1 from core.types where name = manuscript.note_frame()) then
    perform core.put_type(p_self_host, p_epoch, p_actor, manuscript.note_frame(), 'note', '{}', '[]', '[
      {"name": "role", "format": "select", "options": ["scene", "chapter", "folder", "character", "place", "episode", "item", "lore"]},
      {"name": "synopsis", "format": "text"},
      {"name": "label", "format": "select", "options": ["빨강", "주황", "노랑", "초록", "파랑", "보라"]},
      {"name": "scene_status", "format": "select", "options": ["구상", "초고", "수정", "완성"]},
      {"name": "include", "format": "select", "options": ["포함", "제외"]},
      {"name": "notes", "format": "text"},
      {"name": "target_words", "format": "number"},
      {"name": "pov", "format": "text"},
      {"name": "place", "format": "text"},
      {"name": "story_date", "format": "date"},
      {"name": "episode_no", "format": "number"},
      {"name": "target_chars", "format": "number"},
      {"name": "published_at", "format": "date"}]', null);
  end if;
  if not exists (select 1 from core.types where name = manuscript.shelf_frame()) then
    perform core.put_type(p_self_host, p_epoch, p_actor, manuscript.shelf_frame(), 'project', '{project}', '[]', '[
      {"name": "notes", "format": "text"}]', null);
  end if;
  return (select jsonb_build_object('types', jsonb_agg(jsonb_build_object('name', name, 'kind', kind, 'version', version) order by name collate "C"))
            from core.types where name in ('원고', manuscript.note_frame(), manuscript.shelf_frame()));
end $function$;
