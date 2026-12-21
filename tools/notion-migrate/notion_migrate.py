#!/usr/bin/env python3
"""엔그램 → 노션 옮기기 도구(한 번 옮기는 용도). 파이썬 표준 라이브러리만 쓴다.
에이전트는 평소 노션 커넥터(MCP)로 노션을 쓴다. 이 도구만 API 토큰 파일로 노션 API 를 부른다.

  notion_migrate.py schema  [--dry-run | --check]            기존 DB 를 확인하고 새 칸만 더한다(--check 는 읽기만). 켠 새 DB 는 뿌리 아래 만든다
  notion_migrate.py migrate [--kind K] [--limit N] [--ids I] [--dry-run]  엔그램 글을 순서대로 넣고 연결·멘션을 채운다(--ids 면 그 페이지만)
  notion_migrate.py verify  [--kind K]                       DB 마다 수와 무작위 20개 본문을 견준다

뿌리는 설정 root_page_id 의 페이지. 영역·프로젝트·노트·할 일은 기존 DB(설정 [dbs] 의 id)에 넣고, 칸 이름·수식은 바꾸지 않고 새 칸만 더한다.
봇 일도 사람 일과 같은 할 일 DB 에 넣는다(노션 「봇 규칙」 페이지: 담당=봇, 명료화=위임, 프로젝트 연결, 날짜 비움). 끝난 봇 일은 옮기지 않는다.
새 DB(봇 규칙 · 기억, 하루 기록)는 설정 new_dbs 로 켤 때만 뿌리 페이지 아래 만든다. 가계부·AI 일꾼·작업일지는 옮기지 않는다(SKIPPED).

엔그램 DB 는 읽기 전용 트랜잭션으로 psql 한 번에 읽는다. 쓰지 않는다.
--dry-run 은 쓰는 요청을 노션에 보내지 않고 파일(--out)에만 적는다. 짝 기록도 안 바꾼다.
토큰 파일이 있으면 dry-run 도 노션을 읽기만 한다(GET·조회: DB 칸 확인, 기존 영역·프로젝트와 짝 맞추기).
설정은 저장소 밖 ~/engram/config/notion.toml (root_page_id, token_file, [dbs], [match.<db>], [owners], [note_areas], note_areas_file, skip_ids, new_dbs, day_types, recent_days, db, map) 이나 인자로 준다.
토큰은 token_file(기본 ~/engram/config/notion-token)에서만 읽고 찍거나 다른 곳에 쓰지 않는다.
기존 DB 에는 칸을 하나도 더하지 않는다(12/21 결정). 엔그램 번호 ↔ 노션 페이지 id 짝은 ~/engram/state/notion-map.json
하나뿐이고 페이지마다 바로 적는다(멈춘 데서 이어 간다). 다시 돌리면 바뀐 것만 고친다.
짝 파일이 없거나 깨지면 겹쳐 넣지 않게 migrate 가 멈춘다(schema 가 처음 만든다. 잃었으면 백업에서 되살린다).
노션 API 판 2026-12-01 (developers.notion.com/reference) 기준. 시험: python3 -m unittest (이 폴더에서).
"""
import argparse
import collections
import difflib
import hashlib
import json
import os
import random
import re
import subprocess
import time
import tomllib
import unicodedata
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.notion.com"
VERSION = "2026-12-01"
HOME = os.path.expanduser("~/engram")
# 노션 한도(reference/request-limits)
TEXT_MAX = 2000  # 글 조각 하나의 글자 수(UTF-16 단위)
ARRAY_MAX = 100  # 블록·글 조각·연결 배열 하나의 길이
RICH_MAX = 40  # 블록 하나의 글 조각 수. 100 까지 되지만 요청 500KB 한도 때문에 낮게 잡는다
BATCH_BLOCKS = 1000  # 요청 하나의 블록 수(자식 포함)
BATCH_BYTES = 400_000  # 요청 하나의 크기(한도 500KB)
DEPTH_MAX = 2  # 요청 하나에 넣을 수 있는 자식 깊이
MIN_GAP = 0.35  # 요청 사이 간격(초). 초당 3번 아래
TEMPLATE_WAIT = 300  # DB 기본 템플릿이 붙기를 기다리는 최대 초. 노션은 템플릿을 뒤에서 따로 붙이고 다 됐다는 신호가 없다
TEMPLATE_GAP = 3  # 템플릿이 붙었는지 다시 읽는 간격(초)


# ───────── 마크다운 → 노션 블록 ─────────

def chunks(s, n=TEXT_MAX):
    """UTF-16 단위로 n 을 넘지 않게 자른다."""
    if len(s) * 2 <= n:
        return [s] if s else []
    out, start, units = [], 0, 0
    for i, ch in enumerate(s):
        u = 2 if ord(ch) > 0xFFFF else 1
        if units + u > n:
            out.append(s[start:i])
            start, units = i, 0
        units += u
    return out + [s[start:]]


def text(content, ann=None, url=None):
    out = []
    for c in chunks(content):
        t = {"type": "text", "text": {"content": c}}
        if url and len(url) <= TEXT_MAX:
            t["text"]["link"] = {"url": url}
        if ann:
            t["annotations"] = dict(ann)
        out.append(t)
    return out


INLINE = re.compile(
    r"(?P<raw>!\[\[[^\]\n]*\]\]|!\[[^\]\n]*\]\([^)\n]*\))"  # 그림·끼워 넣기는 글자 그대로 둔다
    r"|`(?P<code>[^`\n]+)`"
    r"|\[\[(?P<ref>[^\[\]|\n]+?)(?:\\?\|(?P<alias>[^\[\]\n]*))?\]\]"
    r"|\[(?P<label>[^\]\n]+)\]\((?P<url>https?://[^\s)]+)\)"
    r"|\*\*(?P<bold>.+?)\*\*"
    r"|~~(?P<strike>.+?)~~"
    r"|(?<![\w*])\*(?P<em>[^*\s][^*\n]*?)\*(?![\w*])"
    r"|(?P<bare>https?://[^\s<>\]]+)",
    re.S,
)


def inline(s, resolve, ann=None):
    """한 줄 글을 노션 글 조각으로. resolve(이름) 이 페이지 id 를 주면 [[이름]] 은 멘션이 된다."""
    ann = ann or {}
    out, pos = [], 0
    for m in INLINE.finditer(s):
        out += text(s[pos:m.start()], ann)
        pos, g = m.end(), m.groupdict()
        if g["code"] is not None:
            out += text(g["code"], {**ann, "code": True})
        elif g["ref"] is not None:
            page = resolve(g["ref"].strip())
            out += [{"type": "mention", "mention": {"type": "page", "page": {"id": page}}}] if page else text(m.group(), ann)
        elif g["label"] is not None:
            out += text(g["label"], ann, g["url"])
        elif g["bold"] is not None:
            out += inline(g["bold"], resolve, {**ann, "bold": True})
        elif g["strike"] is not None:
            out += inline(g["strike"], resolve, {**ann, "strikethrough": True})
        elif g["em"] is not None:
            out += inline(g["em"], resolve, {**ann, "italic": True})
        elif g["bare"] is not None:
            url = g["bare"].rstrip(".,;:!?)")
            out += text(url, ann, url) + text(g["bare"][len(url):], ann)
        else:
            out += text(m.group(), ann)
    return out + text(s[pos:], ann)


def rich_block(kind, rich, **extra):
    """글 조각이 많으면 같은 종류 블록 여러 개로 나눈다."""
    parts = [rich[i:i + RICH_MAX] for i in range(0, len(rich), RICH_MAX)] or [[]]
    return [{"type": kind, kind: {"rich_text": p, **extra}} for p in parts]


LANGS = set(
    "abap,abc,agda,arduino,ascii art,assembly,bash,basic,bnf,c,c#,c++,clojure,coffeescript,coq,css,dart,dhall,diff,docker,"
    "ebnf,elixir,elm,erlang,f#,flow,fortran,gherkin,glsl,go,graphql,groovy,haskell,hcl,html,idris,java,javascript,json,julia,"
    "kotlin,latex,less,lisp,livescript,llvm ir,lua,makefile,markdown,markup,matlab,mathematica,mermaid,nix,notion formula,"
    "objective-c,ocaml,pascal,perl,php,plain text,powershell,prolog,protobuf,purescript,python,r,racket,reason,ruby,rust,sass,"
    "scala,scheme,scss,shell,smalltalk,solidity,sql,swift,toml,typescript,vb.net,verilog,vhdl,visual basic,webassembly,xml,yaml".split(",")
)
LANG_ALIAS = {"sh": "shell", "zsh": "shell", "console": "shell", "js": "javascript", "ts": "typescript", "py": "python",
              "rs": "rust", "yml": "yaml", "md": "markdown", "dockerfile": "docker", "cpp": "c++", "cs": "c#", "golang": "go"}
FENCE = re.compile(r"^[ \t]*(`{3,}|~{3,})(.*)$")
HEAD = re.compile(r"^(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$")
RULE = re.compile(r"^[ \t]*([-*_])(?:[ \t]*\1){2,}[ \t]*$")
ITEM = re.compile(r"^([ \t]*)(?:[-*+]|(\d+)[.)])[ \t]+(.*)$")
TODO = re.compile(r"^\[([ xX])\][ \t]+(.*)$")
QUOTE = re.compile(r"^[ \t]*>[ \t]?(.*)$")
CALLOUT = re.compile(r"^\[!([A-Za-z-]+)\][+-]?[ \t]*(.*)$")  # 옵시디언 콜아웃 첫 줄: > [!info] 제목
CALLOUT_ICON = {"note": "📝", "info": "ℹ️", "todo": "☑️", "tip": "💡", "hint": "💡", "important": "💡", "success": "✅", "check": "✅",
                "done": "✅", "question": "❓", "help": "❓", "faq": "❓", "warning": "⚠️", "caution": "⚠️", "attention": "⚠️",
                "failure": "❌", "fail": "❌", "missing": "❌", "danger": "❗", "error": "❗", "bug": "🐞", "example": "📌",
                "quote": "💬", "cite": "💬", "abstract": "📋", "summary": "📋", "tldr": "📋"}
