-- 볼트 시절의 빈 표와 그 길을 지운다. 읽는 코드가 없다(옛 /search·/docs·/doc·/notes 는 이미 걷어 냈다).
-- cascade 는 쓰지 않는다. 모르는 것이 기대고 있으면 여기서 멈춘다.
-- kb.folder_authority 만 행이 있을 수 있다(폴더 표시). 읽던 것은 여기서 지우는 함수와 뷰뿐이다.
-- 되돌릴 때: 배포 전 백업에서 되살린다. 표가 비어 있지 않으면 아무것도 지우지 않고 멈춘다.
do $$
begin
  if exists (select 1 from mirror.files) or exists (select 1 from mirror.sections) or exists (select 1 from mirror.entities)
     or exists (select 1 from notes.notes) or exists (select 1 from notes.note_versions)
     or exists (select 1 from ops.ask_log) or exists (select 1 from ops.feedback) or exists (select 1 from ops.weights) then
    raise exception 'legacy_tables_not_empty';
  end if;
end $$;

drop function search.find(text, integer);
drop view search.docs;
drop function mirror.apply_scan(text, integer, text[]);
drop function mirror.retire_folder(text, integer, text);
drop function notes.create_note(text, integer, text, text, text, text, boolean, text, text);
drop function notes.cas_update(text, integer, text, integer, text, text, text);
drop function notes.assert_folder_db(text);
drop table mirror.sections, mirror.entities, mirror.files;
drop table notes.note_versions, notes.notes;
drop function notes.forbid_history_change();
drop schema mirror;
drop schema notes;
drop table ops.feedback, ops.weights, ops.ask_log;
drop table kb.folder_authority;
