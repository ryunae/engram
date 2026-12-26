-- 나눌 것 고르기의 모양(2026-12-26): 객체이고 칸은 name, ids(노트 번호 2000개까지), types·tags(글자 20개까지) 뿐이며
-- ids·types·tags 가운데 하나는 비지 않았다. name 은 따로 core.star_name_ok 가 본다.
CREATE OR REPLACE FUNCTION core.star_pick_ok(p_pick jsonb)
 RETURNS boolean
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select jsonb_typeof(p_pick) = 'object'
     and not exists (select 1 from jsonb_object_keys(p_pick) k where k not in ('name', 'ids', 'types', 'tags'))
     and coalesce(jsonb_typeof(p_pick -> 'ids'), 'array') = 'array'
     and coalesce(jsonb_typeof(p_pick -> 'types'), 'array') = 'array'
     and coalesce(jsonb_typeof(p_pick -> 'tags'), 'array') = 'array'
     and jsonb_array_length(coalesce(p_pick -> 'ids', '[]')) <= 2000
     and jsonb_array_length(coalesce(p_pick -> 'types', '[]')) <= 20
     and jsonb_array_length(coalesce(p_pick -> 'tags', '[]')) <= 20
     and not exists (select 1 from jsonb_array_elements(coalesce(p_pick -> 'ids', '[]')) e(v)
                      where jsonb_typeof(e.v) <> 'number' or (e.v #>> '{}') !~ '^[1-9][0-9]{0,17}$')
     and not exists (select 1 from jsonb_array_elements(coalesce(p_pick -> 'types', '[]') || coalesce(p_pick -> 'tags', '[]')) e(v)
                      where jsonb_typeof(e.v) <> 'string' or btrim(e.v #>> '{}') = '' or char_length(e.v #>> '{}') > 100)
     and jsonb_array_length(coalesce(p_pick -> 'ids', '[]')) + jsonb_array_length(coalesce(p_pick -> 'types', '[]'))
         + jsonb_array_length(coalesce(p_pick -> 'tags', '[]')) > 0
$function$;
