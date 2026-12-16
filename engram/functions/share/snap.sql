-- 링크 p_link 의 사본을 노트 p_item 의 지금 제목·본문·그림으로 바꾼다(share.create·share.refresh·share.auto·share.auto_sync 가 부른다).
-- 본문이 가리키는 그림(/img/<번호>)을 나온 차례로 1, 2, … 번 사본으로 옮기고 본문의 주소를 /share-img/<순번> 으로 바꾼다.
-- 원본 그림이 없는 번호도 순번을 받는다(원본 번호를 밖에 보이지 않는다). 사본 줄만 없어 그 자리는 깨진 그림으로 보인다.
-- 지금 사본 그림의 (순번, 원본 번호 src)가 새로 뜰 것과 같으면 그림 줄은 건드리지 않는다(저장마다 바이트를 다시 쓰지 않게).
-- src 가 없는 옛 사본(102 전)은 늘 다시 쓴다(본문에서 그림이 다 빠졌을 때도 지워지게).
-- core.images 는 내용 해시로 번호가 정해져 같은 번호면 같은 그림이다. 본문 주소 바꾸기는 그림을 건너뛰어도 늘 한다.
CREATE OR REPLACE FUNCTION share.snap(p_link bigint, p_item bigint)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare
  it      core.items;
  v_body  text;
  v_ids   bigint[];
  v_n     integer;
begin
  select * into strict it from core.items where id = p_item;
  v_body := it.body;
  select coalesce(array_agg(m.id order by m.first), '{}') into v_ids
    from (select x[1]::bigint as id, min(ord) as first
            from regexp_matches(it.body, '/img/([0-9]{1,18})(?![0-9])', 'g') with ordinality r(x, ord)
           group by 1) m;
  if cardinality(v_ids) > 50 then raise exception 'kb_reject:share_too_many_images'; end if;
  if exists (select 1
               from (select u.n::integer as n, u.id from unnest(v_ids) with ordinality u(id, n)
                      where exists (select 1 from core.images i where i.id = u.id)) w
               full join (select g.n, g.src from share.images g where g.link_id = p_link) g using (n)
              where g.src is null or g.src is distinct from w.id) then
    delete from share.images where link_id = p_link;
    insert into share.images (link_id, n, mime, bytes, src)
    select p_link, u.n, i.mime, i.bytes, i.id from unnest(v_ids) with ordinality u(id, n) join core.images i on i.id = u.id;
  end if;
  for v_n in 1 .. cardinality(v_ids) loop
    v_body := regexp_replace(v_body, '/img/' || v_ids[v_n] || '(?![0-9])', '/share-img/' || v_n, 'g');
  end loop;
  update share.links set title = it.title, body = v_body, item_version = it.version where id = p_link;
end $function$;
