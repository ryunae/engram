#!/usr/bin/env python3
"""노션 ↔ 엔그램 동기화. 지금은 1단계(노션 → 엔그램)만 한다. 파이썬 표준 라이브러리만 쓴다.

  notion_sync.py pull --dry-run   노션과 엔그램을 읽기만 하고, 넣고 고칠 개수를 보여 준다
  notion_sync.py pull             노션에서 새로 쓰거나 고친 할 일·노트를 엔그램에 넣는다

노션에는 아무것도 쓰지 않는다. 엔그램에는 API 로만 쓰고, DB 는 읽기 전용으로 읽는다.
같은 글인지는 옮길 때의 짝 기록(notion-map.json), 이 도구의 상태 파일, 엔그램 원문의 source_key(notion:<페이지 id>)로 안다.
source_key 가 엔그램에 남으니 상태 파일을 잃어도 같은 페이지를 두 번 넣지 않는다.

칸마다 지난번에 맞춘 두 값(노션, 엔그램)을 상태 파일에 적어 두고, 그 뒤 어느 쪽이 바뀌었는지 견준다.
  노션만 바뀜 → 엔그램에 쓴다. 엔그램만 바뀜 → 그대로 두고 「보낼 것」으로 센다(노션에 보내는 것은 다음 단계).
  둘 다 다르게 바뀜 → 아무것도 쓰지 않고 보류로 적는다. 두 값이 같아지면 풀린다.
  처음 견주는 글은 노션 값을 따른다. 노션이 비었으면 엔그램 값을 지우지 않는다.
  옮길 때 이미 노션에 있던 글(own 이 false)은 처음에 본문이 달라도 덮지 않고 알리기만 한다.
지운 것은 옮기지 않는다. 엔그램 휴지통에 있는 글은 건너뛴다. 노트의 영역은 더하기만 한다.
글이 걸린 노션 프로젝트가 엔그램에 없으면(짝도 같은 이름도 없으면) 프로젝트를 새로 만든다. 영역은 만들지 않는다.
할 일의 시각은 명료화가 「일정」인 글만 옮긴다(엔그램 할 일에는 시각 칸이 없다).

설정은 옮기기 도구와 같은 ~/engram/config/notion.toml 이고 [sync] 칸이 더 있다:
  since(이 시각 뒤에 고친 것부터. 처음 한 번은 꼭 있어야 한다), url, actor, token_file, state
토큰은 파일에서만 읽고 찍지 않는다. 시험: python3 -m unittest (이 폴더에서).
"""
import argparse
import collections
import datetime as dt
import fcntl
import json
import os
import re
import subprocess
import sys
import tomllib
import unicodedata
import urllib.error
import urllib.request
import zoneinfo

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "notion-migrate"))
import notion_migrate as nm  # noqa: E402

OVERLAP = dt.timedelta(minutes=5)  # 노션의 고친 시각은 분 단위라 앞을 조금 겹쳐 읽는다
PROPS = {"tasks": ("이름", "담당", "완료", "명료화", "날짜", "진행 상태", "결과", "프로젝트"),
         "notes": ("이름", "프로젝트", nm.AREA)}
NO_TITLE = "제목 없음"
STATUS = {"시작 안 함": "계획중", "진행 중": "진행중", "완료": "완료", "중단": "보류"}  # 노션 프로젝트 「상태」 → 엔그램


def pid(s):
    return s.replace("-", "").lower()


# ───────── 노션 블록 → 마크다운(notion_migrate.md_blocks 의 반대) ─────────

CLOSED = {"child_page", "child_database", "unsupported"}  # 안을 읽지 않는 블록
FLAT = {"column_list", "column", "synced_block", "tab"}  # 자식만 펼쳐 적는 블록
SILENT = {"table_of_contents", "breadcrumb"}
LISTS = {"bulleted_list_item", "numbered_list_item", "to_do", "toggle"}
ICON_CALLOUT = {v: k for k, v in reversed(nm.CALLOUT_ICON.items())}


