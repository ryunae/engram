CREATE OR REPLACE FUNCTION ledger.pin_guard()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 영수증·명세서가 가리키는 파일의 핀은 빼지 못한다. 핀이 있는 파일은 지울 수 없으니(core.file_pins restrict),
  -- 126 에서 뺀 외래 키 대신 이것이 파일을 지킨다
begin
  if old.owner = 'ledger' and (tg_op = 'DELETE' or new.file_id <> old.file_id or new.owner <> old.owner) then
    -- 영수증을 붙이는 중(ledger.receipt_add)이면 끝날 때까지 기다렸다가 본다
    perform pg_advisory_xact_lock(hashtext('ledger.file'), hashtext(old.file_id::text));
    if exists (select 1 from ledger.receipts where file_id = old.file_id)
       or exists (select 1 from ledger.imports where file_id = old.file_id) then
      raise exception 'kb_reject:file_in_use';
    end if;
  end if;
  if tg_op = 'DELETE' then return old; end if;
  return new;
end
$function$;

drop trigger if exists ledger_pin_guard on core.file_pins;
create trigger ledger_pin_guard before update or delete on core.file_pins for each row execute function ledger.pin_guard ();
