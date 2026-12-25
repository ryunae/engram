-- 봇이 제 묶음에 왜(why)와 어디서(source: 대화, PR, 작업판 번호, 예약 작업 이름)를 적는다(마이그레이션 117).
-- p_set 이 없으면 그 이름표의 10분 안 묶음이다. 비운 칸은 그대로 둔다. 되돌린 묶음과 남의 묶음은 못 적는다.
CREATE OR REPLACE FUNCTION core.set_note(p_self_host text, p_epoch integer, p_actor text, p_set bigint, p_why text, p_source text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare s core.change_sets;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_why is null and p_source is null then raise exception 'kb_reject:invalid_change'; end if;
  if (p_why is not null and (btrim(p_why) = '' or char_length(p_why) > 500))
     or (p_source is not null and (btrim(p_source) = '' or char_length(p_source) > 200)) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if p_set is null then
    select * into s from core.change_sets where actor = p_actor and reverted_at is null and last_at > now() - interval '10 minutes'
     order by last_at desc, id desc limit 1 for update;
  else
    select * into s from core.change_sets where id = p_set for update;
  end if;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if s.actor <> p_actor then raise exception 'kb_reject:not_owner'; end if;
  if s.reverted_at is not null then raise exception 'kb_reject:set_reverted'; end if;
  update core.change_sets set why = coalesce(btrim(p_why), why), source = coalesce(btrim(p_source), source)
   where id = s.id returning * into s;
  return core.set_head(to_jsonb(s));
end $function$;