def fetch(api, block_id):
    """블록의 자식들을 끝까지 읽는다. 하위 페이지·DB 안으로는 들어가지 않는다."""
    out = nm.fetch(api, block_id, deep=False)
    for b in out:
        if b.get("has_children") and b["type"] not in CLOSED:
            b[b["type"]]["children"] = fetch(api, b["id"])
    return out


def wrap(s, mark):
    """표시를 글에 바싹 붙인다(앞뒤 빈칸은 밖으로)."""
    core = s.strip()
    if not core:
        return s
    at = s.index(core)
    return s[:at] + mark + core + mark + s[at + len(core):]


def rich_md(rich, name):
    """글 조각들을 마크다운 한 덩이로. name(페이지 id) 이 엔그램 글의 이름을 주면 멘션은 [[이름]] 이 된다."""
    out = []
    for t in rich or []:
        s = t.get("plain_text", t.get("text", {}).get("content", ""))
        a = t.get("annotations") or {}
        if t["type"] == "equation":
            out.append(f"${t['equation']['expression']}$")
            continue
        if t["type"] == "mention" and t["mention"].get("type") == "page":
            ref = name(pid(t["mention"]["page"]["id"]))
            if ref:
                out.append(f"[[{ref}]]")
                continue
        url = t.get("href") or ((t.get("text") or {}).get("link") or {}).get("url")
        if a.get("code") and "`" not in s and "\n" not in s:
            s = f"`{s}`"
        if a.get("bold"):
            s = wrap(s, "**")
        if a.get("italic"):
            s = wrap(s, "*")
        if a.get("strikethrough"):
            s = wrap(s, "~~")
        if url and url.startswith("/"):
            url = "https://app.notion.com" + url
        if url and s.strip() and s.strip() != url:
            s = f"[{s}]({url})"
        out.append(s)
    return "".join(out)


def indent(s, by):
    return "\n".join(by + ln if ln else ln for ln in s.split("\n"))


def block_md(b, name, page_url):
    t = b["type"]
    d = b.get(t) or {}
    s = rich_md(d.get("rich_text"), name)
    kids = d.get("children") or []
    under = blocks_md(kids, name, page_url) if kids and t != "table" else ""
    here = f"{page_url}#{pid(b.get('id', ''))}"
    if t in SILENT:
        return ""
    if t in FLAT:
        return under
    if t.startswith("heading_"):
        return "#" * int(t[-1]) + " " + s.replace("\n", " ") + ("\n\n" + under if under else "") if s.strip() else under
    if t in LISTS:
        mark = {"numbered_list_item": "1. ", "to_do": f"- [{'x' if d.get('checked') else ' '}] "}.get(t, "- ")
        return mark + s.replace("\n", "\n    ") + ("\n" + indent(under, "    ") if under else "")
    if t == "code":
        fence = "`" * max(3, 1 + max((len(m) for m in re.findall(r"`+", s)), default=0))
        code = "".join(r.get("plain_text", r.get("text", {}).get("content", "")) for r in d.get("rich_text") or [])
        lang = d.get("language") or ""
        return f"{fence}{'' if lang == 'plain text' else lang}\n{code}\n{fence}"
    if t in ("quote", "callout"):
        if t == "callout":
            s = f"[!{ICON_CALLOUT.get((d.get('icon') or {}).get('emoji'), 'note')}] {s}"
        return indent_quote(s + ("\n" + under if under else ""))
    if t == "divider":
        return "---"
    if t == "equation":
        return f"$$\n{d.get('expression', '')}\n$$"
    if t == "table":
        lines = ["| " + " | ".join(rich_md(c, name).replace("|", "\\|").replace("\n", " ") for c in k["table_row"]["cells"]) + " |" for k in kids]
        return "\n".join([lines[0], "|" + "---|" * d["table_width"], *lines[1:]]) if lines else ""
    if t in ("bookmark", "embed", "link_preview"):
        return d.get("url") or ""
    if t in ("image", "video", "file", "pdf", "audio"):  # 노션에 올린 파일 주소는 한 시간이면 죽어서 블록 주소를 적는다
        label = rich_md(d.get("caption"), name).strip() or d.get("name") or {"image": "그림", "video": "영상", "audio": "소리"}.get(t, "파일")
        return f"[{label}]({(d.get('external') or {}).get('url') or here})"
    if t in ("child_page", "child_database"):
        return f"[{d.get('title') or '하위 페이지'}](https://app.notion.com/p/{pid(b['id'])})"
    if "rich_text" in d:  # paragraph, 새로 생긴 글 블록
        return s + ("\n\n" + under if under else "")
    return f"[노션에서 보기]({here})"


