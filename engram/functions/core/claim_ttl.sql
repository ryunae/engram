CREATE OR REPLACE FUNCTION core.claim_ttl()
 RETURNS interval
 LANGUAGE sql
 IMMUTABLE
AS $function$ select interval '2 hours' $function$;
