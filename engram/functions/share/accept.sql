-- 받은 줄을 노트의 표에 넣는다(소유자만, API 가 확인). 받은 줄이 core 로 넘어가는 단 하나의 길이다.
-- 한 트랜잭션에서 줄을 마크다운 표 줄로 만들어 노트 본문을 고치고(core.update_item, 판 번호 검사) 함에서 지운다. 실패하면 아무것도 안 바뀐다.
-- p_row_ids 가 null 이면 그 링크의 받은 줄 전부. 넣을 곳은 본문에서 머리 줄이 칸 이름과 같은 첫 표의 끝이고, 그런 표가 없으면 본문 끝에 새 표를 만든다.
-- 바깥 글은 힘을 뺀다: 세로줄·[[ ]]·@·링크·그림·강조 기호 앞에 \ 를 붙이고 줄 바꿈은 빈칸으로 바꿔, 노트에서 연결이나 멘션으로 살아나지 않게 한다.
-- 읽는 링크의 의견도 같은 길이다(칸이 「의견」 하나인 표). 노트에 넣은 의견은 다시 내보내면 링크의 글에도 보인다.
-- 노트에는 「바깥에서 받음」 태그가 붙는다. 비밀값 거르개는 API 가 줄을 먼저 읽어 돌린 뒤 이 함수를 부른다.
-- ponytail: 코드 울타리(```) 안의 표와 \| 가 든 머리 줄은 가리지 않는다. 그런 노트에서 엉뚱한 곳에 들어가면 울타리를 건너뛰게 고친다.
CREATE OR REPLACE FUNCTION share.accept(p_self_host text, p_epoch integer, p_actor text, p_link_id bigint, p_row_ids bigint[], p_expected_version integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  l share.links; f share.forms; it core.items;
  v_ids bigint[]; v_new text[]; v_names text[]; v_lines text[]; v_at integer := 0; i integer; v_body text; v_out jsonb;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_expected_version is null then raise exception 'kb_reject:invalid_change'; end if;
  select * into l from share.links where id = p_link_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  select * into f from share.forms where link_id = l.id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  select array_agg(r.id order by r.id),
         array_agg('| ' || (select string_agg(
                      regexp_replace(regexp_replace(regexp_replace(c.v, '\s*[\r\n]+\s*', ' ', 'g'),
                                                    '([\\|\[\]@<`*_~$=!#])', '\\\1', 'g'), '://', ':\\//', 'g'),
                      ' | ' order by c.n) from jsonb_array_elements_text(r.vals) with ordinality c(v, n)) || ' |' order by r.id)
    into v_ids, v_new
    from share.rows r where r.link_id = l.id and (p_row_ids is null or r.id = any (p_row_ids));
  if v_ids is null then raise exception 'kb_reject:share_no_rows'; end if;
  select array_agg(d.def ->> 'name' order by d.n) into v_names from jsonb_array_elements(f.fields) with ordinality d(def, n);
  select * into it from core.items where id = l.item_id;

  v_lines := string_to_array(it.body, E'\n');
  for i in 1 .. coalesce(array_length(v_lines, 1), 0) - 1 loop
    if v_lines[i] ~ '^\s*\|' and v_lines[i + 1] ~ '^\s*\|?\s*:?-+[\s:|-]*$'
       and (select array_agg(btrim(c)) from unnest(string_to_array(regexp_replace(btrim(v_lines[i]), '^\||\|$', '', 'g'), '|')) c) = v_names then
      v_at := i + 1;
      while v_at < array_length(v_lines, 1) and v_lines[v_at + 1] ~ '^\s*\|' loop v_at := v_at + 1; end loop;
      exit;
    end if;
  end loop;
  if v_at > 0 then
    v_body := array_to_string(v_lines[1:v_at] || v_new || v_lines[v_at + 1:], E'\n');
  else
    v_body := rtrim(it.body, E'\n') || case when btrim(it.body) = '' then '' else E'\n\n' end
              || '| ' || array_to_string(v_names, ' | ') || E' |\n|' || repeat(' --- |', array_length(v_names, 1)) || E'\n'
              || array_to_string(v_new, E'\n');
  end if;
  v_out := core.update_item(p_self_host, p_epoch, p_actor, it.id, p_expected_version,
             jsonb_build_object('body', v_body, 'tags', to_jsonb(array(select distinct t from unnest(it.tags || '{바깥에서 받음}'::text[]) t order by t))),
             null, null, null);
  delete from share.rows where id = any (v_ids);
  return jsonb_build_object('item_id', it.id, 'accepted', array_length(v_ids, 1), 'item', v_out);
end $function$;