def indent_quote(s):
    return "\n".join(("> " + ln).rstrip() for ln in s.split("\n"))


def blocks_md(blocks, name=lambda p: None, page_url=""):
    out, was = "", None
    for b in blocks:
        s = block_md(b, name, page_url)
        if not s.strip():
            continue
        now = b["type"] if b["type"] in LISTS else None
        out += ("" if not out else "\n" if now and was else "\n\n") + s
        was = now
    return out


# ───────── 견줄 값 ─────────

def words(blocks):
    """본문을 견줄 값. [[이름]] 은 노션에서 멘션이 되기도, 글자로 남기도 해서 양쪽에서 뺀다. 빈 본문은 빈 글."""
    s = unicodedata.normalize("NFC", re.sub(r"\[\[[^\]]*\]\]", "", nm.plain(blocks)))
    return nm.sha(s) if s else ""


def body_words(body, title):
    return words(nm.md_blocks(nm.drop_title(body, title)))


def clock(s, zone, tz):
    """노션 날짜 하나 → (날, 시각). 시각이 있으면 tz 의 시각으로 바꾼다."""
    if len(s) == 10:
        return s, None
    t = dt.datetime.fromisoformat(s)
    if t.tzinfo is None:
        t = t.replace(tzinfo=zoneinfo.ZoneInfo(zone or tz))
    t = t.astimezone(zoneinfo.ZoneInfo(tz))
    return t.strftime("%Y-%m-%d"), t.strftime("%H:%M")


def when(date, tz):
    """노션 날짜 칸 → [날, 시작, 끝나는 날, 끝]. 끝나는 날이 같은 날이면 비운다."""
    if not date or not date.get("start"):
        return None
    zone = date.get("time_zone")
    day, start = clock(date["start"], zone, tz)
    last, end = clock(date["end"], zone, tz) if date.get("end") else (None, None)
    return [day, start, None if last == day else last, end]


def raw(page, col):
    v = page["properties"].get(col) or {}
    return v.get(v.get("type"))


def picked(page, col):
    return (raw(page, col) or {}).get("name")


def kind_of(db, page):
    return "note" if db == "notes" else "event" if picked(page, "명료화") == "일정" and raw(page, "날짜") else "task"


def from_notion(page, kind, blocks, tz):
    """노션 페이지의 견줄 값들."""
    out = {"title": " ".join(unicodedata.normalize("NFC", nm.title_of(page)).split()), "body": words(blocks),
           "project": next((pid(r["id"]) for r in raw(page, "프로젝트") or []), None)}
    if kind == "task":
        out["status"] = "done" if raw(page, "완료") else "blocked" if picked(page, "진행 상태") == "보류" else "todo"
        out["day"] = (when(raw(page, "날짜"), tz) or [None])[0]
    if kind == "event":
        out["when"] = when(raw(page, "날짜"), tz)
    return out


def from_engram(it, page_of, tz):
    """엔그램 글의 견줄 값들. 날짜와 프로젝트는 노션 쪽 모양으로 바꿔 견준다."""
    out = {"title": " ".join(unicodedata.normalize("NFC", it["title"]).split()), "body": body_words(it["body"], it["title"]),
           "project": page_of.get(it["project_id"])}
    if it["kind"] == "task":
        out.update(status=it["status"], day=it["day"])
    if it["kind"] == "event":
        out["when"] = when(nm.event_date(it, tz), tz)
    return out