TABLE_SEP = re.compile(r"^[ \t]*\|?[ \t]*:?-+:?[ \t]*(\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$")


def cells(line):
    s = line.strip()
    s = s[1:] if s.startswith("|") else s
    s = s[:-1] if s.endswith("|") and not s.endswith("\\|") else s
    return [c.strip() for c in re.split(r"(?<!\\)\|", s)]


def md_blocks(md, resolve=lambda ref: None, depth=DEPTH_MAX):
    """마크다운을 노션 블록 목록으로: 제목, 목록(중첩), 할 일, 인용, 콜아웃, 코드, 표, 가로줄, 문단.
    depth 는 이 블록들 아래 넣을 수 있는 자식 깊이(콜아웃 안은 하나 줄어든다)."""
    lines = md.replace("\r\n", "\n").split("\n")
    out, para, stack = [], [], []  # stack: 열려 있는 목록 항목 (들여쓰기, 블록)

    def flush():
        if para:
            out.extend(rich_block("paragraph", inline("\n".join(para), resolve)))
            para.clear()

    i = 0
    while i < len(lines):
        line = lines[i]
        i += 1
        if not line.strip():
            flush()
            continue
        item = None if RULE.match(line) else ITEM.match(line)
        if item:
            flush()
            body = item[3]
            while i < len(lines) and lines[i][:1] in (" ", "\t") and lines[i].strip() and not ITEM.match(lines[i]) and not FENCE.match(lines[i]):
                body += "\n" + lines[i].strip()  # 들여 쓴 이어지는 줄
                i += 1
            indent = len(item[1].expandtabs(4))
            while stack and stack[-1][0] >= indent:
                stack.pop()
            del stack[depth:]  # 더 깊은 목록은 넣을 수 있는 가장 깊은 단계에 편다
            todo = TODO.match(body)
            if todo:
                made = rich_block("to_do", inline(todo[2], resolve), checked=todo[1] != " ")
            else:
                made = rich_block("numbered_list_item" if item[2] else "bulleted_list_item", inline(body, resolve))
            into = out
            if stack:
                top = stack[-1][1]
                into = top[top["type"]].setdefault("children", [])
                if len(into) >= ARRAY_MAX:  # 자식 배열도 100개까지라, 넘으면 맨 위로 뺀다
                    stack.clear()
                    into = out
            into.extend(made)
            stack.append((indent, made[-1]))
            continue
        stack.clear()
        fence = FENCE.match(line)
        if fence:
            flush()
            code = []
            while i < len(lines):
                end = FENCE.match(lines[i])
                i += 1
                if end and end[1][0] == fence[1][0] and len(end[1]) >= len(fence[1]) and not end[2].strip():
                    break
                code.append(lines[i - 1])
            word = (fence[2].strip().lower().split() or [""])[0]
            lang = LANG_ALIAS.get(word, word)
            out.extend(rich_block("code", text("\n".join(code)), language=lang if lang in LANGS else "plain text"))
        elif HEAD.match(line):
            flush()
            h = HEAD.match(line)
            out.extend(rich_block(f"heading_{min(len(h[1]), 4)}", inline(h[2], resolve)))
        elif RULE.match(line):
            flush()
            out.append({"type": "divider", "divider": {}})
        elif "|" in line and i < len(lines) and "|" in lines[i] and TABLE_SEP.match(lines[i]):
            flush()
            head, rows = cells(line), []
            i += 1
            while i < len(lines) and "|" in lines[i]:
                rows.append(cells(lines[i]))
                i += 1

            def row(r):
                r = (r + [""] * len(head))[:len(head)]
                return {"type": "table_row", "table_row": {"cells": [inline(c.replace("\\|", "|"), resolve) for c in r]}}

            for k in range(0, max(len(rows), 1), ARRAY_MAX - 1):  # 표 하나에 줄 100개까지. 넘으면 머리 줄을 다시 달아 나눈다
                out.append({"type": "table", "table": {"table_width": len(head), "has_column_header": True, "has_row_header": False,
                                                       "children": [row(head)] + [row(r) for r in rows[k:k + ARRAY_MAX - 1]]}})
        elif QUOTE.match(line):
            flush()
            quote = [QUOTE.match(line)[1]]
            while i < len(lines) and QUOTE.match(lines[i]):
                quote.append(QUOTE.match(lines[i])[1])
                i += 1
            call = CALLOUT.match(quote[0]) if depth >= 2 else None  # 콜아웃 안의 콜아웃은 깊이가 모자라 인용으로
            if call:
                head = call[2].strip() or call[1].capitalize()
                kids_ = md_blocks("\n".join(quote[1:]), resolve, depth - 1)
                block = rich_block("callout", inline(head, resolve), icon={"type": "emoji", "emoji": CALLOUT_ICON.get(call[1].lower(), "💡")})
                block[-1]["callout"]["children"] = kids_[:ARRAY_MAX]
                out.extend(block + kids_[ARRAY_MAX:])  # 자식이 100개를 넘으면 나머지는 콜아웃 뒤에
            else:
                out.extend(rich_block("quote", inline("\n".join(quote), resolve)))
        else:
            para.append(line.strip())
    flush()
    return out


def kids(block):
    return block[block["type"]].get("children", [])


def count(block):
    return 1 + sum(count(k) for k in kids(block))


def batches(blocks):
    """요청 하나에 맞게 나눈다: 맨 위 100개, 자식 포함 1000개, 크기 한도.
    ponytail: 블록 하나가 혼자 크기 한도를 넘으면(아주 큰 표) 그대로 보내고 노션이 거절한다. 그때 표를 더 잘게 나눈다."""
    out, cur, n, size = [], [], 0, 0
    for b in blocks:
        bn, bs = count(b), len(json.dumps(b, ensure_ascii=False).encode())
        if cur and (len(cur) >= ARRAY_MAX or n + bn > BATCH_BLOCKS or size + bs > BATCH_BYTES):
            out.append(cur)
            cur, n, size = [], 0, 0
        cur.append(b)
        n, size = n + bn, size + bs
    return out + [cur] if cur else out


def plain(blocks):
    """블록의 글만 이어 붙인다(멘션과 공백은 뺀다). 검증에서 보낸 것과 받은 것을 견줄 때 쓴다."""
    out = []
    for b in blocks:
        d = b.get(b["type"]) or {}
        for rich in d.get("cells") or [d.get("rich_text") or []]:
            out += [t.get("plain_text", t.get("text", {}).get("content", "")) for t in rich if t.get("type") == "text"]
        out.append(plain(d.get("children") or []))
    return re.sub(r"\s+", "", "".join(out))


# ───────── 노션 DB 모양 ─────────
# 뿌리는 설정 root_page_id 의 페이지다. 영역·프로젝트·노트·할 일은 이미 있는 DB 에 넣는다(id 는 설정 [dbs]).
# 이미 있는 DB 의 칸 이름·종류·수식은 바꾸지 않는다.
#   has: 값만 쓰는 기존 칸. 없거나 종류가 다르면 schema 가 멈춘다
#   add: 없을 때만 더하는 새 칸. 같은 이름이 다른 종류로 있으면 멈춘다
# made 인 DB 는 설정 new_dbs 로 켰을 때만 뿌리 아래에 새로 만든다. 사람 할 일과 봇 일은 같은 「할 일」에 담당으로 가른다.

def sel(*names):
    return {"select": {"options": [{"name": n} for n in names]}}


def rel(db):
    """다른 DB 로 가는 한쪽 연결(single_property). 기존 DB 에 맞은편 칸이 생기지 않는다."""
    return ("rel", db)


TITLE, TEXT, DATE, CHECK = {"title": {}}, {"rich_text": {}}, {"date": {}}, {"checkbox": {}}
# 기존 DB 에는 새 칸을 더하지 않는다(add 가 빈다, 12/21 결정). 영역은 새 행도 만들지 않고(link_only) 기존 행에 연결만 한다
DBS = {
    "areas": {"title": "영역 · 자원", "link_only": True, "has": {}, "add": {}},
    "projects": {"title": "프로젝트", "has": {"영역 · 자원": rel("areas"), "상태": "status", "시작일": "date", "종료일": "date"},
                 "add": {}},
    "notes": {"title": "노트", "has": {"영역 · 자원": rel("areas"), "프로젝트": rel("projects"), "연결된 노트": rel("notes")}, "add": {}},
    "tasks": {"title": "할 일", "has": {"프로젝트": rel("projects"), "완료": "checkbox", "명료화": "select", "날짜": "date",
                                     "담당": "select", "진행 상태": "select", "결과": "url"},
              "add": {}},
    "memories": {"title": "봇 규칙 · 기억", "made": True, "add": {
        "제목": TITLE, "종류": sel("공통규칙", "선호", "결정", "함정"), "프로젝트": rel("projects"), "활성": CHECK, "고정": CHECK,
        "다시 볼 날": DATE, "요약": TEXT}},
    "days": {"title": "하루 기록", "made": True, "add": {"제목": TITLE, "날짜": DATE, "아침": TEXT, "점심": TEXT, "저녁": TEXT}},  # 체크 칸은 day_types 틀에서
}
# 옮기지 않는 것(12/21 사용자 결정). 엔그램 백업에만 남는다
SKIPPED = {"가계부": "엔그램 거래는 백업만, 노션 「일일 가계부 입력」이 정본",
           "작업일지": "백업만",
           "AI 일꾼": "러너가 노션 작업판을 보게 바꾸는 일은 따로"}
