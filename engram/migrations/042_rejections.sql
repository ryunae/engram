-- 거절 장부. API 가 쓰기(POST·PUT)를 4xx 로 거절하면 누가·언제·무엇에·왜만 남긴다. 본문과 값은 남기지 않는다.
-- 이름표는 설정에 있는 것만, 이유는 오류 코드(`version_conflict` 같은)만, 비밀값이면 규칙 이름만 온다.
-- 고치기는 막고(덧붙이기만), 90일이 지난 줄은 남길 때 지운다.
create table ops.rejections (
  id     bigint generated always as identity primary key,
  at     timestamptz not null default now(),
  actor  text,
  method text not null,
  path   text not null,
  status integer not null,
  reason text not null,
  rule   text
);
create index rejections_at on ops.rejections (at);

create trigger rejections_append_only before update on ops.rejections
  for each row execute function core.reject('history_append_only');

-- 정본 호스트가 아니거나 읽기 전용이면 다른 쓰기처럼 거절된다. API 는 그 실패를 버린다.
create function ops.note_rejection(p_self_host text, p_epoch integer, p_actor text, p_method text, p_path text,
                                   p_status integer, p_reason text, p_rule text) returns void
language plpgsql as $$
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  delete from ops.rejections where at < now() - interval '90 days';
  insert into ops.rejections (actor, method, path, status, reason, rule)
  values (p_actor, p_method, p_path, p_status, p_reason, p_rule);
end $$;

-- 지난 p_days 일. 이유·이름표별 수와 최근 20줄.
create function ops.rejection_summary(p_days integer) returns jsonb
language sql stable as $$
  with r as (select * from ops.rejections where at >= now() - make_interval(days => p_days))
  select jsonb_build_object(
    'days', p_days,
    'total', (select count(*) from r),
    'by', (select coalesce(jsonb_agg(jsonb_build_object('reason', reason, 'actor', actor, 'n', n) order by n desc, reason, actor), '[]')
             from (select reason, actor, count(*) as n from r group by reason, actor) g),
    'recent', (select coalesce(jsonb_agg(jsonb_build_object('at', to_char(at at time zone core.tz(), 'YYYY-MM-DD"T"HH24:MI:SS'),
                                                             'actor', actor, 'method', method, 'path', path,
                                                             'status', status, 'reason', reason, 'rule', rule) order by at desc, id desc), '[]')
                 from (select * from r order by at desc, id desc limit 20) x)
  );
$$;
