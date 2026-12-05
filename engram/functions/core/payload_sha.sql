CREATE OR REPLACE FUNCTION core.payload_sha(p jsonb, p_occurred_at text)
 RETURNS text
 LANGUAGE sql
AS $function$
  select encode(sha256(convert_to((p || case when p_occurred_at is null then '{}'
    else jsonb_build_object('occurred_at', extract(epoch from p_occurred_at::timestamptz)) end)::text, 'UTF8')), 'hex')
$function$;