RECENT_DAYS = 180  # 사람 할 일 중 끝난 것은 이 날수 안에 끝난 것만(설정 recent_days)
# 엔그램 프로젝트 상태 → 노션 「상태」(12/21 결정). 표에 없는 값과 빈칸은 진행 중
PROJECT_STATUS = {"진행중": "진행 중", "운영중": "진행 중", "계획중": "시작 안 함", "완료": "완료", "보류": "중단", "보관": "중단"}
TYPE_AREA = {"원고 글": "글쓰기"}  # 이 틀의 노트는 프로젝트·태그와 상관없이 이 노션 영역에만 잇는다(12/21 결정)
STOPPED = {"engram"}  # 상태를 「중단」으로 두는 프로젝트(엔그램 저장소는 멈춘다, 12/21 결정)
# 엔그램 이름표 → 할 일 「담당」 선택지. 표에 없는 이름(사람, 빈칸 포함)은 「나」. grokbot(개발봇) 처럼 괄호 붙은 이름은 앞부분으로 찾는다.
# 설정 [owners] 가 이 표에 더하거나 덮어쓴다. 경계 검사가 막는 선택지 이름(grokbot 의 것)은 설정에만 둔다
ACTOR = {"claude-code": "클로드코드", "codex": "코덱스", "cursor": "커서", "agy": "안티그래비티", "grok-build": "그록빌드",
         "muse": "뮤즈", "일꾼": "AI Agent"}
ME = "나"
PROGRESS = ("시작 안 함", "진행 중", "확인 필요", "보류")  # 할 일 「진행 상태」
# 기존 상태·선택 칸에 쓰는 값. 그 칸의 선택지에 없으면 schema 가 멈춘다(노션이 새 선택지를 만들지 않게)
OPTIONS = {("projects", "상태"): {*PROJECT_STATUS.values(), "진행 중"}, ("tasks", "명료화"): {"일정", "위임"},
           ("tasks", "진행 상태"): set(PROGRESS)}  # 담당은 owners(data) 의 값 + 나


def owners(data):
    return {**ACTOR, **data.get("owners", {})}


def owner(name, data):
    return owners(data).get((name or "").split("(")[0].strip(), ME)


def active(db, data):
    """이번에 다룰 DB 인가. 새로 만드는 DB 는 설정 new_dbs 에 있을 때만."""
    return not DBS[db].get("made") or db in data.get("new_dbs", ())


def stage(p):
    return 1 if isinstance(p, tuple) else 0


def kind_of(p):
    """칸 정의의 노션 종류."""
    if isinstance(p, str):
        return p
    return "relation" if isinstance(p, tuple) else next(iter(p))


def columns(data):
    """DBS 에 하루 기록 틀의 체크 칸(이름표가 있는 칸)을 더한 것."""
    cols = {db: {**d, "add": dict(d["add"])} for db, d in DBS.items() if active(db, data)}
    if "days" in cols:
        cols["days"]["add"].update({label: CHECK for label in routines(data).values()})
    return cols


def routines(data):
    """하루 기록 틀(설정 day_types)의 이름표 있는 칸: 칸 이름 → 노션 체크 칸 이름."""
    return {p["name"]: p["label"] for t in data.get("day_types", []) for p in (data["types"].get(t) or {}).get("props") or [] if p.get("label")}


def col_target(db, col):
    """그 칸이 가리키는 DB. 연결 칸이 아니면 None."""
    p = DBS[db]["add"].get(col) or DBS[db].get("has", {}).get(col)
    return p[1] if isinstance(p, tuple) and p[0] == "rel" else None


def schema(api, m, save, data, root, ids, check=False):
    """기존 DB 를 짝 기록에 잇고 칸을 모두 확인한 뒤(어긋나면 아무것도 바꾸지 않고 멈춘다), 새 DB 를 만들고 없는 새 칸만 더한다."""
    cols, wrong, have = columns(data), [], {}
    for db, d in cols.items():
        given = ids.get(db)
        if not given and not d.get("made"):
            raise SystemExit(f"설정 [dbs] 에 {db} (「{d['title']}」) id 가 없어요")
        if given and m["dbs"].get(db, {}).get("id") != given:
            got = api.call("GET", f"/v1/databases/{given}")
            m["dbs"][db] = {"id": given, "ds": got["data_sources"][0]["id"]}
            save()

    def same(col, p):
        if col.get("type") != kind_of(p):
            return False
        return kind_of(p) != "relation" or col["relation"].get("data_source_id") == m["dbs"].get(p[1], {}).get("ds")

    for db, d in cols.items():
        if db not in m["dbs"]:
            continue
        have[db] = h = api.call("GET", f"/v1/data_sources/{m['dbs'][db]['ds']}").get("properties") or {} if api.reads else {}
        if not api.reads:
            continue
        wrong += [f"「{d['title']}」 칸 「{n}」: {kind_of(p)} 이어야 하는데 {h[n]['type'] if n in h else '없음'}"
                  for n, p in d.get("has", {}).items() if not (n in h and same(h[n], p))]
        wrong += [f"「{d['title']}」 칸 「{n}」 이 이미 {h[n]['type']} 로 있어요(바라는 것 {kind_of(p)})"
                  for n, p in d["add"].items() if n in h and not same(h[n], p)]
        for (o_db, n), need in [*OPTIONS.items(), (("tasks", "담당"), {*owners(data).values(), ME})]:
            if o_db == db and n in h:
                got = {o["name"] for o in h[n].get(h[n]["type"], {}).get("options", [])}
                wrong += [f"「{d['title']}」 칸 「{n}」 에 선택지 「{x}」 가 없어요" for x in sorted(need - got)]
    if wrong:
        raise SystemExit("기존 DB 는 바꾸지 않고 멈췄어요:\n" + "\n".join(wrong))
    if check:  # 읽기만: 기존 칸은 맞고, 더할 칸과 만들 DB 만 알려 준다
        for db, d in cols.items():
            if db not in m["dbs"]:
                print(f"만들 DB 「{d['title']}」")
            else:
                print(f"「{d['title']}」 맞음. 더할 칸: {', '.join(n for n in d['add'] if n not in have[db]) or '없음'}")
        return

    for db, d in cols.items():
        if db in m["dbs"]:
            continue
        if not root:
            raise SystemExit("뿌리 페이지 id 가 없어요: --root 나 설정의 root_page_id")
        first = {n: p for n, p in d["add"].items() if stage(p) == 0}
        made = api.call("POST", "/v1/databases", {"parent": {"type": "page_id", "page_id": root}, "title": text(d["title"]),
                                                  "initial_data_source": {"properties": first}})
        m["dbs"][db] = {"id": made["id"], "ds": made["data_sources"][0]["id"]}
        have[db] = {n: {"type": kind_of(p)} for n, p in first.items()}
        save()

    for st in range(2):  # 보통 칸 → 연결(대상 DB 가 다 있어야 한다)
        for db, d in cols.items():
            todo = {}
            for name, p in d["add"].items():
                if stage(p) != st or name in have[db]:
                    continue
                if kind_of(p) == "relation":
                    todo[name] = {"relation": {"data_source_id": m["dbs"][p[1]]["ds"], "type": "single_property", "single_property": {}}}
                else:
                    todo[name] = p
            if todo:
                api.call("PATCH", f"/v1/data_sources/{m['dbs'][db]['ds']}", {"properties": todo})


# ───────── 엔그램 읽기(읽기 전용) ─────────

QUERIES = {
    "tz": "select to_jsonb(core.tz())",
    "rules": "select coalesce((select value from core.prefs where name = 'brief_rules'), 'null')",
    "items": """select coalesce(jsonb_agg(jsonb_build_object(
        'id', s.id, 'kind', s.kind, 'type', i.type, 'subkind', i.subkind, 'title', s.title, 'body', s.body, 'tags', s.tags,
        'by', s.created_by, 'at', s.occurred_at, 'status', s.status, 'day', s.day, 'starts_at', s.starts_at, 'ends_at', s.ends_at,
        'end_day', s.end_day, 'tz', s.tz, 'repeat', s.repeat, 'assignee', s.assignee, 'project_id', s.project_id, 'props', i.props,
        'folder', coalesce(i.original_folder, i.source_path),
        'status_at', (select max(e.occurred_at) from core.item_events e where e.item_id = s.id and e.changes_slim ? 'status'),
        'claim', (select jsonb_build_object('at', c.claimed_at, 'until', c.until) from core.claims c where c.item_id = s.id and c.until > now()))
        order by s.id), '[]')
      from core.state_at('infinity') s join core.items i using (id) where s.kind <> 'log'""",
    "links": "select coalesce(jsonb_agg(jsonb_build_array(from_id, to_id, kind, props -> 'n') order by id), '[]') from core.links",
    "labels": "select coalesce(jsonb_object_agg(name, label), '{}') from core.link_kinds",
    "aliases": "select coalesce(jsonb_agg(jsonb_build_array(alias, item_id)), '[]') from core.aliases",
    "types": "select coalesce(jsonb_object_agg(name, jsonb_build_object('body', body, 'props', props)), '{}') from core.types",
}


