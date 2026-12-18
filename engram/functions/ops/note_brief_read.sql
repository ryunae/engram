-- 시작 안내 읽기 한 번. 그날(core.tz) 줄이 있으면 횟수를 늘리고 마지막 시각을 고친다. 90일 넘은 줄은 지운다.
CREATE OR REPLACE FUNCTION ops.note_brief_read(p_self_host text, p_epoch integer, p_actor text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
declare
  today date := (now() at time zone core.tz())::date;
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  delete from ops.brief_reads where day < today - 90;
  insert into ops.brief_reads (actor, day) values (p_actor, today)
  on conflict (actor, day) do update set n = ops.brief_reads.n + 1, last_at = now();
end $function$;
