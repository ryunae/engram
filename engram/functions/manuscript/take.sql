CREATE OR REPLACE FUNCTION manuscript.take(p_actor text, it core.items, p_label text, p_memo text)
 RETURNS manuscript.snapshots
 LANGUAGE sql
AS $function$
  insert into manuscript.snapshots (item_id, actor, label, title, body, memo, item_version)
  values (it.id, p_actor, coalesce(p_label, ''), it.title, it.body, p_memo, it.version)
  returning *
$function$;
