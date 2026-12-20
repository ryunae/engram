CREATE OR REPLACE FUNCTION core.name_holders(p_names jsonb)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 이 이름들을 이름표(core.aliases)에서 이미 쓰는 행. 이름이 겹쳐 못 만든 쪽(alias_taken)에 후보로 돌려준다:
  -- 「있는 것을 그대로 씀」과 「다른 이름으로」 가운데 고르게. 같은 이름(core.norm_name)만 보고 비슷한 이름은 안 본다.
  select coalesce(jsonb_agg(jsonb_build_object('id', i.id, 'name', i.title, 'kind', i.kind, 'subkind', i.subkind) order by i.id), '[]')
    from core.items i
   where i.id in (select a.item_id from core.aliases a, jsonb_array_elements_text(p_names) n
                   where core.norm_name(a.alias) = core.norm_name(n))
$function$;
