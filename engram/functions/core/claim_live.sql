CREATE OR REPLACE FUNCTION core.claim_live(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$ select exists (select 1 from core.claims where item_id = p_id and until > now()) $function$;