def read_db(db):
    sql = "begin transaction isolation level repeatable read read only;\n"
    sql += "do $$ begin perform set_config('TimeZone', core.tz(), true); end $$;\n"
    sql += "".join(q + ";\n" for q in QUERIES.values()) + "commit;\n"
    r = subprocess.run(["psql", "-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", "-d", db], input=sql, capture_output=True, text=True,
                       env={**os.environ, "PGOPTIONS": "-c default_transaction_read_only=on"})
    if r.returncode:
        raise SystemExit(f"엔그램 DB 를 못 읽었어요: {r.stderr.strip()[:500]}")
    return dict(zip(QUERIES, map(json.loads, r.stdout.splitlines())))


# ───────── 엔그램 글 → 보낼 페이지 ─────────

def is_bot(it):
    """봇 일: 저장소나 맡은 봇(for)이나 잡은 봇이 있다(엔그램 작업판과 같은 가름)."""
    return bool(it["props"].get("repo") or it["props"].get("for") or it["assignee"])


def db_of(it, rules, since, day_types=()):
    """이 글이 갈 DB. 안 옮기는 것은 None: 휴지통 노트·일정, 취소된 할 일, 끝난 봇 일(개발 이력은 PR 이 정본),
    since 보다 먼저 끝난 사람 할 일."""
    kind = it["kind"]
    if it["id"] == rules:
        return "memories"
    if kind == "project":  # 거래처는 프로젝트로 만들지 않는다(그 노트만 옮기고 영역에 잇는다, 12/21 결정)
        return None if it["subkind"] == "client" else "areas" if it["subkind"] == "area" else "projects"
    if kind == "task" and is_bot(it):
        return "tasks" if it["status"] in ("todo", "blocked") else None
    if it["status"] == "cancelled":
        return None
    if kind == "note":
        return "memories" if it["type"] == "기억" else "days" if it["type"] in day_types else "notes"
    if kind == "event":
        return "tasks"
    if kind == "task":
        return "tasks" if it["status"] != "done" or (it["status_at"] or "")[:10] >= since else None
    return None


def value(shape, v):
    if shape == "text":
        return {"rich_text": text(str(v))}
    if shape == "select":
        return {"select": {"name": str(v).replace(",", " ")[:100]}}
    if shape == "status":
        return {"status": {"name": v}}
    if shape == "check":
        return {"checkbox": bool(v)}
    if shape == "date":
        return {"date": {"start": re.sub(r"\.\d+", "", str(v))}}
    return {shape: v}  # url, number


def event_date(it, tz):
    """일정의 날짜·시간. 노션은 시작과 끝이 둘 다 날짜이거나 둘 다 시각이어야 한다."""
    if not it["starts_at"]:
        return {"start": it["day"], **({"end": it["end_day"]} if it["end_day"] else {})}
    d = {"start": f"{it['day']}T{it['starts_at']}", "time_zone": it["tz"] or tz}
    if it["end_day"] or it["ends_at"]:
        d["end"] = f"{it['end_day'] or it['day']}T{it['ends_at'] or it['starts_at']}"
    return d


def first_line(body):
    return next((ln.strip().lstrip("#>-* ").strip() for ln in body.splitlines() if ln.strip()), "")[:TEXT_MAX]


AREA = "영역 · 자원"
NAMED = "areas:name="  # 엔그램 영역이 아니라 노션 영역 이름으로 가리키는 짝 열쇠(migrate 가 노션에서 찾아 짝 기록에 적는다)


def link_col(kind, frm, to):
    """엔그램 연결 하나가 들어갈 칸. 맞는 칸이 없으면 None(옮기지 않는다, 12/21 검토: 본문에 남기지 않는다)."""
    if kind in ("area", "parent") and to == "areas":
        return None if frm == "areas" else "영역 · 자원"
    if kind == "related" and frm == to == "notes":
        return "연결된 노트"
    return "프로젝트" if kind == "in" else None


def drop_title(body, title):
    """본문 첫 줄이 페이지 제목과 같은 「# 제목」이면 뺀다."""
    lines = body.lstrip("\n").split("\n")
    h = HEAD.match(lines[0])
    return "\n".join(lines[1:]).lstrip("\n") if h and h[2].strip() == title.strip() else body


def plan(data, since=""):
    """읽은 엔그램 자료를 보낼 페이지 목록으로 바꾼다. 노션 id 는 아직 모른다(연결은 짝 열쇠로 적는다).
    돌려주는 것: (페이지 목록, target(이름, 페이지) → 그 [[이름]] 이 가리키는 페이지의 짝 열쇠)"""
    items = {it["id"]: it for it in data["items"]}
    rules = data.get("rules")
    # 쓰이는 영역·저장소: 영역은 무엇이든 걸려 있는 것, 저장소는 로그 뺀 자료가 있는 것만 옮긴다(12/21 결정)
    held = {it["project_id"] for it in items.values() if it["project_id"]}
    used = held | {to for _, to, kind, _ in data["links"] if kind in ("area", "parent")}
    client_area = {frm: to for frm, to, kind, _ in data["links"] if kind in ("parent", "area")
                   and items.get(frm, {}).get("subkind") == "client" and items.get(to, {}).get("subkind") == "area"}
    skip = set(data.get("skip_ids", []))
    skip |= {u["id"] for u in data.get("unclear", []) if u["db"] == "tasks"}  # 노션 기존 행과 제목만 같은 할 일은 건너뛴다(애매 노트는 새로, 12/21 결정)
    repo_project = {}  # 저장소 → 그 저장소 일 중 가장 나중 일의 프로젝트(엔그램 work add 와 같은 규칙). 프로젝트 없는 봇 일에 쓴다
    for it in data["items"]:
        if it["kind"] == "task" and it["props"].get("repo") and it["project_id"]:
            repo_project[it["props"]["repo"]] = it["project_id"]
    project_of = lambda it: it["project_id"] or (repo_project.get(it["props"].get("repo")) if it["kind"] == "task" else None)
    key = {}  # 엔그램 번호 → 짝 열쇠
    for it in items.values():
        db = db_of(it, rules, since, data.get("day_types", []))
        if (db == "areas" and it["id"] not in used) or (it["subkind"] == "repo" and it["id"] not in held):
            continue
        if it["id"] in skip:  # 설정 skip_ids 의 글은 옮기지 않는다(12/21 결정)
            continue
        if it["kind"] == "task" and it["status"] not in ("done", "cancelled") \
                and items.get(project_of(it), {}).get("title") in STOPPED:  # 멈춘 프로젝트(engram)의 열린 일은 옮기지 않는다(12/21 결정)
            continue
        if db and active(db, data):
            key[it["id"]] = f"days:{it['day']}" if db == "days" else f"{db}:{it['id']}"
    norm = lambda s: unicodedata.normalize("NFC", s).strip()
    names = collections.defaultdict(set)
    for it in items.values():
        names[norm(it["title"])].add(it["id"])
    for alias, item_id in data["aliases"]:
        names[norm(alias)].add(item_id)
    routine = routines(data)
    specs = {}

    def relate(sp, col, to_key):  # 맞는 칸이 없거나 100개를 넘은 연결은 버린다(엔그램 백업에 남는다)
        if to_key != sp["key"] and col and col_target(sp["db"], col) == to_key.split(":")[0] and len(sp["rels"].get(col, [])) < ARRAY_MAX:
            if to_key not in sp["rels"].setdefault(col, []):
                sp["rels"][col].append(to_key)

    for it in data["items"]:
        k = key.get(it["id"])
        if not k:
            continue
        db = k.split(":")[0]
        sp = specs.setdefault(k, {"key": k, "db": db, "ids": [], "props": {}, "rels": {}, "head": [], "body": []})
        sp["ids"].append(it["id"])
        props, p = sp["props"], dict(it["props"])
        props["title"] = {"title": text(it["day"] if db == "days" else it["title"])}
        # 본문은 원래 내용만(12/21 정정): 엔그램 번호·날짜·태그·속성 같은 흔적은 넣지 않는다. 엔그램 백업에만 남는다
        if db == "projects":
            status = p.pop("status", None) or it["status"]
            if it["status"] == "완료":  # 엔그램에서 끝난 프로젝트는 속성 칸 값(옛 값일 수 있다)과 상관없이 완료
                status = "완료"
            props["상태"] = value("status", "중단" if it["title"] in STOPPED else PROJECT_STATUS.get(status, "진행 중"))
            for name, col in (("start_date", "시작일"), ("due_date", "종료일")):
                if p.get(name):
                    props[col] = value("date", p.pop(name))
            if p.get("repo_url"):  # 저장소 주소는 칸 대신 본문 맨 위 한 줄
                sp["head"] = [{"type": "bookmark", "bookmark": {"url": p.pop("repo_url")}}]
        elif db == "tasks" and it["kind"] == "event":
            props["담당"] = value("select", ME)
            props["명료화"] = value("select", "일정")
            props["날짜"] = {"date": event_date(it, data["tz"])}
        elif db == "tasks" and is_bot(it):  # 노션 「봇 규칙」: 담당=봇, 명료화=위임, 프로젝트 연결, 날짜 비움. 열린 일만 온다
            name = it["assignee"] or p.pop("for", None)
            props["담당"] = value("select", owner(name, data))
            props["명료화"] = value("select", "위임")
            props["완료"] = value("check", False)
            decide = p.pop("kind", None) == "decision"
            pr = p.pop("pr", None)
            props["진행 상태"] = value("select", "진행 중" if it["claim"] else "확인 필요" if decide or (pr and it["status"] == "todo")
                                     else "보류" if it["status"] == "blocked" else "시작 안 함")
            if pr:
                props["결과"] = value("url", pr)
        elif db == "tasks":
            props["담당"] = value("select", ME)
            props["완료"] = value("check", it["status"] == "done")
            if it["day"]:
                props["날짜"] = value("date", it["day"])
            if it["status"] == "blocked":
                props["진행 상태"] = value("select", "보류")
        elif db == "memories":
            props["종류"] = value("select", "공통규칙" if it["id"] == rules else p.pop("종류", None) or "결정")
            props["활성"] = value("check", True)
            props["고정"] = value("check", p.pop("고정", False))
            if p.get("다시 볼 날"):
                props["다시 볼 날"] = value("date", p.pop("다시 볼 날"))
            props["요약"] = value("text", first_line(it["body"]))
        elif db == "days":
            props["날짜"] = value("date", it["day"])
            for meal in ("아침", "점심", "저녁"):
                if p.get(meal):
                    props[meal] = value("text", p.pop(meal))
            for name in list(p):
                if name in routine:
                    props[routine[name]] = value("check", p.pop(name))
        if it["body"].strip():
            sp["body"].append(drop_title(it["body"], it["title"]))
        pid = project_of(it)
        pid = client_area.get(pid, pid)  # 거래처 글은 거래처의 영역에
        if pid in key:
            to = key[pid]
            relate(sp, link_col("in", db, to.split(":")[0]) if not to.startswith("areas:") else link_col("area", db, "areas"), to)

    for frm, to, kind, _ in data["links"]:
        sp = specs.get(key.get(frm))
        to = client_area.get(to, to) if kind in ("parent", "area") else to  # 거래처 아래 프로젝트는 거래처의 영역에
        if not sp or to not in key or kind == "mention":  # 본문 [[링크]] 에서 나온 연결은 본문의 멘션이 된다
            continue
        col = link_col(kind, sp["db"], key[to].split(":")[0])
        relate(sp, col, key[to])
        if col == "연결된 노트":  # 한쪽 연결 칸이라 양쪽 노트에 다 넣어 둘 다 보이게
            relate(specs[key[to]], col, sp["key"])

    # 원고 글은 TYPE_AREA 의 영역 하나만. 영역이 빈 노트(12/21 결정): 프로젝트의 영역 → 설정 [note_areas](태그 → 노션 영역 이름) → note-areas.json(번호 → 이름들).
    # 앞 것이 비었을 때만 다음으로 간다. 어디에도 없으면 비운다(노션 수집함). 이름은 migrate 가 노션 영역 행에 잇는다
    by_tag, by_id = data.get("note_areas", {}), data.get("note_area_ids", {})
    for sp in specs.values():
        if sp["db"] != "notes":
            continue
        fixed = TYPE_AREA.get(items[sp["ids"][0]]["type"])
        if fixed:
            sp["rels"][AREA] = [NAMED + fixed]
            continue
        if sp["rels"].get(AREA):
            continue
        got = [a for pk in sp["rels"].get("프로젝트", []) if pk in specs for a in specs[pk]["rels"].get(AREA, [])]
        if not got:
            it = items[sp["ids"][0]]
            picked = [n for t in it["tags"] for n in ([by_tag[t]] if isinstance(by_tag.get(t), str) else by_tag.get(t, []))]
            got = [NAMED + n for n in dict.fromkeys(picked or by_id.get(str(it["id"]), []))]
        for k in got:
            relate(sp, AREA, k)

    def target(ref, sp):
        if re.fullmatch(r"#\d{1,18}", ref):
            ids = [int(ref[1:])]
        else:  # core.ref_target 과 같은 규칙: 이름 그대로, 없으면 경로의 마지막 조각. 노트와 프로젝트가 겹치면 노트
            name = norm(ref.split("#")[0])
            ids = sorted(names.get(name) or names.get(name.rsplit("/", 1)[-1].strip()) or ())
            notes = [i for i in ids if items[i]["kind"] == "note"]
            projects = [i for i in ids if items[i]["kind"] == "project"]
            if len(ids) > 1 and projects and len(notes) == 1:
                ids = notes
            elif len(ids) > 1 and not notes and len(projects) == 1:
                ids = projects
        return key.get(ids[0]) if len(ids) == 1 and ids[0] not in sp["ids"] else None

    order = {db: n for n, db in enumerate(DBS)}
    return sorted(specs.values(), key=lambda sp: order[sp["db"]]), target