def decide(base, n, e):
    """same / notion(노션만 바뀜) / engram(엔그램만 바뀜) / both. base 는 지난번에 맞춘 [노션 값, 엔그램 값]."""
    if n == e:
        return "same"
    if base is None:
        return "notion" if n else "engram"
    cn, ce = n != base[0], e != base[1]
    return "both" if cn and ce else "notion" if cn else "engram" if ce else "same"


# ───────── 엔그램 ─────────

SQL = {
    "tz": "select to_jsonb(core.tz())",
    "items": """select coalesce(jsonb_agg(jsonb_build_object(
        'id', s.id, 'kind', s.kind, 'type', i.type, 'subkind', i.subkind, 'title', s.title, 'body', s.body, 'status', s.status,
        'day', s.day, 'starts_at', s.starts_at, 'ends_at', s.ends_at, 'end_day', s.end_day, 'tz', s.tz,
        'project_id', s.project_id, 'version', i.version) order by s.id), '[]')
      from core.state_at('infinity') s join core.items i using (id) where s.kind <> 'log'""",
    "areas": "select coalesce(jsonb_agg(jsonb_build_array(from_id, to_id)), '[]') from core.links where kind in ('area', 'parent')",
    "made": """select coalesce(jsonb_object_agg(substr(d.source_key, 8), i.id), '{}')
      from core.documents d join core.items i on i.document_id = d.id where d.actor = :'actor' and d.source_key like 'notion:%'""",
}


def read_engram(db, actor):
    sql = "begin transaction isolation level repeatable read read only;\n"
    sql += "do $$ begin perform set_config('TimeZone', core.tz(), true); end $$;\n"
    sql += "".join(q + ";\n" for q in SQL.values()) + "commit;\n"
    r = subprocess.run(["psql", "-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", "-v", f"actor={actor}", "-d", db], input=sql,
                       capture_output=True, text=True, env={**os.environ, "PGOPTIONS": "-c default_transaction_read_only=on"})
    if r.returncode:
        raise SystemExit(f"엔그램 DB 를 못 읽었어요: {r.stderr.strip()[:500]}")
    return dict(zip(SQL, map(json.loads, r.stdout.splitlines())))


class Rejected(Exception):
    """엔그램이 이 글을 받지 않았다. 다시 보내도 같으므로 노션에서 고칠 때까지 다시 하지 않는다."""


class Engram:
    def __init__(self, url, actor, token):
        self.url, self.actor, self.token = url.rstrip("/"), actor, token

    def call(self, method, path, body):
        req = urllib.request.Request(self.url + path, data=json.dumps({"actor": self.actor, **body}).encode(), method=method, headers={
            "Content-Type": "application/json", **({"Authorization": f"Bearer {self.token}"} if self.token else {})})
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            detail = e.read().decode("utf-8", "replace")[:300]
            if e.code in (401, 403, 423) or "unknown_actor" in detail:  # 어느 글이나 똑같이 막힌다
                raise SystemExit(f"엔그램 {path} → {e.code}: {detail}")
            if e.code >= 500 or "version_conflict" in detail:  # 다음에 다시
                raise OSError(f"{e.code}: {detail}") from None
            raise Rejected(f"{e.code}: {detail}") from None
        except urllib.error.URLError as e:  # 서버가 꺼져 있으면 나머지도 안 된다. 다음에 같은 자리부터 한다
            raise SystemExit(f"엔그램에 못 닿았어요: {e.reason}")


# ───────── 노션 → 엔그램 ─────────

