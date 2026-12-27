CREATE OR REPLACE FUNCTION core.link_read_done(p_self_host text, p_epoch integer, p_module text, p_kind text, p_answer jsonb,
                                               p_status integer, p_error text, p_detail text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 물은 결과를 적는다(API). p_answer 가 있으면 다 읽은 것이라 답을 바꾸고 실패를 지운다.
-- 없으면 실패(p_error, p_detail)만 적고 앞의 답은 그대로 둔다. 돌려주는 것은 core.link_read_get 의 머리(목록 없이).
begin
  perform core.gate(p_self_host, p_epoch);
  if p_answer is not null and jsonb_typeof(p_answer) <> 'object' then
    raise exception 'kb_reject:bad_answer';
  end if;
  insert into core.link_reads (module, kind) values (p_module, p_kind) on conflict do nothing;
  if p_answer is not null then
    update core.link_reads
       set answer = p_answer, read_at = now(), done_at = now(), status = p_status, error = null, detail = null
     where module = p_module and kind = p_kind;
  else
    update core.link_reads
       set done_at = now(), status = p_status, error = left(coalesce(nullif(p_error, ''), 'failed'), 64), detail = left(p_detail, 500)
     where module = p_module and kind = p_kind;
  end if;
  return core.link_read_get(p_module, p_kind, -1);
end $function$;