# ───────── 노션에 보내기 ─────────

class Notion:
    """노션 API. dry 가 파일이면 쓰는 요청은 보내지 않고 그 파일에 한 줄씩 적고 가짜 답을 준다.
    dry 여도 토큰이 있으면 읽는 요청(GET, data source 조회)은 실제로 보낸다(기존 행과 짝 맞추기를 dry-run 에서도 보게)."""

    def __init__(self, token=None, dry=None):
        self.token, self.dry, self.last, self.n = token, dry, 0.0, 0
        self.reads = bool(token)  # 노션을 읽을 수 있나

    def call(self, method, path, body=None):
        self.n += 1
        if self.dry is not None and not (self.reads and (method == "GET" or path.split("?")[0].endswith("/query"))):
            self.dry.write(json.dumps({"method": method, "path": path, "body": body}, ensure_ascii=False) + "\n")
            return {"id": f"dry-{self.n}", "data_sources": [{"id": f"dry-ds-{self.n}"}], "results": [], "has_more": False}
        data = None if body is None else json.dumps(body).encode()
        for attempt in range(8):
            time.sleep(max(0.0, self.last + MIN_GAP - time.monotonic()))
            self.last = time.monotonic()
            req = urllib.request.Request(API + path, data=data, method=method, headers={
                "Authorization": f"Bearer {self.token}", "Notion-Version": VERSION, "Content-Type": "application/json"})
            try:
                with urllib.request.urlopen(req, timeout=60) as r:
                    return json.load(r)
            except urllib.error.HTTPError as e:
                detail = e.read().decode("utf-8", "replace")
                if e.code in (429, 529) and "public_api_request_blocked" not in detail:
                    time.sleep(float(e.headers.get("Retry-After") or 2 ** attempt))  # 기다렸다 다시
                elif e.code >= 500 and method == "GET":
                    time.sleep(2 ** attempt)
                else:  # 쓰기 요청의 5xx 는 이미 저장됐을 수 있어 다시 보내지 않고 멈춘다
                    more = " 페이지가 생겼을 수 있어요: 노션에서 확인해 지우거나 짝 파일에 적은 뒤 다시 돌려요" if e.code >= 500 and path == "/v1/pages" else ""
                    raise SystemExit(f"노션 {method} {path} → {e.code}: {detail[:500]}{more}")
        raise SystemExit(f"노션 {method} {path}: 여러 번 다시 보내도 안 됐어요")


def sha(x):
    return hashlib.sha256(json.dumps(x, ensure_ascii=False, sort_keys=True).encode()).hexdigest()[:16]


def render(sp, pages, target):
    """지금 짝 기록으로 보낼 칸과 블록을 만든다. waiting 은 가리킬 페이지가 아직 없는 연결·멘션 수."""
    waiting, props = 0, dict(sp["props"])
    for col, keys in sp["rels"].items():
        ids = [pages[k]["id"] for k in keys if k in pages]
        waiting += len(keys) - len(ids)
        props[col] = {"relation": [{"id": i} for i in ids]}

    def resolve(ref):
        nonlocal waiting
        k = target(ref, sp)
        if k and k not in pages:
            waiting += 1
        return pages[k]["id"] if k in pages else None

    blocks = sp.get("head", []) + md_blocks("\n\n".join(sp["body"]), resolve)
    return props, blocks, waiting


def sync(sp, api, m, save, target, final, tpl=None):
    """페이지 하나를 만들거나, 바뀐 데만 고친다. 돌려주는 것: new / fixed / same.
    final 이 아니면(1차) 가리킬 페이지가 아직 없는 글의 본문은 미뤄 두고, 연결 단계(final)에서 멘션과 함께 넣는다.
    짝 맞춘 기존 행(own 이 False)은 아무것도 쓰지 않는다(이름·상태·본문 그대로, 다른 페이지가 연결만 한다): linked."""
    e = m["pages"].get(sp["key"])
    if e and e.get("own") is False:
        return "linked"
    if not e and DBS[sp["db"]].get("link_only"):  # 짝을 못 찾은 영역(dry-run 에서 노션을 못 읽을 때)
        return "no match"
    props, blocks, waiting = render(sp, m["pages"], target)
    ph, bh = sha(props), sha(blocks) if blocks else ""
    if tpl and sp["db"] in tpl:
        return sync_tpl(sp, api, m, save, final, tpl[sp["db"]], e, props, blocks, ph, bh)
    hold = bool(waiting) and not final
    patch, made = {}, e is None
    if made:
        parts = [] if hold else batches(blocks)
        page = api.call("POST", "/v1/pages", {"parent": {"type": "data_source_id", "data_source_id": m["dbs"][sp["db"]]["ds"]},
                                              "properties": props, **({"children": parts[0]} if parts else {})})
        e = m["pages"][sp["key"]] = {"id": page["id"], "p": ph, "b": "?" if parts else ""}  # ? = 본문을 넣는 중
        parts = parts[1:]
    else:
        if e["p"] != ph:
            patch["properties"] = props
        redo = not hold and e["b"] != bh
        if redo and e["b"]:
            patch["erase_content"] = True
        if not patch and not redo:
            return "same"
        if patch:
            api.call("PATCH", f"/v1/pages/{e['id']}", patch)
        parts = batches(blocks) if redo else []
        e["p"] = ph
        if redo:
            e["b"] = "?"
    save()
    for part in parts:
        api.call("PATCH", f"/v1/blocks/{e['id']}/children", {"children": part})
    if not hold:
        e["b"] = bh
    save()
    return "new" if made else "fixed"


