CREATE OR REPLACE FUNCTION search.attached_text(p_body text)
 RETURNS text
 LANGUAGE sql
 STABLE
AS $function$
  -- 본문이 건 첨부(`/file/번호`, `/img/번호`)에서 뽑아 둔 글(search.file_texts)을 본문에 나온 차례로 잇는다. 없으면 빈 글이다.
  -- 모듈이 꽂은 파일(core.file_pins, 장부 영수증)의 글은 붙이지 않는다(그 모듈의 읽기 범위가 있어야 읽는 파일이다).
  -- 노트의 벡터와 발췌가 이 글을 본문 뒤에 붙여 쓴다(search.note_text).
  -- ponytail: 첨부마다 앞 6,000자만 붙인다. 노트를 고칠 때마다 벡터를 다시 만드는데 긴 PDF 가 통째로 붙으면 그때마다 수백 조각이다.
  -- 긴 PDF 의 뒤쪽은 글자 찾기(search.attached_hits)로만 나온다. 뜻 찾기에도 넣으려면 첨부 벡터를 파일마다 따로 둔다
  select case when strpos(p_body, '/file/') = 0 and strpos(p_body, '/img/') = 0 then '' else coalesce((
    select string_agg(E'\n\n' || left(t.text, 6000), '' order by r.pos)
      from (select coalesce(f.sha256, g.sha256) as sha256, min(m.pos) as pos
              from regexp_matches(p_body, '/(file|img)/([0-9]{1,18})(?![0-9])', 'g') with ordinality m(ref, pos)
              left join core.files f on m.ref[1] = 'file' and f.id = m.ref[2]::bigint
                and not exists (select 1 from core.file_pins p where p.file_id = f.id)
              left join core.images g on m.ref[1] = 'img' and g.id = m.ref[2]::bigint
             group by 1) r
      join search.file_texts t on t.sha256 = r.sha256 and t.text <> ''), '') end
$function$;
