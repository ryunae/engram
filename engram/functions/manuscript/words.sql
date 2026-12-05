CREATE OR REPLACE FUNCTION manuscript.words(p text)
 RETURNS integer
 LANGUAGE sql
 IMMUTABLE
AS $function$ select count(*)::integer from regexp_split_to_table(p, '\s+') w where w <> '' $function$;
