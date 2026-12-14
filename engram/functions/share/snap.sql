-- 링크 p_link 의 사본을 노트 p_item 의 지금 제목·본문·그림으로 바꾼다(share.create·share.refresh 가 부른다).
-- 본문이 가리키는 그림(/img/<번호>)을 나온 차례로 1, 2, … 번 사본으로 옮기고 본문의 주소를 /share-img/<순번> 으로 바꾼다.
CREATE OR REPLACE FUNCTION share.snap(p_link bigint, p_item bigint)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare
  it      core.items;
  v_body  text;
  v_n     integer := 0;
  v_img   record;
begin
  select * into strict it from core.items where id = p_item;
  v_body := it.body;
  delete from share.images where link_id = p_link;
  for v_img in
    select m.id, min(m.ord) as first
      from (select x[1]::bigint as id, ord
              from regexp_matches(it.body, '/img/([0-9]{1,18})(?![0-9])', 'g') with ordinality r(x, ord)) m
     group by m.id order by first
  loop
    v_n := v_n + 1;
    if v_n > 50 then raise exception 'kb_reject:share_too_many_images'; end if;
    insert into share.images (link_id, n, mime, bytes)
    select p_link, v_n, i.mime, i.bytes from core.images i where i.id = v_img.id;
    -- 원본 그림이 없으면 사본도 없다. 그 자리는 깨진 그림으로 보인다
    v_body := regexp_replace(v_body, '/img/' || v_img.id || '(?![0-9])', '/share-img/' || v_n, 'g');
  end loop;
  update share.links set title = it.title, body = v_body, item_version = it.version where id = p_link;
end $function$;
