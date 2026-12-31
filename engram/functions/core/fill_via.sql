CREATE OR REPLACE FUNCTION core.fill_via()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare v jsonb := nullif(current_setting('engram.via', true), '')::jsonb;
  v_item text := nullif(current_setting('engram.work_item_id', true), '');
  v_op text := nullif(current_setting('engram.work_op', true), '');
begin
  if v is null then new.via := 'direct';
  else
    new.via := 'gateway';
    new.via_agent_id := v ->> 'agent_id';
    new.via_id_source := v ->> 'id_source';
    new.on_behalf_of := v ->> 'on_behalf_of';
  end if;
  -- 작업판 원문만 채운다. 다른 넣기는 설정을 비워 두므로 칸이 null 이다.
  if v_item is not null then new.work_item_id := v_item::bigint; end if;
  if v_op is not null then new.work_op := v_op; end if;
  return new;
end $function$;