def sync_tpl(sp, api, m, save, final, t, e, props, blocks, ph, bh):
    """DB 기본 템플릿을 쓰는 페이지(12/21 결정). 템플릿은 노션이 뒤에서 따로 붙이고 그동안 children 을 보낼 수 없다.
    1차: 새 페이지는 template=default 로 만들고, 템플릿 없이 만든 옛 페이지는 템플릿을 입히며 본문을 지운다(t=wait). 기다리지 않는다.
    연결 단계(final): 본문이 바뀐 페이지도 템플릿을 다시 입히고, t=wait 인 페이지는 템플릿이 다 붙기를 기다린 뒤
    우리 칸 값을 다시 쓰고(템플릿이 상태 같은 칸을 덮어쓴다) 옮긴 본문을 템플릿 본문 아래에 이어 붙인다(t=ok).
    다시 돌려 기다림에서 멈춘 페이지는 만들지 않고 기다림부터 잇는다. 템플릿을 두 번 붙이지 않게 입힐 때는 늘 본문을 지운다."""
    made = e is None
    if made:
        page = api.call("POST", "/v1/pages", {"parent": {"type": "data_source_id", "data_source_id": m["dbs"][sp["db"]]["ds"]},
                                              "properties": props, "template": {"type": "default"}})
        e = m["pages"][sp["key"]] = {"id": page["id"], "p": "", "b": "?", "t": "wait"}
        save()
    elif "t" not in e or (final and e["t"] == "ok" and e["b"] != bh):
        api.call("PATCH", f"/v1/pages/{e['id']}", {"template": {"type": "default"}, "erase_content": True})
        e.update(b="?", t="wait")
        save()
    elif not final or e["t"] == "ok" and e["p"] == ph:
        return "same"
    if not final:
        return "new" if made else "fixed"
    if e["t"] == "wait":
        if api.dry is None:
            wait_template(api, e["id"], t, set(props))
        api.call("PATCH", f"/v1/pages/{e['id']}", {"properties": props})
        for part in batches(blocks):
            api.call("PATCH", f"/v1/blocks/{e['id']}/children", {"children": part})
        e.update(p=ph, b=bh, t="ok")
    else:
        api.call("PATCH", f"/v1/pages/{e['id']}", {"properties": props})
        e["p"] = ph
    save()
    return "new" if made else "fixed"


def pval(v):
    """칸 값 하나를 견줄 수 있는 모양으로. 버튼·수식처럼 견주지 않는 칸은 None."""
    t = v.get("type") or next((k for k in v if k != "id"), None)  # 보내는 모양에는 type 이 없다
    x = v.get(t)
    if t in ("title", "rich_text"):
        return "".join(r.get("plain_text") or r.get("text", {}).get("content", "") for r in x or [])
    if t in ("select", "status"):
        return x and x["name"]
    if t == "multi_select":
        return sorted(o["name"] for o in x or [])
    if t == "date":
        return x and x["start"]
    if t == "relation":
        return sorted(r["id"] for r in x or [])
    return x if t in ("checkbox", "url", "number", "email", "phone_number") else None


def templates(api, m, dbs):
    """DB 마다 기본 템플릿이 넣는 것: {db: {"icon", "props": {칸: 값}, "blocks": 본문 맨 위 블록 수}}. 기본 템플릿이 없으면 빠진다."""
    out = {}
    for db in dbs:
        listed = api.call("GET", f"/v1/data_sources/{m['dbs'][db]['ds']}/templates").get("templates", [])
        tid = next((x["id"] for x in listed if x.get("is_default")), None)
        if not tid:
            continue
        page = api.call("GET", f"/v1/pages/{tid}")
        given = {n: pval(v) for n, v in page["properties"].items() if v.get("type") != "title"}
        n = len(fetch(api, tid, deep=False))
        out[db] = {"icon": page.get("icon"), "props": {k: v for k, v in given.items() if v not in (None, "", [], False)}, "blocks": n}
        if not out[db]["icon"] and not out[db]["props"] and not n:
            raise SystemExit(f"「{DBS[db]['title']}」 기본 템플릿이 붙었는지 알아볼 것(아이콘·칸·본문)이 없어요")
    return out


def applied(page, kids, t, mine=()):
    """템플릿이 다 붙었나: 아이콘, 템플릿이 넣는 칸(우리가 쓰는 칸은 빼고), 본문 맨 위 블록 수."""
    return (page.get("icon") == t["icon"] and len(kids) >= t["blocks"]
            and all(pval(page["properties"].get(n, {})) == v for n, v in t["props"].items() if n not in mine))


def wait_template(api, page_id, t, mine=()):
    """템플릿이 다 붙을 때까지 다시 읽으며 기다린다. 끝내 안 붙으면 멈춘다(다시 입히면 겹칠 수 있어 다시 입히지 않는다)."""
    end = time.monotonic() + TEMPLATE_WAIT
    while True:
        page = api.call("GET", f"/v1/pages/{page_id}")
        kids = fetch(api, page_id, deep=False) if t["blocks"] else []
        if applied(page, kids, t, mine):
            return
        if time.monotonic() > end:
            raise SystemExit(f"노션 페이지 {page_id}: {TEMPLATE_WAIT}초를 기다려도 템플릿이 다 붙지 않았어요. 노션에서 보고 다시 돌려요(기다림부터 이어요)")
        time.sleep(TEMPLATE_GAP)


def rows(api, ds, *props, filter=None):
    """data source 의 모든 행. props 는 받아 올 칸 이름(2026-12-01 부터는 안 주면 제목만 온다)."""
    q = "&".join("filter_properties=" + urllib.parse.quote(p) for p in props)
    out, body = [], {"page_size": 100, **({"filter": filter} if filter else {})}
    while True:
        r = api.call("POST", f"/v1/data_sources/{ds}/query" + (f"?{q}" if q else ""), body)
        out += r["results"]
        if not r.get("has_more"):
            return out
        body["start_cursor"] = r["next_cursor"]


def title_of(page):
    return "".join(t.get("plain_text", "") for v in page["properties"].values() if v.get("type") == "title" for t in v["title"])


def adopt(api, m, save, specs, matches):
    """짝 기록에 없는 영역·프로젝트를 노션의 기존 행에 이름으로 잇는다(own False: 연결만, 아무것도 쓰지 않는다).
    설정 [match.<db>] 의 노션 이름(없으면 같은 이름)인 행이 하나뿐이면 잇는다. 엔그램 여럿이 노션 하나로 가도 된다.
    [match] 에 적은 이름이나 영역이 노션에 없거나 여럿이면 아무것도 쓰기 전에 멈춘다.
    이 도구가 만든 행은 짝 기록으로만 안다(노션에 엔그램 번호를 적지 않는다)."""
    by_db, wrong = collections.defaultdict(list), []
    for sp in specs:
        if sp["key"] not in m["pages"] and sp["db"] in ("areas", "projects"):
            by_db[sp["db"]].append(sp)
    mine = {e["id"] for e in m["pages"].values() if e.get("own", True)}
    named = {k for sp in specs for ks in sp["rels"].values() for k in ks if k.startswith(NAMED) and k not in m["pages"]}
    if named:
        by_db.setdefault("areas", [])  # 노션 영역 행을 읽게
    for db, todo in by_db.items():
        free = collections.defaultdict(list)
        for page in rows(api, m["dbs"][db]["ds"], "title"):
            if page["id"] not in mine:  # 이 도구가 만든 행에는 잇지 않는다
                free[title_of(page)].append(page["id"])
        for sp in todo:
            title = "".join(t["text"]["content"] for t in sp["props"]["title"]["title"])
            said = (matches.get(db) or {}).get(title)
            hit = free.get(said or title, [])
            if len(hit) == 1:
                m["pages"][sp["key"]] = {"id": hit[0], "p": "", "b": "", "own": False}
            elif said or DBS[db].get("link_only"):
                wrong.append(f"[match.{db}] 「{title}」 = 「{said or title}」: 노션 「{DBS[db]['title']}」에 {len(hit) or '없'}{'개' if hit else '어요'}")
            elif hit:
                print(f"「{DBS[db]['title']}」에 「{title}」 이 {len(hit)}개라 새로 만들어요. 설정 [match.{db}] 로 고를 수 있어요")
        for k in sorted(named) if db == "areas" else []:
            hit = free.get(k[len(NAMED):], [])
            if len(hit) == 1:
                m["pages"][k] = {"id": hit[0], "p": "", "b": "", "own": False}
            else:
                wrong.append(f"노트 영역 「{k[len(NAMED):]}」([note_areas] 나 note-areas.json): 노션 「영역 · 자원」에 {len(hit) or '없'}{'개' if hit else '어요'}")
    if wrong:
        raise SystemExit("짝 표가 노션과 맞지 않아 아무것도 쓰지 않고 멈췄어요:\n" + "\n".join(wrong))
    save()


