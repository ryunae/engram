CREATE OR REPLACE FUNCTION ops.note_find_time(p_self_host text, p_epoch integer, p_ms integer, p_sql_ms integer, p_rank_ms integer)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  delete from ops.find_times where at < now() - interval '30 days';
  insert into ops.find_times (ms, sql_ms, rank_ms) values (p_ms, p_sql_ms, p_rank_ms);
end $function$;