class Pull:
    """한 번 돌리기. eng 가 None 이면 세기만 하고 상태도 바꾸지 않는다."""

    def __init__(self, api, eng, m, state, data, owners, since, projects=None):
        self.api, self.eng, self.state, self.data, self.since = api, eng, state, data, since
        self.tz = data["tz"]
        self.items = {it["id"]: it for it in data["items"]}
        self.item_of, self.page_of, self.own = {}, {}, {}  # 페이지 id → 엔그램 번호, 거꾸로, 옮기기가 만든 페이지인가
        for key, e in m["pages"].items():
            num = key.split(":")[1]
            if num.isdigit():
                self.item_of.setdefault(pid(e["id"]), int(num))
                self.page_of[int(num)] = pid(e["id"])
                self.own[pid(e["id"])] = e.get("own") is not False
        for p, num in [*data["made"].items(), *((p, s["id"]) for p, s in state["pages"].items())]:
            self.item_of[p], self.page_of[num] = num, p
        self.actor_of = {v: k for k, v in reversed({**nm.ACTOR, **owners}.items())}
        self.titles = collections.Counter(self.norm(it["title"]) for it in data["items"])
        self.projects = projects or (lambda: {})  # 노션 프로젝트 페이지 id → 페이지(짝이 없는 것이 나올 때만 읽는다)
        self.areas = collections.defaultdict(set)
        for frm, to in data["areas"]:
            if self.items.get(to, {}).get("subkind") == "area":
                self.areas[frm].add(to)
        self.count, self.report = collections.Counter(), []

    @staticmethod
    def norm(s):
        return unicodedata.normalize("NFC", s).strip().casefold()

    def note(self, what, page, detail=""):
        self.count[what] += 1
        self.report.append({"what": what, "page": page["url"], "title": nm.title_of(page), "detail": detail})

    def name(self, page_id):
        it = self.items.get(self.item_of.get(page_id))
        if not it:
            return None
        t = it["title"].strip()
        return t if t and self.titles[self.norm(t)] == 1 and not re.search(r"[\[\]|#/\n]", t) else f"#{it['id']}"

    def project(self, page_id, page):
        """노션 프로젝트 페이지 → 엔그램 번호. 짝이 없으면 이름이 똑같은 프로젝트 하나를 찾고, 그것도 없으면 만든다. 못 만들면 None."""
        if page_id not in self.item_of:
            self.item_of[page_id] = self.find_project(page_id, page)
        if self.item_of[page_id] is None:
            self.count["프로젝트를 못 이은 글" if self.eng else "새 프로젝트에 이을 글"] += 1
        return self.item_of[page_id]

    def find_project(self, page_id, page):
        there = self.projects().get(page_id)
        title = " ".join(nm.title_of(there).split()) if there else ""
        if not title:
            return self.note("읽을 수 없는 프로젝트", page, page_id)
        found = [it["id"] for it in self.data["items"] if it["kind"] == "project" and self.norm(it["title"]) == self.norm(title)]
        if len(found) > 1:
            return self.note("이름이 같은 프로젝트가 여럿", there, title)
        if found:
            self.page_of.setdefault(found[0], page_id)
            return found[0]
        self.note("새 프로젝트", there)
        if not self.eng:
            return None
        parent = next((n for r in raw(there, nm.AREA) or [] if (n := self.item_of.get(pid(r["id"])))
                       and self.items.get(n, {}).get("subkind") == "area"), None)
        body = {"source_key": f"notion:{page_id}", "name": title, "subkind": "project", "status": STATUS.get(picked(there, "상태"), "진행중")}
        try:
            num = self.eng.call("POST", "/project", {**body, **({"parent": parent} if parent else {})})["project"]["id"]
        except Rejected as x:
            return self.note("엔그램이 받지 않은 프로젝트", there, str(x))
        self.page_of[num] = page_id
        return num

    def one(self, db, page):
        p = pid(page["id"])
        num = self.item_of.get(p)
        if num is None and page["created_time"] < self.since:
            return self.note("짝 없는 옛 노션 글(안 넣음)", page)
        it = self.items.get(num)
        if num is not None and (it is None or it["status"] == "cancelled"):
            return self.note("엔그램에서 지운 글(건너뜀)", page)
        blocks = fetch(self.api, page["id"])
        if it is None:
            num = self.create(db, page, blocks)
        else:
            self.update(it, p, page, blocks)
        if db == "notes":
            self.add_areas(num, page)

    def body(self, page, blocks, kind, typed, title, had=True):
        """엔그램에 넣을 본문. 틀 없는 노트는 첫 줄 「# 제목」이 제목이라 그 줄을 붙인다."""
        md = blocks_md(blocks, self.name, page["url"])
        if kind == "note" and not typed and (had or re.match(r"#[ \t]", md)):
            return f"# {title}\n\n{md}".rstrip()
        return md

    def create(self, db, page, blocks):
        p, kind = pid(page["id"]), kind_of(db, page)
        n = from_notion(page, kind, blocks, self.tz)
        title = n["title"] or NO_TITLE
        body = self.body(page, blocks, kind, None, title)
        it = {"kind": kind, "title": title, "body": body}
        e = {**n, "title": title, "body": body_words(body, title)}
        if n["project"]:
            to = self.project(n["project"], page)
            if to:
                it["project_id"] = to
            else:
                del n["project"]  # 못 넣은 칸은 맞춘 것으로 적지 않는다
        bot = kind == "task" and picked(page, "담당") not in (None, nm.ME)
        if kind == "task":
            it["status"] = n["status"]
            if n["day"]:
                it["day"] = n["day"]
            if bot:
                who = picked(page, "담당")
                it["props"] = {"for": self.actor_of.get(who, who)}
                if re.match(r"https://github\.com/\S+/pull/\d+", raw(page, "결과") or ""):
                    it["props"]["pr"] = raw(page, "결과")
            if (when(raw(page, "날짜"), self.tz) or [None, None])[1]:
                self.note("시각은 못 옮긴 할 일", page)
        if kind == "event":
            it.update({k: v for k, v in zip(("day", "starts_at", "end_day", "ends_at"), n["when"]) if v})
        if self.titles[self.norm(title)]:
            self.note("엔그램에 제목이 같은 글이 이미 있음", page)
        self.note({"task": "새 할 일(봇)" if bot else "새 할 일(나)", "event": "새 일정", "note": "새 노트"}[kind], page)
        if not self.eng:
            return None
        out = self.eng.call("POST", "/capture", {"source_key": f"notion:{p}", "said_by": "bot" if bot else "user", "text": f"{title}\n\n{body}",
                                                 "items": [it], "occurred_at": page["created_time"]})
        num = out["items"][0]["id"]
        self.item_of[p], self.page_of[num] = num, p
        self.items[num] = {"id": num, "title": title, "project_id": it.get("project_id"), "status": "active"}
        self.titles[self.norm(title)] += 1
        self.state["pages"][p] = {"id": num, "base": {f: [n[f], e[f]] for f in n}}
        return num

    def update(self, it, p, page, blocks):
        st = self.state["pages"].get(p) or {"id": it["id"], "base": {}}
        n, e = from_notion(page, it["kind"], blocks, self.tz), from_engram(it, self.page_of, self.tz)
        base, holds, changes, first = dict(st["base"]), {}, {}, not st["base"]
        for f in n:
            what = decide(base.get(f), n[f], e[f])
            if what == "both":
                holds[f] = {"notion": n[f], "engram": e[f]}
                self.note("보류(같은 칸을 양쪽에서 고침)", page, f)
            elif what == "engram" and f in base:
                self.note("노션에 보낼 것(다음 단계)", page, f)
            elif what == "notion" and f == "title" and not n[f]:
                pass
            elif what == "notion" and f == "body" and first and not self.own.get(p, True):
                self.note("본문이 다른 기존 글(그대로 둠)", page)
                base[f] = [n[f], e[f]]
            elif what == "notion":
                new = self.change(f, n, page, it, blocks)
                if new is not None:
                    changes.update(new)
                    base[f] = [n[f], body_words(new["body"], n["title"] or it["title"]) if f == "body" else n[f]]
            else:
                base[f] = [n[f], e[f]]
        if changes:
            self.note("고칠 글", page, ", ".join(sorted(changes)))
        else:
            self.count["그대로"] += 1
        if not self.eng:
            return
        if changes:
            self.eng.call("PUT", "/item", {"id": it["id"], "expected_version": it["version"], "changes": changes,
                                           "said_by": "bot", "whole_body": True})
        self.state["pages"][p] = {"id": it["id"], "base": base, **({"holds": holds} if holds else {})}

    def change(self, f, n, page, it, blocks):
        """노션에서 바뀐 칸 하나를 엔그램의 바꿀 값으로. 넣을 수 없으면 None."""
        v = n[f]
        if f == "project":
            to = self.project(v, page) if v else None
            return {"project_id": to} if to or not v else None
        if f == "body":
            had = bool(re.match(r"#[ \t]", it["body"]))
            title = n["title"] or it["title"]
            return {"body": self.body(page, blocks, it["kind"], it["type"], title, had)}
        if f == "when":
            if not v:  # 일정은 날이 꼭 있어야 한다
                self.note("날짜를 지운 일정(그대로 둠)", page)
                return None
            local = when(raw(page, "날짜"), it["tz"] or self.tz)
            return dict(zip(("day", "starts_at", "end_day", "ends_at"), local))
        return {f: v}

    def add_areas(self, num, page):
        """노션 노트의 영역 가운데 엔그램 노트에 없는 것을 잇는다. 프로젝트를 거쳐 이미 걸린 영역은 뺀다."""
        it = self.items.get(num) or {}
        have = {self.page_of.get(a) for a in self.areas[num] | self.areas[it.get("project_id")]}
        for r in raw(page, nm.AREA) or []:
            to = self.item_of.get(pid(r["id"]))
            if self.items.get(to, {}).get("subkind") != "area":
                self.note("엔그램에 없는 영역", page, pid(r["id"]))
            elif pid(r["id"]) not in have:
                self.count["이을 영역"] += 1
                if self.eng:
                    self.eng.call("POST", "/link", {"from": num, "to": to, "kind": "area", "props": {}})

    def run(self, pages):
        """[(db, 페이지)] 를 하나씩. 돌려주는 것: 다음에 다시 할 페이지 id 들."""
        again = []
        for db, page in pages:
            try:
                self.one(db, page)
            except Rejected as x:
                self.note("엔그램이 받지 않음", page, str(x))
            except (OSError, Failed) as x:
                self.note("실패(다음에 다시)", page, str(x))
                again.append([db, page["id"]])
        return again


