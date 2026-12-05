CREATE OR REPLACE FUNCTION manuscript.lay(p_self_host text, p_epoch integer, p_actor text, p_parent bigint, p_ids bigint[])
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  perform manuscript.place(p_self_host, p_epoch, p_actor, x.id, p_parent, x.pos::numeric)
     from unnest(p_ids) with ordinality x(id, pos);
end $function$;