def norm_title(s):
    """제목 견주기: 유니코드·대소문자·띄어쓰기를 고르고 앞뒤 기호를 뗀다."""
    s = re.sub(r"\s+", " ", unicodedata.normalize("NFKC", s).casefold()).strip()
    return re.sub(r"^[\W_]+|[\W_]+$", "", s)


def same_start(a, b):
    """본문 앞부분이 같은가: 기호·띄어쓰기를 뺀 앞 200자와 400자에 20자(짧으면 짧은 쪽 전체) 이상 이어 같은 데가 있다.
    옵시디언 「내용」 머리나 노션 제목 머리처럼 앞에 붙은 몇 글자는 넘긴다. 둘 다 비면 같고, 한쪽만 비면 다르다."""
    a, b = (re.sub(r"[\W_]+", "", unicodedata.normalize("NFKC", x).casefold()) for x in (a, b))
    a, b = a[:200], b[:400]
    if not a or not b:
        return a == b
    return difflib.SequenceMatcher(None, a, b, autojunk=False).find_longest_match(0, len(a), 0, len(b)).size >= min(20, len(a), len(b))


def existing(api, m, data, since):
    """노션에 이미 있는 행과 견준다(읽기만, 12/21 결정). 짝 기록에 없는 엔그램 노트·할 일·프로젝트를
    짝 기록에 없는 노션 행(이 도구가 만든 것·이미 이은 것 빼고)과 제목으로 맞춘다.
    제목이 같고 날짜 칸(할 일 날짜, 프로젝트 시작일·종료일)과 본문 앞부분도 같은 행이 하나뿐이고 그 행을 다른 엔그램 글이 안 가져가면 같음,
    제목만 같으면 애매. 돌려주는 것: (같음 {짝 열쇠: 노션 페이지 id}, 애매 [..], DB 별 수, 도구가 만든 페이지와 제목이 같은 기존 행)"""
    specs, _ = plan({**data, "unclear": []}, since)  # 다시 돌려도 애매 할 일이 목록에서 빠지지 않게(빠지면 다음 migrate 가 만든다)
    known = {e["id"] for e in m["pages"].values()}
    same, unclear, counts, twins = {}, [], {}, []
    for db in ("projects", "notes", "tasks"):
        cols = [c for c, k in DBS[db]["has"].items() if k == "date"]
        free = collections.defaultdict(list)
        for page in rows(api, m["dbs"][db]["ds"], "title", *cols):
            if page["id"] not in known:
                free[norm_title(title_of(page))].append(page)
        mine = [sp for sp in specs if sp["db"] == db]
        named = lambda sp: "".join(t["text"]["content"] for t in sp["props"]["title"]["title"])
        twins += [(sp["key"], named(sp)) for sp in mine if m["pages"].get(sp["key"], {}).get("own", True) and sp["key"] in m["pages"]
                  and norm_title(named(sp)) in free]
        todo = [sp for sp in mine if sp["key"] not in m["pages"]]
        heads, taken, odd = {}, collections.defaultdict(list), []
        for sp in todo:
            hits = free.get(norm_title(named(sp)), [])
            if not hits:
                continue
            body, why, ok = plain(md_blocks("\n\n".join(sp["body"]))), set(), []
            for page in hits:
                day = lambda d: ((d or {}).get("date") or {}).get("start", "")[:10]
                bad = [c for c in cols if day(sp["props"].get(c)) != day(page["properties"].get(c))]
                if not bad:
                    if page["id"] not in heads:
                        heads[page["id"]] = plain(api.call("GET", f"/v1/blocks/{page['id']}/children?page_size=30")["results"])
                    bad = [] if same_start(body, heads[page["id"]]) else ["본문"]
                why.update(bad)
                ok += [page["id"]] if not bad else []
            if len(ok) == 1:
                taken[ok[0]].append(sp)
            else:
                odd.append((sp, hits, "노션에 같은 행 여럿" if ok else "·".join(sorted(why)) + " 다름"))
        for page_id, sps in taken.items():
            if len(sps) == 1:
                same[sps[0]["key"]] = page_id
            else:
                odd += [(sp, [{"id": page_id}], "엔그램 여럿이 노션 한 행에") for sp in sps]
        unclear += [{"id": sp["ids"][0], "db": db, "title": named(sp), "notion": [p["id"] for p in hits], "why": why} for sp, hits, why in odd]
        counts[db] = {"같음": sum(k.startswith(db + ":") for k in same), "애매": len(odd), "새로": len(todo) - len(odd) - sum(k.startswith(db + ":") for k in same)}
    return same, unclear, counts, twins


def inbox(specs):
    """노션 수집함에 뜰 것: 영역 · 자원 이 빈 노트, 끝나지 않았고 명료화가 빈 할 일."""
    c = collections.Counter()
    for sp in specs:
        r, pr = sp["rels"], sp["props"]
        if sp["db"] == "notes" and not r.get("영역 · 자원"):
            c["노트 영역 빔"] += 1
            c["노트 영역 빔, 프로젝트는 있음"] += bool(r.get("프로젝트"))
        if sp["db"] == "tasks" and "명료화" not in pr and not pr.get("완료", {}).get("checkbox"):
            c["할 일 안 끝남·명료화 빔"] += 1
            c["할 일 안 끝남·명료화 빔, 날짜 있음"] += "날짜" in pr
            c["할 일 안 끝남·명료화 빔, 프로젝트 있음"] += bool(r.get("프로젝트"))
    return c


def pick(specs, only):
    """엔그램 번호 목록(--ids)에 든 페이지만. 옮기지 않는 번호가 있으면 아무것도 하지 않고 멈춘다."""
    chosen = [sp for sp in specs if only & set(sp["ids"])]
    missing = set(only) - {i for sp in chosen for i in sp["ids"]}
    if missing:
        raise SystemExit(f"옮기지 않는 번호예요(건너뛰는 글이거나 없는 번호): {sorted(missing)}")
    return chosen


def migrate(api, m, save, data, kind=None, limit=None, since="", matches=None, only=None):
    specs, target = plan(data, since)
    dbs = [kind] if kind else [db for db in DBS if active(db, data)]
    chosen = pick(specs, only) if only else [] if kind == "links" else [sp for db in dbs for sp in [s for s in specs if s["db"] == db][:limit]]
    if api.reads:  # 기존 영역·프로젝트 짝은 고른 것과 상관없이 모두 잇는다(읽기만, 고른 페이지가 연결할 수 있게)
        adopt(api, m, save, [sp for sp in specs if sp["db"] in ("areas", "projects")] + chosen, matches or {})
    tpl = templates(api, m, [db for db in dbs if db in m["dbs"] and not DBS[db].get("link_only")]) if api.reads else {}
    done = collections.Counter()
    for sp in chosen:
        done[DBS[sp["db"]]["title"], sync(sp, api, m, save, target, final=False, tpl=tpl)] += 1
    for sp in chosen if only else specs:  # 연결 단계: 이미 올라간 페이지(--ids 면 고른 것만)를 다시 보고, 이제 가리킬 수 있게 된 연결·멘션을 채운다(템플릿 기다림도 여기서)
        if sp["key"] in m["pages"]:
            done["연결", sync(sp, api, m, save, target, final=True, tpl=tpl)] += 1
    return done


def fetch(api, block_id, skip=0, deep=True):
    """블록의 자식들. skip 은 맨 위에서 건너뛸 수(템플릿 본문), deep 이면 손주까지."""
    out, cursor = [], ""
    while cursor is not None:
        r = api.call("GET", f"/v1/blocks/{block_id}/children?page_size=100{cursor}")
        out += r["results"]
        cursor = f"&start_cursor={r['next_cursor']}" if r.get("has_more") else None
    out = out[skip:]
    for b in out if deep else []:
        if b.get("has_children"):
            b[b["type"]]["children"] = fetch(api, b["id"])
    return out


def verify(api, m, data, kind=None, sample=20, since="", only=None):
    """DB 마다 옮길 수 = 짝 기록의 페이지 중 노션에 있는 수, 그리고 무작위 sample 개 본문 비교. only 면 그 번호들만, 본문은 모두."""
    specs, target = plan(data, since)
    if only:
        specs = pick(specs, only)
        sample = len(specs)
    keys = {sp["key"] for sp in specs}
    bad = 0
    for db in [kind] if kind else [db for db in DBS if active(db, data) and not DBS[db].get("link_only")]:
        want = sum(sp["db"] == db and m["pages"].get(sp["key"], {}).get("own", True) for sp in specs)
        there = {p["id"] for p in rows(api, m["dbs"][db]["ds"], "title")}
        got = sum(e["id"] in there for k, e in m["pages"].items() if k.split(":")[0] == db and e.get("own", True) and k in keys)
        bad += want != got
        print(f"{DBS[db]['title']}: 엔그램 {want} / 노션 {got} {'같음' if want == got else '다름'}")
    up = [sp for sp in specs if m["pages"].get(sp["key"], {}).get("own", True) and sp["key"] in m["pages"] and (not kind or sp["db"] == kind)]
    tpl = templates(api, m, {sp["db"] for sp in up})
    for sp in random.sample(up, min(sample, len(up))):
        e, t = m["pages"][sp["key"]], tpl.get(sp["db"])
        props, blocks, _ = render(sp, m["pages"], target)
        same = plain(blocks) == plain(fetch(api, e["id"], skip=t["blocks"] if t else 0))  # 템플릿 본문 아래의 옮긴 본문
        if t:  # 템플릿이 넣은 아이콘·칸(아래부터 시스템 등)과 템플릿 본문이 있는가
            same = same and e.get("t") == "ok" and applied(api.call("GET", f"/v1/pages/{e['id']}"), fetch(api, e["id"], deep=False), t, set(props))
        bad += not same
        print(f"본문 {sp['key']}: {'같음' if same else '다름'}")
    return bad