class Failed(Exception):
    """노션 요청 하나의 실패. 옮기기 도구는 SystemExit 로 멈추지만 여기서는 그 글만 미룬다."""


class Notion(nm.Notion):
    """읽기만 하는 노션. 쓰는 요청은 보내지 않고 멈춘다."""

    def call(self, method, path, body=None):
        if not (method == "GET" or method == "POST" and path.split("?")[0].endswith("/query")):
            raise RuntimeError(f"읽기만 해요: {method} {path}")
        try:
            return super().call(method, path, body)
        except SystemExit as x:
            raise Failed(str(x)) from None


def changed(api, m, since, retry):
    """since 뒤에 고친 페이지와 지난번에 못 한 페이지. 오래 고치지 않은 것부터."""
    out, seen = [], set()
    for db, props in PROPS.items():
        flt = {"timestamp": "last_edited_time", "last_edited_time": {"on_or_after": since}}
        for page in nm.rows(api, m["dbs"][db]["ds"], *props, filter=flt):
            if pid(page["id"]) not in seen:
                seen.add(pid(page["id"]))
                out.append((db, page))
    for db, page_id in retry:
        if pid(page_id) not in seen:
            page = api.call("GET", f"/v1/pages/{page_id}")
            if not page.get("in_trash"):
                out.append((db, page))
    return sorted(out, key=lambda x: x[1]["last_edited_time"])


