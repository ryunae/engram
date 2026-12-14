-- 099: 받는 링크를 틀에 잇기. share.forms.type 이 있으면 그 받는 링크의 받은 줄은 노트의 표가 아니라 그 틀의 항목이 된다(share.accept).
-- 칸 정의(fields)는 링크를 만들 때 틀의 칸에서 떠 둔다(share.form_create_for_type). 공개 역할이 부르는 함수는 그대로다(share.submit 은 fields 만 본다).
-- 틀 이름은 묶지 않는다(외래 키 없음). 틀이 없어졌거나 칸이 바뀌어 안 맞는 줄은 넣을 때 거절되어 함에 남는다.
-- 열만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때는 열을 뺀다.

alter table share.forms add column type text;