# ───────── 명령 ─────────

def load_map(path):
    try:
        with open(path, encoding="utf-8") as f:
            m = json.load(f)
        if not (isinstance(m, dict) and isinstance(m.get("dbs"), dict) and isinstance(m.get("pages"), dict)):
            raise SystemExit("짝 파일 모양이 달라요. 겹쳐 넣지 않게 멈춰요: 백업에서 되살려요")
        return m
    except FileNotFoundError:
        return {"dbs": {}, "pages": {}}
    except json.JSONDecodeError as e:
        raise SystemExit(f"짝 파일이 깨졌어요({e}). 겹쳐 넣지 않게 멈춰요: 백업에서 되살려요")


def save_map(path, m):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd = os.open(path + ".tmp", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump(m, f, ensure_ascii=False)
    os.replace(path + ".tmp", path)


def token(a, conf):
    """토큰 파일의 값. 없으면 None. 찍거나 다른 곳에 쓰지 않는다."""
    try:
        with open(os.path.expanduser(a.token_file or conf.get("token_file") or f"{HOME}/config/notion-token"), encoding="utf-8") as f:
            return f.read().strip() or None
    except FileNotFoundError:
        return None


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("command", choices=["schema", "migrate", "verify", "existing"])
    ap.add_argument("--config", default=f"{HOME}/config/notion.toml")
    ap.add_argument("--root", help="새 DB 를 만들 뿌리 페이지 id (없으면 설정의 root_page_id)")
    ap.add_argument("--token-file", help="노션 토큰 파일 (없으면 설정의 token_file, 그다음 ~/engram/config/notion-token)")
    ap.add_argument("--db", help="엔그램 DB 이름 (기본 knowledge)")
    ap.add_argument("--map", help="짝 기록 파일 (기본 ~/engram/state/notion-map.json)")
    ap.add_argument("--kind", choices=[*DBS, "links"], help="이 DB 만. links 는 연결 단계만")
    ap.add_argument("--limit", type=int, help="DB 마다 앞에서 이만큼만")
    ap.add_argument("--ids", type=lambda v: {int(x) for x in v.split(",")}, help="migrate·verify: 이 엔그램 번호들만(쉼표로)")
    ap.add_argument("--dry-run", action="store_true", help="노션에 보내지 않고 요청을 --out 파일에만 적는다")
    ap.add_argument("--check", action="store_true", help="schema 만: 노션을 읽기만 해서 기존 칸을 확인하고 더할 칸을 알려 준다")
    ap.add_argument("--out", default=f"{HOME}/state/notion-dry-run.jsonl")
    a = ap.parse_args(argv)
    if a.check and (a.command != "schema" or a.dry_run):
        raise SystemExit("--check 는 schema 에만, --dry-run 없이 써요")
    try:
        with open(a.config, "rb") as f:
            conf = tomllib.load(f)
    except FileNotFoundError:
        conf = {}
    path = os.path.expanduser(a.map or conf.get("map") or f"{HOME}/state/notion-map.json")
    m, ids = load_map(path), conf.get("dbs") or {}
    if a.command != "schema" and not a.dry_run and not os.path.exists(path):  # 짝 파일만이 두 번 넣지 않는 근거다
        raise SystemExit(f"짝 파일 {path} 이 없어요. 처음이면 schema 를 먼저 돌려요. 잃었으면 백업에서 되살려요(새로 넣지 않고 멈춰요)")
    since = time.strftime("%Y-%m-%d", time.localtime(time.time() - 86400 * int(conf.get("recent_days", RECENT_DAYS))))
    data = read_db(a.db or conf.get("db") or "knowledge")
    data["day_types"] = conf.get("day_types", [])  # 하루 기록으로 모을 노트 틀(날짜마다 한 행)
    data["owners"] = conf.get("owners", {})  # 엔그램 이름표 → 담당 선택지(ACTOR 에 더함)
    data["skip_ids"] = conf.get("skip_ids", [])  # 이 엔그램 번호의 글은 옮기지 않는다
    data["note_areas"] = conf.get("note_areas", {})  # 노트 태그 → 노션 영역 이름(들)
    listed = os.path.expanduser(conf.get("note_areas_file") or f"{HOME}/state/note-areas.json")  # {엔그램 번호: [영역 이름…]}
    try:
        with open(listed, encoding="utf-8") as f:
            data["note_area_ids"] = json.load(f)
    except FileNotFoundError:
        data["note_area_ids"] = {}
        print(f"노트 영역 파일 {listed} 이 없어 건너뛰어요")
    except json.JSONDecodeError as e:
        raise SystemExit(f"노트 영역 파일 {listed} 이 깨졌어요({e})")
    try:  # existing 이 적은 애매 목록
        with open(os.path.join(os.path.dirname(path), "notion-existing-unclear.json"), encoding="utf-8") as f:
            data["unclear"] = json.load(f)
    except FileNotFoundError:
        data["unclear"] = []
    data["new_dbs"] = conf.get("new_dbs", [])  # 새로 만들 DB(memories, days). 사용자 결정 전에는 비워 둔다
    if a.kind and not active(a.kind, data):
        raise SystemExit(f"{a.kind} 는 꺼져 있어요(설정 new_dbs)")
    live = [db for db in DBS if active(db, data)]
    if a.dry_run:
        if a.command in ("verify", "existing"):
            raise SystemExit(f"{a.command} 는 노션을 읽어야 해서 --dry-run 이 없어요(노션에 쓰지 않아요)")
        dry = os.fdopen(os.open(a.out, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w", encoding="utf-8")
        api, save = Notion(token=token(a, conf), dry=dry), lambda: None
        for db in live:  # id 가 아직 없어도 요청 모양을 볼 수 있게. 토큰이 있으면 기존 DB 는 실제 id 로 읽는다
            if not DBS[db].get("made"):
                ids.setdefault(db, f"dry-{db}")
            if a.command == "migrate" and db not in m["dbs"]:
                real = api.reads and ids[db] if not DBS[db].get("made") else None
                m["dbs"][db] = {"id": real, "ds": api.call("GET", f"/v1/databases/{real}")["data_sources"][0]["id"]} if real and not real.startswith("dry-") \
                    else {"id": f"dry-{db}", "ds": f"dry-ds-{db}"}
    else:
        api = Notion(token=token(a, conf))
        if not api.reads:
            raise SystemExit("노션 토큰 파일이 없어요. --dry-run 으로만 돌릴 수 있어요")
        save = (lambda: None) if a.check else lambda: save_map(path, m)
        if a.command != "schema" and set(live) - set(m["dbs"]):
            raise SystemExit("짝 파일에 DB 가 없어요. schema 를 먼저 돌려요")
    if a.command == "schema":
        schema(api, m, save, data, a.root or conf.get("root_page_id"), ids, a.check)
        print(f"DB {len(m['dbs'])}개, 요청 {api.n}번" + (" (읽기만)" if a.check else ""))
    elif a.command == "migrate":
        for (name, what), n in sorted(migrate(api, m, save, data, a.kind, a.limit, since, conf.get("match"), a.ids).items()):
            print(f"{name} {what} {n}")
        print(f"요청 {api.n}번")
        for name, n in inbox(plan(data, since)[0]).items():
            print(f"수집함 {name} {n}")
        for name, why in SKIPPED.items():
            print(f"옮기지 않음 {name}: {why}")
        for db in DBS:
            if not active(db, data):
                print(f"꺼 둠 「{DBS[db]['title']}」: 사용자 결정 대기(설정 new_dbs 에 {db} 를 넣으면 켠다)")
    elif a.command == "existing":  # 노션 기존 행과 견주기: 노션은 읽기만, 같은 것은 짝 기록에 「연결만」(own False)으로 잇는다
        same, unclear, counts, twins = existing(api, m, data, since)
        state = os.path.dirname(path)
        found = f"{state}/notion-existing-match.json"
        try:
            with open(found, encoding="utf-8") as f:
                old = json.load(f)
        except FileNotFoundError:
            old = {}
        old.update({k.split(":")[1]: v for k, v in same.items()})
        for name, value_ in ((found, old), (f"{state}/notion-existing-unclear.json", unclear)):
            fd = os.open(name + ".tmp", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump(value_, f, ensure_ascii=False, indent=1)
            os.replace(name + ".tmp", name)
        for k, page_id in same.items():  # 그 페이지는 고치지 않는다. 다른 페이지가 연결만 한다
            m["pages"][k] = {"id": page_id, "p": "", "b": "", "own": False}
        save()
        for db, c in counts.items():
            print(f"{DBS[db]['title']}: 같음 {c['같음']} · 애매 {c['애매']} · 새로 만들 것 {c['새로']}")
        for k, name in twins:
            print(f"이미 만든 페이지 {k} 「{name}」: 노션에 제목이 같은 기존 행이 있어요")
        print(f"요청 {api.n}번(읽기만). 같음 {found}, 애매 {state}/notion-existing-unclear.json")
    else:
        bad = verify(api, m, data, a.kind, since=since, only=a.ids)
        print("모두 같음" if not bad else f"다른 것 {bad}개")
        return 1 if bad else 0
    if a.dry_run:
        print(f"보내지 않았어요. 보낼 요청은 {a.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