def load_state(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return {"cursor": None, "pages": {}, "retry": []}
    except json.JSONDecodeError as e:
        raise SystemExit(f"상태 파일 {path} 이 깨졌어요({e}). 백업에서 되살려요")


def read_file(path):
    try:
        with open(os.path.expanduser(path), encoding="utf-8") as f:
            return f.read().strip() or None
    except FileNotFoundError:
        return None


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("command", choices=["pull"])
    ap.add_argument("--config", default=f"{nm.HOME}/config/notion.toml")
    ap.add_argument("--dry-run", action="store_true", help="읽기만 하고 개수를 보여 준다")
    a = ap.parse_args(argv)
    with open(a.config, "rb") as f:
        conf = tomllib.load(f)
    sync = conf.get("sync") or {}
    path = os.path.expanduser(sync.get("state") or f"{nm.HOME}/state/notion-sync.json")
    lock = os.open(path + ".lock", os.O_WRONLY | os.O_CREAT, 0o600)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        print("앞의 동기화가 아직 돌고 있어요")
        return 0
    first = sync.get("since")
    if not first:
        raise SystemExit("설정 [sync] 의 since 가 없어요(이 시각 뒤에 고친 것부터 가져와요)")
    first = dt.datetime.fromisoformat(str(first))
    if first.tzinfo is None:
        raise SystemExit("since 에 시간대를 붙여요(예: 2026-01-31T09:00:00+09:00)")
    iso = lambda t: t.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
    map_path = os.path.expanduser(conf.get("map") or f"{nm.HOME}/state/notion-map.json")
    m = nm.load_map(map_path)
    if set(PROPS) - set(m["dbs"]) or "projects" not in m["dbs"]:
        raise SystemExit(f"짝 파일 {map_path} 에 DB 가 없어요. 같은 글을 두 번 넣지 않게 멈춰요")
    tok = read_file(conf.get("token_file") or f"{nm.HOME}/config/notion-token")
    if not tok:
        raise SystemExit("노션 토큰 파일이 없어요")
    api, state = Notion(token=tok), load_state(path)
    started = dt.datetime.now(dt.timezone.utc)
    try:
        pages = changed(api, m, state["cursor"] or iso(first), state["retry"])
    except Failed as x:
        raise SystemExit(str(x))
    if not pages:
        print("바뀐 것이 없어요")
    actor = sync.get("actor") or "notion-sync"
    data = read_engram(conf.get("db") or "knowledge", actor) if pages else {"tz": "UTC", "items": [], "areas": [], "made": {}}
    eng = None if a.dry_run else Engram(sync.get("url") or "http://127.0.0.1:8765", actor,
                                        read_file(sync.get("token_file") or f"{nm.HOME}/state/tokens/{actor}"))
    cache = {}

    def projects():
        if not cache:
            cache.update({pid(r["id"]): r for r in nm.rows(api, m["dbs"]["projects"]["ds"], "이름", "상태", nm.AREA)})
        return cache

    pull = Pull(api, eng, m, state, data, conf.get("owners", {}), iso(first), projects)
    again = []
    for one in pages:  # 하나 넣을 때마다 적어, 멈춰도 넣은 것까지는 남는다
        again += pull.run([one])
        if eng:
            nm.save_map(path, state)
    if eng:
        state.update(cursor=iso(started - OVERLAP), retry=again)
        nm.save_map(path, state)
    if pages:
        nm.save_map(os.path.join(os.path.dirname(path), "notion-sync-report.json"), {"at": iso(started), "dry_run": a.dry_run, "rows": pull.report})
    print(f"노션에서 읽은 글 {len(pages)}" + (" (세기만 했어요. 아무것도 쓰지 않았어요)" if a.dry_run else ""))
    for what, n in sorted(pull.count.items()):
        print(f"{what} {n}")
    return 1 if again else 0


if __name__ == "__main__":
    raise SystemExit(main())
