-- 129: 장부를 코어에서 떼어 낼 준비(E1). 장부 표가 코어 파일 표를 가리키는 외래 키 둘을 뺀다.
-- 파일은 여전히 core.files 에 있고 core.file_pins(owner 'ledger')가 정리에서 지킨다. 영수증이 가리키는 파일의 핀은
-- ledger/pin_guard.sql 의 트리거가 못 빼게 한다(함수 파일이라 --migrate 가 함께 깐다).
-- 옛 실행 파일은 그대로 돈다. 되돌릴 때는 옛 커밋의 함수 파일을 `--functions-only --keep-missing` 으로 다시 깔고,
-- 외래 키가 필요하면 `alter table ledger.receipts add foreign key (file_id) references core.files (id)`(imports 도 같다).

alter table ledger.receipts drop constraint receipts_file_id_fkey;
alter table ledger.imports drop constraint imports_file_id_fkey;
