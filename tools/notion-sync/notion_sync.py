#!/usr/bin/env python3
"""노션 ↔ 엔그램 동기화. 파이썬 표준 라이브러리만 쓴다.

  notion_sync.py pull [--dry-run]              노션에서 새로 쓰거나 고친 할 일·노트를 엔그램에 넣는다. 노션에는 쓰지 않는다
  notion_sync.py sync [--only-new] [--dry-run] pull 을 하고, 사람이 엔그램에서 고친 칸과 새로 쓴 글을 노션에 보낸다(--only-new 면 새 글만)
  notion_sync.py fill [--dry-run]              노션에만 있는 것을 들인다(한 번 돌리는 일). 동기화가 보지 않는 옛 노션 노트(since 앞에 만들고
                                               짝이 없는 것)를 새 노트로 넣고, 짝 글의 노션 그림·파일을 엔그램에 올려 본문 끝에 붙인다.
                                               엔그램에 제목이 같은 노트가 있는 옛 노트는 넣지 않고 알린다. 다시 돌려도 두 번 넣지 않는다
  notion_sync.py check [--baseline]            읽기만 하는 점검(하루 한 번). 짝, 중복, 값이 다른 짝, 보류, 한쪽에서만 지운 글,
                                               있어야 하는데 없는 글을 센다. 처음 본 문제는 기준으로 두고, 기준에 없는 문제만 알린다
  --dry-run 은 양쪽을 읽기만 하고 개수를 보여 준다.

엔그램 → 노션은 엔그램에서 사람이 바꾼 것만 보낸다. 누가 바꿨는지는 글 주인이나 담당이 아니라 엔그램 변경 기록(item_events)의
이름표로 안다. 사람 이름표는 설정 [sync] humans 에 적는다(없으면 sync 는 돌지 않는다). 이 도구의 이름표가 쓴 것은 노션에서 온 것이다.
  칸마다 지난번 뒤 그 칸을 마지막으로 바꾼 이름표를 본다. 사람이면 보낸다. 봇이면 보내지 않고 엔그램 값을 맞춘 것으로 적는다.
  사람이 고친 뒤 봇이 또 고쳤으면 사람이 마지막으로 저장한 값을 보낸다(본문도). 봇 줄은 엔그램에만 남는다.
  같은 칸을 노션과 엔그램에서 고쳤을 때: 엔그램 쪽이 사람이면 보류, 봇이면 노션 값을 넣는다(본문은 노션에서 고친 줄만).
  엔그램과 노션 본문이 다른 채 맞춘 글은 노션 본문 글(mirror)을 상태 파일에 두고, 노션에서 고치면 그것과 견줘 고친 줄만 옮긴다.
  엔그램에서 봇이 새로 쓴 글은 노션에 만들지 않는다.
노션 휴지통에 간 할 일·노트는 엔그램에서 숨긴다(상태 cancelled, 되돌릴 수 있다). 노션이 in_trash 라고 답한 것만. 못 읽거나 없다는
답(403, 404)은 지운 것으로 보지 않는다. 한 번에 [sync] trash_max(20) 개를 넘으면 하나도 숨기지 않고 장애 기록에 남긴다.
끝낸 할 일은 숨기지 않는다. 노션에서 되살리면 엔그램도 되살린다(이 도구가 숨긴 것만). 엔그램에서 숨긴 글을 노션에서 지우지는 않는다.
노트 「작성」 칸이 「봇」이면 엔그램에 봇이 쓴 글로 넣는다. 비었거나 「나」면 사람이 쓴 글. 넣은 뒤 바꾼 값은 엔그램에 못 옮겨 점검이 보여 준다.

엔그램에는 API 로만 쓰고, DB 는 읽기 전용으로 읽는다.
같은 글인지는 옮길 때의 짝 기록(notion-map.json), 이 도구의 상태 파일, 엔그램 원문의 source_key(notion:<페이지 id>)로 안다.
노션에서 온 글은 source_key 가 엔그램에 남으니 상태 파일을 잃어도 두 번 넣지 않는다. 엔그램에서 보낸 글의 짝은 상태 파일에만 있다.

칸마다 지난번에 맞춘 두 값(노션, 엔그램)을 상태 파일에 적어 두고, 그 뒤 어느 쪽이 바뀌었는지 견준다.
  노션만 바뀜 → 엔그램에 쓴다. 엔그램만 바뀜 → sync 는 노션에 쓰고, pull 은 「보낼 것」으로 센다.
  둘 다 다르게 바뀜 → 아무것도 쓰지 않고 보류로 적는다. 두 값이 같아지면 풀린다.
  처음 견주는 글은 노션 값을 따른다. 노션이 비었으면 엔그램 값을 지우지 않는다.
  본문은 바뀐 블록만 갈아 끼운다. 그림·파일·하위 페이지처럼 엔그램이 담지 못하는 블록을 지워야 하면 쓰지 않고 알린다.
  옮길 때 이미 노션에 있던 글(own 이 false)은 처음에 본문이 달라도 덮지 않고 알리기만 한다.
지운 것은 옮기지 않는다. 엔그램 휴지통에 있는 글은 건너뛴다. 노트의 영역은 더하기만 한다.
글이 걸린 노션 프로젝트가 엔그램에 없으면(짝도 같은 이름도 없으면) 프로젝트를 새로 만든다. 영역은 만들지 않는다.
할 일의 시각은 명료화가 「일정」인 글만 옮긴다(엔그램 할 일에는 시각 칸이 없다).
노션에 올린 그림·파일(노션 주소는 한 시간이면 죽는다)은 노션에서 새 글을 들일 때와 fill 에서 엔그램에 올린다(그림 /img/번호, 파일
/file/번호). 엔그램이 받지 않는 그림(2MB 넘음, HEIC 등)과 512KB 넘는 JPEG 사진은 맥의 sips 로 긴 변 1600px JPEG 로 줄인다. 10MB 넘는 파일과 못 올린 것은 노션 링크로 둔다.
올린 블록과 주소는 상태 파일(files)에 적어, 노션에서 고친 본문을 옮길 때도 같은 주소로 쓴다. 그림·파일 주소 글은 견줄 값에서 뺀다.
노션 회의록은 만든 뒤 하루 동안 실행마다 다시 읽는다. 노션은 요약을 쓰거나 다시 써도(녹음을 이어 가면) 페이지 고친 시각을 바꾸지 않는다.

설정은 옮기기 도구와 같은 ~/engram/config/notion.toml 이고 [sync] 칸이 더 있다:
  since(이 시각 뒤에 고친 것부터. 처음 한 번은 꼭 있어야 한다), url, actor, token_file, state, humans, trash_max, trash_every(분, 60)
  [check] wait(동기화가 끝나기를 기다릴 초, 900), body_max(한 번에 새로 견줄 본문 수, 1000), file(점검 기록, 상태 폴더의 notion-check.json)
장애 기록은 상태 파일 폴더의 incidents.tsv(상태 화면 띠가 읽는다), 출처 notion-sync 와 notion-check.
토큰은 파일에서만 읽고 찍지 않는다. 시험: python3 -m unittest (이 폴더에서).
"""
import argparse
import collections
import copy
import datetime as dt
import difflib
import fcntl
import json
import mimetypes
import os
import re
import subprocess
import sys
import tempfile
import time
import tomllib
import unicodedata
import urllib.error
import urllib.parse
import urllib.request
import zoneinfo

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "notion-migrate"))
import notion_migrate as nm  # noqa: E402

OVERLAP = dt.timedelta(minutes=5)  # 노션의 고친 시각은 분 단위라 앞을 조금 겹쳐 읽는다
AUTHOR = "작성"  # 노션 노트 칸: 봇 / 나(비면 나)
BOT = "봇"
PROPS = {"tasks": ("이름", "담당", "완료", "명료화", "날짜", "진행 상태", "결과", "프로젝트"),
         "notes": ("이름", "프로젝트", nm.AREA, AUTHOR)}
FIELD_KEYS = {"title": ("title",), "body": ("body",), "project": ("project_id",), "status": ("status",), "day": ("day",),
              "when": ("day", "starts_at", "ends_at", "end_day", "tz")}  # 견주는 칸 → 엔그램 변경 기록의 열쇠
TRASH_MAX = 20  # 한 번에 숨길 노션 휴지통 글의 한도. 넘으면 하나도 숨기지 않는다
TRASH_EVERY = 60  # 노션 휴지통을 살피는 간격(분). DB 전체를 읽어야 해서 매번 하지 않는다
NOTES_WAIT = dt.timedelta(days=1)  # 회의록을 다시 읽는 한도(만든 뒤). 넘은 뒤 녹음을 이어 가면 놓친다
NO_TITLE = "제목 없음"
STATUS = {"시작 안 함": "계획중", "진행 중": "진행중", "완료": "완료", "중단": "보류"}  # 노션 프로젝트 「상태」 → 엔그램


def pid(s):
    return s.replace("-", "").lower()


# ───────── 노션 블록 → 마크다운(notion_migrate.md_blocks 의 반대) ─────────

KEPT = {"image", "video", "file", "pdf", "audio", "bookmark", "embed", "link_preview", "equation", *("child_page", "child_database", "unsupported")}
CLOSED = {"child_page", "child_database", "unsupported"}  # 안을 읽지 않는 블록
FLAT = {"column_list", "column", "synced_block", "tab"}  # 자식만 펼쳐 적는 블록
SILENT = {"table_of_contents", "breadcrumb"}
LISTS = {"bulleted_list_item", "numbered_list_item", "to_do", "toggle"}
ICON_CALLOUT = {v: k for k, v in reversed(nm.CALLOUT_ICON.items())}
FILES = {"image", "video", "file", "pdf", "audio"}  # 노션에 올렸으면 엔그램에 올리는 블록
IMAGE_MAX, FILE_MAX = 2 * 1024 * 1024, 10 * 1024 * 1024  # 엔그램이 받는 크기(/image, /file)
IMAGE_TOP = 50 * 1024 * 1024  # 받아서 줄여 볼 그림의 한도
PHOTO_MAX = 512 * 1024  # 이보다 큰 JPEG 사진은 줄인다(폰 사진 3MB 를 그대로 넣으면 시간별 백업이 디스크를 채운다)
SIDES = (1600, 1024)  # 줄일 때 긴 변 픽셀. 1600 으로도 2MB 를 넘으면 1024
REF = re.compile(r"!?\[[^\]]*\]\(/(?:img|file)/\d+\)")  # 엔그램에 올린 그림·파일 주소 글


def fetch(api, block_id):
    """블록의 자식들을 끝까지 읽는다. 하위 페이지·DB 안으로는 들어가지 않는다."""
    out = nm.fetch(api, block_id, deep=False)
    for b in out:
        if b["type"] == "meeting_notes":  # children 가 블록이 아니라 요약·메모·녹취록 블록의 id 다
            d = b["meeting_notes"]
            at = d.get("children") or {}
            d["transcript"], d["children"] = bool(at.get("transcript_block_id")), []
            for key, head in (("summary_block_id", "요약"), ("notes_block_id", "메모")):
                if at.get(key) and (kids := fetch(api, at[key])):
                    d["children"] += [{"type": "heading_2", "id": at[key], "heading_2": {"rich_text": nm.text(head)}}, *kids]
        elif b.get("has_children") and b["type"] not in CLOSED:
            b[b["type"]]["children"] = fetch(api, b["id"])
    return out


def unread(blocks):
    """글을 못 옮기고 노션 링크만 남기는 블록의 종류들."""
    out = set()
    for b in blocks:
        d = b.get(b["type"]) or {}
        if b["type"] == "unsupported" or "rich_text" not in d and b["type"] not in KEPT | FLAT | SILENT | {"divider", "table", "table_row", "meeting_notes"}:
            out.add(b["type"])
        out |= unread(d.get("children") or [])
    return out


def lossy(b):
    """엔그램 본문이 그대로 담지 못하는 블록인가(안에 든 것까지)."""
    d = b.get(b["type"]) or {}
    return (b["type"] in KEPT | FLAT | {"toggle"} or "rich_text" not in d and b["type"] not in ("divider", "table", "table_row", *SILENT)
            or any(map(lossy, d.get("children") or [])))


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
        url = (d.get("external") or {}).get("url") or here
        if REF.fullmatch(f"[]({url})"):  # 엔그램에 올린 것(keep)
            return f"{'!' if t == 'image' else ''}[{re.sub(r'[][]', '', label)}]({url})"
        return f"[{label}]({url})"
    if t == "meeting_notes":
        return "\n\n".join(x for x in (under, f"[녹취록은 노션에서 보기]({here})" if d.get("transcript") or not under else "") if x)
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


LONG = 8000  # 엔그램 API 의 한 쪽(ITEM_PAGE_CHARS). 이보다 긴 본문이 반 넘게 줄면 노션에서 와도 넣지 않는다


def merge_lines(base, mine, theirs):
    """base → theirs 에서 바뀐 줄을 mine 에 옮긴다. 바뀐 줄이 모두 base 와 mine 에 똑같이 있을 때만. 못 하면 None."""
    b, m, t = base.split("\n"), mine.split("\n"), theirs.split("\n")
    at = {}  # base 줄 → 같은 mine 줄
    for tag, i1, i2, j1, _ in difflib.SequenceMatcher(None, b, m, autojunk=False).get_opcodes():
        if tag == "equal":
            at.update(zip(range(i1, i2), range(j1, j1 + i2 - i1)))
    out, last = [], 0
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, b, t, autojunk=False).get_opcodes():
        if tag == "equal":
            continue
        if i2 > i1:  # 고치거나 지운 줄: mine 에서도 이어진 같은 줄이어야 한다
            got = [at.get(k) for k in range(i1, i2)]
            if None in got or got != list(range(got[0], got[0] + len(got))):
                return None
            s, e = got[0], got[-1] + 1
        elif i1 < len(b) and i1 in at:  # 더한 줄: 뒤 줄 앞에
            s = e = at[i1]
        elif i1 == len(b) or i1 - 1 in at:  # 끝이거나 앞 줄 뒤에
            s = e = len(m) if i1 == len(b) else at[i1 - 1] + 1
        else:
            return None
        if s < last:
            return None
        out += m[last:s] + t[j1:j2]
        last = e
    return "\n".join(out + m[last:])


# ───────── 견줄 값 ─────────

def bare(blocks):
    """견줄 글. [[이름]] 은 노션에서 멘션이 되기도, 글자로 남기도 해서 양쪽에서 뺀다. 끝낸 체크 상자는 표시한다.
    엔그램에 올린 그림·파일 주소 글도 뺀다. 노션 그림 블록에는 글이 없다."""
    out = []
    for b in blocks:
        d = b.get(b["type"]) or {}
        out.append("☑" if b["type"] == "to_do" and d.get("checked") else "")
        out.append(nm.plain([{"type": b["type"], b["type"]: {k: v for k, v in d.items() if k != "children"}}]))
        out.append(bare(d.get("children") or []))
    return unicodedata.normalize("NFC", REF.sub("", re.sub(r"\[\[[^\]]*\]\]", "", "".join(out))))


def words(blocks):
    """본문을 견줄 값. 빈 본문은 빈 글."""
    s = bare(blocks)
    return nm.sha(s) if s else ""


def body_words(body, title):
    return words(nm.md_blocks(nm.drop_title(body, title)))


# ───────── 노션에 올린 그림·파일 ─────────

def download(url, top):
    """노션에 올린 파일을 받는다. 서명된 주소라 토큰을 보내지 않는다. top 바이트를 넘으면 None."""
    if not url.startswith("https://"):
        raise OSError("https 가 아닌 주소")
    with urllib.request.urlopen(url, timeout=120) as r:
        raw = r.read(top + 1)
    return None if len(raw) > top else raw


def sniff(raw):
    """엔그램이 받는 그림 종류(머리 바이트로). 아니면 None."""
    if raw.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    if raw.startswith(b"\xff\xd8\xff"):
        return "image/jpeg"
    if raw[:6] in (b"GIF87a", b"GIF89a"):
        return "image/gif"
    if raw[:4] == b"RIFF" and raw[8:12] == b"WEBP":
        return "image/webp"
    return None


def shrink(raw):
    """그림을 JPEG 로 바꾸고 긴 변을 SIDES 까지 줄인다(맥의 sips). 작은 그림은 키우지 않는다. 못 하면 None."""
    with tempfile.TemporaryDirectory() as d:
        src, out = os.path.join(d, "in"), os.path.join(d, "out.jpg")
        with open(src, "wb") as f:
            f.write(raw)
        try:
            r = subprocess.run(["sips", "-g", "pixelWidth", "-g", "pixelHeight", src], capture_output=True, text=True, timeout=60)
            side = max(int(x) for x in re.findall(r"pixel(?:Width|Height): (\d+)", r.stdout))
            for top in SIDES:
                r = subprocess.run(["sips", "-s", "format", "jpeg", "-s", "formatOptions", "80", *(["-Z", str(top)] if side > top else []),
                                    src, "--out", out], capture_output=True, timeout=120)
                if r.returncode == 0 and 0 < os.path.getsize(out) <= IMAGE_MAX:
                    with open(out, "rb") as f:
                        return f.read()
        except (OSError, subprocess.TimeoutExpired, ValueError):
            return None
    return None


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
        'project_id', s.project_id, 'version', i.version, 'by', s.created_by, 'at', s.received_at,
        'said', (select d.said_by from core.documents d where d.id = i.document_id),
        -- 숨긴 글: 마지막으로 상태를 바꾼 이름표와 그 앞 상태(노션에서 되살릴 때 쓴다)
        'hid', case when s.status = 'cancelled' then (select jsonb_build_array(e.actor, (select p.changes ->> 'status' from core.item_events p
                 where p.item_id = s.id and p.changes ? 'status' and p.version < e.version order by p.version desc limit 1))
               from core.item_events e where e.item_id = s.id and e.changes ? 'status' order by e.occurred_at desc, e.version desc limit 1) end
        ) order by s.id), '[]')
      from core.state_at('infinity') s join core.items i using (id) where s.kind <> 'log'""",
    "areas": "select coalesce(jsonb_agg(jsonb_build_array(from_id, to_id)), '[]') from core.links where kind in ('area', 'parent')",
    # 엔그램에서 뗀 영역 연결(별 고치기 등): 뗀 기록이 있고 지금 연결이 없는 (글, 영역). 노션 영역 칸에 남아 있어도 다시 잇지 않는다
    "detached": """select coalesce(jsonb_agg(jsonb_build_array(e.from_id, e.to_id)), '[]')
      from (select distinct from_id, to_id from core.link_events where kind = 'area' and op = 'remove') e
     where not exists (select 1 from core.links l where l.from_id = e.from_id and l.to_id = e.to_id and l.kind = 'area')""",
    "made": """select coalesce(jsonb_object_agg(substr(d.source_key, 8), i.id), '{}')
      from core.documents d join core.items i on i.document_id = d.id where d.actor = :'actor' and d.source_key like 'notion:%'""",
}
CHECK_SQL = {  # 점검만: 노션 페이지 하나에서 엔그램 글이 둘 넘게 생겼나(이름표와 상관없이)
    "sources": """select coalesce(jsonb_object_agg(p, ids), '{}') from (select substr(d.source_key, 8) p, jsonb_agg(distinct i.id) ids
      from core.documents d join core.items i on i.document_id = d.id where d.source_key like 'notion:%' group by 1 having count(distinct i.id) > 1) x""",
}
EVENTS_SQL = """select coalesce(jsonb_agg(jsonb_build_array(e.version, e.actor,
    (select coalesce(jsonb_agg(k), '[]') from jsonb_object_keys(e.changes_slim) k), e.changes ? 'body') order by e.version), '[]')
  from core.item_events e where e.item_id = :id"""
STATE_SQL = """select coalesce(jsonb_object_agg(k, v), '{}') from (select distinct on (k) k, e.changes -> k v
  from core.item_events e, jsonb_object_keys(e.changes) k where e.item_id = :id and e.version <= :v order by k, e.version desc) x"""


def psql(db, queries, **var):
    """읽기 전용 트랜잭션 하나로 묻는다. 돌려주는 것: 물음마다 JSON 값 하나."""
    sql = "begin transaction isolation level repeatable read read only;\n"
    sql += "do $$ begin perform set_config('TimeZone', core.tz(), true); end $$;\n"
    sql += "".join(q + ";\n" for q in queries) + "commit;\n"
    args = [x for k, v in var.items() for x in ("-v", f"{k}={v}")]
    r = subprocess.run(["psql", "-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", *args, "-d", db], input=sql,
                       capture_output=True, text=True, env={**os.environ, "PGOPTIONS": "-c default_transaction_read_only=on"})
    if r.returncode:
        raise SystemExit(f"엔그램 DB 를 못 읽었어요: {r.stderr.strip()[:500]}")
    return list(map(json.loads, r.stdout.splitlines()))


def read_engram(db, actor, extra=None):
    queries = {**SQL, **(extra or {})}
    return dict(zip(queries, psql(db, queries.values(), actor=actor)))


class History:
    """엔그램 변경 기록(읽기만). 글마다 처음 물을 때 한 번 읽는다."""

    def __init__(self, db):
        self.db, self.cache = db, {}

    def events(self, item_id):
        """[(판, 이름표, 바꾼 열쇠들)]. 본문을 바꿨으면 열쇠에 body 가 든다."""
        if item_id not in self.cache:
            rows, = psql(self.db, [EVENTS_SQL], id=int(item_id))
            self.cache[item_id] = [(v, actor, [*keys, *(["body"] if body else [])]) for v, actor, keys, body in rows]
        return self.cache[item_id]

    def state(self, item_id, version):
        """그 판의 엔그램 값들(변경 기록의 열쇠 이름: title, body, status, day, project_id …)."""
        got, = psql(self.db, [STATE_SQL], id=int(item_id), v=int(version))
        return got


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

class Sync:
    """한 번 돌리기. eng 가 None 이면 세기만 하고 상태도 바꾸지 않는다. push 면 엔그램에서 고친 칸을 노션에 쓴다.
    humans 가 있으면(사람 이름표들) 엔그램 변경 기록(history)을 보고 사람이 바꾼 칸만 보낸다. None 이면 누가 바꿨는지 보지 않는다."""

    def __init__(self, api, eng, m, state, data, owners, since, projects=None, push=False, humans=None, history=None, actor="notion-sync"):
        self.api, self.eng, self.state, self.data, self.since, self.push, self.m = api, eng, state, data, since, push, m
        self.humans, self.history, self.actor = None if humans is None else set(humans), history, actor
        state.setdefault("seeds", {})
        self.tz = data["tz"]
        self.items = {it["id"]: it for it in data["items"]}
        self.item_of, self.page_of, self.own = {}, {}, {}  # 페이지 id → 엔그램 번호, 거꾸로, 옮기기가 만든 페이지인가
        self.paired = {}  # 할 일·노트 DB 의 짝 페이지 id → DB(휴지통 살피기와 점검이 쓴다)
        self.wait = []  # 만든 지 하루 안 된 회의록 [(db, 페이지 id)]. 다음 실행에 다시 읽는다
        for key, e in m["pages"].items():
            db, num = key.split(":", 1)
            if num.isdigit():
                self.item_of.setdefault(pid(e["id"]), int(num))
                self.page_of[int(num)] = pid(e["id"])
                self.own[pid(e["id"])] = e.get("own") is not False
                if db in PROPS:
                    self.paired[pid(e["id"])] = db
        for p, num in [*data["made"].items(), *((p, s["id"]) for p, s in state["pages"].items())]:
            self.item_of[p], self.page_of[num] = num, p
            kind = self.items.get(num, {}).get("kind")
            if kind in ("task", "event", "note"):
                self.paired.setdefault(p, "notes" if kind == "note" else "tasks")
        self.actor_of = {v: k for k, v in reversed({**nm.ACTOR, **owners}.items())}
        self.titles = collections.Counter(self.norm(it["title"]) for it in data["items"])
        self.projects = projects or (lambda: {})  # 노션 프로젝트 페이지 id → 페이지(짝이 없는 것이 나올 때만 읽는다)
        self.areas = collections.defaultdict(set)
        for frm, to in data["areas"]:
            if self.items.get(to, {}).get("subkind") == "area":
                self.areas[frm].add(to)
        self.detached = {(frm, to) for frm, to in data.get("detached", [])}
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

    def one(self, db, page, quiet=False, old=False):
        """quiet 는 노션은 그대로이고 엔그램만 바뀐 글이다. old 면 짝 없는 옛 노션 글(since 앞에 만든 것)도 넣는다(fill)."""
        p = pid(page["id"])
        num = self.item_of.get(p)
        if num is None and page["created_time"] < self.since and not old:
            return self.note("짝 없는 옛 노션 글(안 넣음)", page)
        it = self.items.get(num)
        if num is not None and (it is None or it["status"] == "cancelled"):
            return self.note("엔그램에서 지운 글(건너뜀)", page)
        blocks = fetch(self.api, page["id"])
        _, new = self.keep(blocks, page, upload=it is None)  # 짝 글은 이미 올린 것만 엔그램 주소로(본문 고침이 그림을 노션 링크로 되돌리지 않게)
        if it is None:
            num = self.create(db, page, blocks)
            if self.eng:
                self.state.setdefault("files", {}).update(new)
        else:
            self.update(it, p, page, blocks, quiet)
        if db == "notes":
            self.add_areas(num, page)
        # 노션은 회의록 요약을 쓰거나 다시 써도 페이지 고친 시각을 바꾸지 않는다. 요약이 나온 뒤에 녹음을 이어 가도 요약을
        # 통째로 다시 쓰니, 요약 상태와 상관없이 만든 뒤 하루 동안은 실행마다 다시 읽는다
        if any(b["type"] == "meeting_notes" for b in blocks) \
                and dt.datetime.now(dt.timezone.utc) - dt.datetime.fromisoformat(page["created_time"]) < NOTES_WAIT:
            self.note("만든 지 하루 안 된 회의록(다음에 다시 읽음)", page)
            self.wait.append([db, page["id"]])

    def body(self, page, blocks, kind, typed, title, had=True):
        """엔그램에 넣을 본문. 틀 없는 노트는 첫 줄 「# 제목」이 제목이라 그 줄을 붙인다."""
        md = blocks_md(blocks, self.name, page["url"])
        if left := unread(blocks):
            self.note("글을 못 옮겨 링크만 남긴 블록이 있음", page, ", ".join(sorted(left)))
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
        bot = kind == "task" and picked(page, "담당") not in (None, nm.ME) or kind == "note" and picked(page, AUTHOR) == BOT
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
        self.note({"task": "새 할 일(봇)" if bot else "새 할 일(나)", "event": "새 일정", "note": "새 노트(봇)" if bot else "새 노트"}[kind], page)
        if not self.eng:
            return None
        out = self.eng.call("POST", "/capture", {"source_key": f"notion:{p}", "said_by": "bot" if bot else "user", "text": f"{title}\n\n{body}",
                                                 "items": [it], "occurred_at": page["created_time"]})
        num = out["items"][0]["id"]
        self.item_of[p], self.page_of[num] = num, p
        self.items[num] = {"id": num, "kind": kind, "title": title, "project_id": it.get("project_id"), "status": "active"}
        self.titles[self.norm(title)] += 1
        self.state["pages"][p] = {"id": num, "v": out["items"][0].get("version"), "base": {f: [n[f], e[f]] for f in n}}
        return num

    def who(self, it, f, seen):
        """seen 판 뒤에 엔그램에서 f 칸을 바꾼 쪽. 이 도구가 쓴 것(노션에서 온 것)은 세지 않는다. 돌려주는 것:
        ("human", 판) 사람이 마지막으로 바꿈 / ("after", 사람이 마지막으로 바꾼 판) 사람 뒤에 봇이 또 바꿈 /
        ("bot", None) 봇만 바꿈 / ("none", None) 바꾼 기록이 없다. seen 이 None 이면(언제 맞췄는지 모름) 기록 전체를 보고 after 는 없다."""
        if self.humans is None:  # 누가 바꿨는지 보지 않는다(예전처럼 모두 사람으로)
            return "human", None
        keys = set(FIELD_KEYS[f]) | ({"body"} if f == "title" and it["kind"] == "note" else set())  # 노트 제목은 본문 첫 줄에서도 바뀐다
        evs = [(v, a) for v, a, ks in self.history.events(it["id"])
               if v <= it["version"] and (seen is None or v > seen) and a != self.actor and keys & set(ks)]
        if not evs:
            return "none", None
        if evs[-1][1] in self.humans:
            return "human", evs[-1][0]
        human = [v for v, a in evs if a in self.humans]
        return ("after", human[-1]) if human and seen is not None else ("bot", None)

    def at_version(self, it, version):
        """사람이 마지막으로 저장한 판의 엔그램 글."""
        old = self.history.state(it["id"], version)
        return {**it, **{k: v for k, v in old.items() if k in it and k not in ("id", "kind", "version")}}

    def was_md(self, it, page, st, seen):
        """노션 본문이 지난번 맞출 때의 글(마크다운, 제목 줄 없이). 모르면 None.
        mirror 가 있으면 그것. 없으면 그때 두 본문이 같았을 때만 그 판의 엔그램 본문을 노션 모양으로 바꿔 쓴다."""
        if st.get("mirror") is not None:
            return st["mirror"]
        b = st["base"].get("body")
        if not (b and b[0] == b[1]) or seen is None or not self.history:
            return None
        old = self.history.state(it["id"], seen)
        title = old.get("title") or it["title"]
        return blocks_md(nm.md_blocks(nm.drop_title(old.get("body") or "", title), self.resolve), self.name, page["url"])

    def update(self, it, p, page, blocks, quiet=False):
        st = self.state["pages"].get(p) or {"base": {}}
        n, e = from_notion(page, it["kind"], blocks, self.tz), from_engram(it, self.page_of, self.tz)
        base, holds, changes, send, first = dict(st["base"]), {}, {}, [], not st["base"]
        seed = self.state["seeds"].get(p, {}).get("e", {}) if first else {}
        # 엔그램 변경을 어느 판까지 따져 두었나. 그 뒤 기록으로 누가 바꿨는지 본다
        seen = self.state["seeds"].get(p, {}).get("v", st.get("v")) if first else st.get("seen", st.get("v"))
        later = {}  # 사람이 고친 뒤 봇이 또 고친 칸 → 사람이 마지막으로 저장한 판
        # 본문의 견줄 값은 첫 줄의 제목을 빼고 센다. 제목만 바뀌었는데 본문도 바뀐 것으로 보이지 않게 옛 제목으로도 세어 본다
        old = {f: base[f][1] for f in ("title", "body") if f in base} or seed
        if old.get("title") and e["body"] != old.get("body") == body_words(it["body"], old["title"]):
            e["body"] = old["body"]
        for f in n:
            was = base.get(f)
            if first and f in seed and (quiet or e[f] != seed[f]):  # 처음 견주지만 엔그램의 옛 값은 안다
                was = [n[f] if quiet else seed[f], seed[f]]
            what = decide(was, n[f], e[f])
            by, at = self.who(it, f, seen) if what in ("engram", "both") and was else ("human", None)
            if what == "both" and by in ("human", "after"):
                holds[f] = {"notion": n[f], "engram": e[f]}
                self.note("보류(같은 칸을 양쪽에서 고침)", page, f)
            elif what == "engram" and was and by in ("human", "after"):
                send.append(f)
                if by == "after":
                    later[f] = at
            elif what == "engram" and was:  # 봇이 엔그램에서만 고친 칸: 보내지 않고 맞춘 것으로 적는다
                self.count["봇이 엔그램에서 고친 칸(노션에 안 보냄)" if by == "bot" else "엔그램 기록에 없는 차이(노션에 안 보냄)"] += 1
                base[f] = [n[f], e[f]]
            elif what == "notion" and f == "title" and not n[f]:
                pass
            elif what == "notion" and f == "body" and first and not self.own.get(p, True):
                self.note("본문이 다른 기존 글(그대로 둠)", page)
                base[f] = [n[f], e[f]]
            elif what == "both" and f == "body" and (was_md := self.was_md(it, page, st, seen)) is None:
                holds[f] = {"notion": n[f], "engram": e[f]}  # 노션 본문이 고치기 전에 어땠는지 몰라 고친 줄을 못 가른다
                self.note("보류(봇이 고친 본문을 노션에서도 고침, 노션의 옛 본문을 모름)", page, f)
            elif what in ("notion", "both"):  # both 면 엔그램 쪽은 봇: 노션 값을 넣는다(본문은 노션에서 고친 줄만)
                if what == "both":
                    self.count["봇이 고친 칸을 노션에서도 고침(노션 값을 넣음)"] += 1
                new = self.change(f, n, page, it, blocks, was_md if what == "both" and f == "body" else st.get("mirror"))
                if new is not None:
                    changes.update(new)
                    base[f] = [n[f], body_words(new["body"], n["title"] or it["title"]) if f == "body" else n[f]]
            else:
                base[f] = [n[f], e[f]]
        if changes:
            self.note("고칠 글", page, ", ".join(sorted(changes)))
        if send:
            self.note("노션에 보낼 고친 글", page, ", ".join(send) + (f" (사람이 저장한 판: {later})" if later else ""))
        if not changes and not send:
            self.count["그대로"] += 1
        if not self.eng:
            return
        version = it["version"]
        if changes:
            out = self.eng.call("PUT", "/item", {"id": it["id"], "expected_version": version, "changes": changes,
                                                 "said_by": "bot", "whole_body": True})
            version = (out.get("item") or {}).get("version")
        left, sent_md = dict.fromkeys(send), None
        if self.push:
            for f in send:
                got = self.send(f, self.at_version(it, later[f]) if f in later else it, page, blocks)
                if got is not None:
                    base[f] = [got[0], e[f]]
                    sent_md = got[1] if f == "body" else sent_md
                    del left[f]
        if "body" not in changes and base.get("body", [0, 0])[1] == e["body"]:
            base["body"] = [base["body"][0], body_words(it["body"], changes.get("title", it["title"]))]
        for f in left:  # 아직 못 보낸 칸: 지난번 두 값을 남겨 다음에 다시 견준다
            base.setdefault(f, [n[f] if quiet else seed.get(f), seed.get(f)])
        # 노션 본문 글: 두 본문이 다른 채 맞췄을 때만 둔다. 노션에서 고치면 이것과 견줘 고친 줄만 엔그램에 옮긴다
        b, mirror = base.get("body"), st.get("mirror")
        if not b or b[0] == b[1]:
            mirror = None
        elif sent_md is not None:
            mirror = sent_md
        elif n["body"] == b[0]:
            mirror = blocks_md(blocks, self.name, page["url"])
        # 못 보낸 칸이 있으면 v 를 비워 둔다. 그러면 노션이 그대로여도 다음에 다시 본다.
        # 못 보냈거나 보류가 있으면 seen 을 올리지 않는다(다음에도 사람이 고친 칸인 줄 알게)
        self.state["pages"][p] = {"id": it["id"], "v": None if left else version, "base": base, "seen": seen if left or holds else version,
                                  **({"holds": holds} if holds else {}), **({"mirror": mirror} if mirror is not None else {})}
        self.state["seeds"].pop(p, None)
        if p in self.state.get("mirror_tried", []):
            self.state["mirror_tried"].remove(p)

    # ── 엔그램 → 노션

    def resolve(self, ref):
        """본문의 [[이름]] 이 가리키는 노션 페이지 id."""
        if re.fullmatch(r"#\d{1,18}", ref):
            return self.page_of.get(int(ref[1:]))
        found = [i for i, it in self.items.items() if self.norm(it["title"]) == self.norm(ref.split("#")[0])]
        return self.page_of.get(found[0]) if len(found) == 1 else None

    def send(self, f, it, page, blocks):
        """엔그램에서 고친 칸 하나를 노션에 쓴다. 돌려주는 것: [그 뒤 노션 값](본문이면 [값, 노션 본문 글]). 쓰지 못하면 None."""
        if f == "body":
            return self.send_body(it, page, blocks)
        e = from_engram(it, self.page_of, self.tz)[f]
        if f == "project" and e is None and it["project_id"]:
            return self.note("노션에 짝이 없는 프로젝트(못 보냄)", page)
        if f == "title":
            props = {"이름": {"title": nm.text(e)}}
        elif f == "status":
            props = {"완료": {"checkbox": e == "done"}}
            if e == "blocked" or picked(page, "진행 상태") == "보류" or e == "done":
                props["진행 상태"] = {"select": {"name": "보류"} if e == "blocked" else None}
        elif f == "day":
            props = {"날짜": {"date": {"start": e} if e else None}}
        elif f == "when":
            props = {"날짜": {"date": nm.event_date(it, self.tz)}}
        else:
            props = {"프로젝트": {"relation": [{"id": e}] if e else []}}
        self.api.call("PATCH", f"/v1/pages/{page['id']}", {"properties": props})
        return [e]

    def send_body(self, it, page, blocks):
        """본문에서 달라진 블록만 갈아 끼운다. 새 블록을 먼저 넣고 옛 블록을 지워, 중간에 멈춰도 글이 사라지지 않는다."""
        new = nm.md_blocks(nm.drop_title(it["body"], it["title"]), self.resolve)
        same = lambda b: f"{b['type']} {bare([b])}"
        was, owner = [], []  # 지금 노션 본문을 가져올 때와 같은 모양으로 바꾼 줄들과, 그 줄이 나온 노션 블록
        for b in blocks:
            for c in nm.md_blocks(block_md(b, self.name, page["url"]), self.resolve):
                was.append(same(c))
                owner.append(b)
        steps = [x for x in difflib.SequenceMatcher(None, was, [same(b) for b in new], autojunk=False).get_opcodes() if x[0] != "equal"]
        cut = {k for _, i, j, _, _ in steps for k in range(i, j)}
        gone = {owner[k]["id"]: owner[k] for k in sorted(cut)}
        # 한 블록에서 나온 줄들 사이에 넣거나 그 일부만 지울 수는 없다
        split = any(0 < i < len(owner) and i == j and owner[i - 1] is owner[i] for _, i, j, _, _ in steps)
        if split or any(map(lossy, gone.values())) or any(b["id"] in gone and k not in cut for k, b in enumerate(owner)):
            return self.note("노션에만 있는 모양이 걸린 본문(못 보냄)", page)
        for _, i, _, k, to in steps:
            at = {"type": "after_block", "after_block": {"id": owner[i - 1]["id"]}} if i else {"type": "start"}
            for part in nm.batches(new[k:to]):
                made = self.api.call("PATCH", f"/v1/blocks/{page['id']}/children", {"children": part, "position": at})["results"]
                at = {"type": "after_block", "after_block": {"id": made[-1]["id"]}}
        for block_id in gone:
            self.api.call("DELETE", f"/v1/blocks/{block_id}")
        after = fetch(self.api, page["id"])
        return [words(after), blocks_md(after, self.name, page["url"])]

    def edited(self, skip):
        """지난번 뒤로 엔그램에서 바뀐 글의 노션 페이지 id. 방금 노션에서 온 것(skip)은 이미 봤다."""
        known = {**self.state["seeds"], **self.state["pages"]}
        return [(("notes" if it["kind"] == "note" else "tasks"), p) for p, st in known.items()
                if p not in skip and (it := self.items.get(st["id"])) and it.get("version") != st.get("v") and it["status"] != "cancelled"]

    def seed(self):
        """아직 견준 적 없는 짝의 엔그램 값을 적어 둔다. 나중에 엔그램에서 고치면 어느 칸이 바뀌었는지 이것으로 안다."""
        for p, num in self.item_of.items():
            it = self.items.get(num)
            if it and it["kind"] in ("task", "event", "note") and "version" in it and p not in self.state["pages"] and p not in self.state["seeds"]:
                self.state["seeds"][p] = {"id": num, "v": it["version"], "e": from_engram(it, self.page_of, self.tz)}

    def fresh(self, actor, day_types):
        """엔그램에서 새로 쓴, 노션에 짝이 없는 글. humans 가 있으면 사람이 쓴 것만(봇이 쓴 것은 세기만 한다)."""
        since = dt.datetime.fromisoformat(self.since)
        new = [it for it in self.data["items"] if it["kind"] in ("task", "event", "note") and it["id"] not in self.page_of
               and it["status"] != "cancelled" and it["by"] != actor and it["type"] not in ("기억", *day_types)
               and dt.datetime.fromisoformat(it["at"]) >= since]
        if self.humans is None:
            return new
        bots = sum(it["by"] not in self.humans for it in new)
        if bots:
            self.count["봇이 엔그램에 새로 쓴 글(노션에 안 보냄)"] = bots
        return [it for it in new if it["by"] in self.humans]

    def send_new(self, items, full, save):
        """새 글을 옮기기 도구와 같은 모양으로 노션에 만든다. full 은 옮기기 도구가 읽는 자료(nm.read_db)."""
        nm.STOPPED = set()  # 옮길 때 멈춰 두었던 프로젝트의 글도 이제는 보낸다
        specs, target = nm.plan(full, self.since[:10])
        specs = {sp["ids"][0]: sp for sp in specs}
        for sp in specs.values():
            if sp["db"] == "notes" and self.humans is not None:  # 사람이 쓴 글만 보내니 「작성」은 나
                sp["props"][AUTHOR] = nm.value("select", nm.ME)
        where = {"note": "notes", "task": "tasks", "event": "tasks"}
        pages = dict(self.m["pages"])
        for num, p in self.page_of.items():
            it = self.items.get(num) or {}
            pages[f"{where.get(it.get('kind')) or ('areas' if it.get('subkind') == 'area' else 'projects')}:{num}"] = {"id": p}
        m, going = {"dbs": self.m["dbs"], "pages": pages}, self.state.setdefault("sending", {})
        tpl = nm.templates(self.api, m, {sp["db"] for sp in specs.values() if sp["ids"][0] in {it["id"] for it in items}} & set(PROPS)) if self.eng else {}
        for it in items:
            sp, num = specs.get(it["id"]), str(it["id"])
            page = {"url": f"engram:{num}", "properties": {"이름": {"type": "title", "title": [{"plain_text": it["title"]}]}}}
            if not sp or sp["db"] not in PROPS:
                self.note("노션에 보내지 않는 글", page)
                continue
            self.note("노션에 보낼 새 글", page)
            if not self.eng:
                continue
            try:
                if "id" in going.get(num, {}):  # 지난번에 만들다 멈춘 페이지를 잇는다
                    pages[sp["key"]] = going[num]
                elif num in going and (found := self.half_made(sp["db"], it["title"], going[num]["at"])):
                    pages[sp["key"]] = going[num] = {"id": found, "p": "", "b": "?", "t": "wait"}
                elif found := self.half_made(sp["db"], it["title"], self.since):
                    # 상태 파일을 잃으면 예전에 보낸 글도 새 글로 보인다. 같은 제목의 짝 없는 페이지가 있으면 만들지 않고 짝만 잇는다.
                    # 노션에서 온 글은 source_key 로 짝이 있으니, since 뒤에 생긴 짝 없는 페이지는 이 도구가 만든 것이다.
                    # 본문과 칸은 쓰지 않는다. 다음 실행이 처음 견주는 글로 보고 다른 칸은 노션 값을 따른다.
                    self.item_of[pid(found)], self.page_of[it["id"]] = it["id"], pid(found)
                    self.state["pages"][pid(found)] = {"id": it["id"], "v": None, "base": {}}
                    self.note("노션에 이미 있던 글(짝만 이음)", page)
                    save()
                    continue
                else:
                    going[num] = {"at": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:00.000Z")}
                    save()

                def keep(num=num, key=sp["key"]):
                    going[num] = pages[key]
                    save()

                for final in (False, True):
                    nm.sync(sp, self.api, m, keep, target, final, tpl)
                got = self.api.call("GET", f"/v1/pages/{pages[sp['key']]['id']}")
                n, e, p = from_notion(got, it["kind"], fetch(self.api, got["id"]), self.tz), from_engram(it, self.page_of, self.tz), pid(got["id"])
            except (OSError, Failed, SystemExit) as x:
                self.note("실패(다음에 다시)", page, str(x))
                continue
            self.item_of[p], self.page_of[it["id"]] = it["id"], p
            self.state["pages"][p] = {"id": it["id"], "v": it["version"], "base": {f: [n[f], e[f]] for f in n}}
            del going[num]
            save()

    def half_made(self, db, title, at):
        """만들라고 보냈는데 답을 못 받은 페이지가 노션에 생겼는지 제목과 만든 시각으로 찾는다."""
        flt = {"and": [{"property": "이름", "title": {"equals": title}}, {"timestamp": "created_time", "created_time": {"on_or_after": at}}]}
        found = [r["id"] for r in nm.rows(self.api, self.m["dbs"][db]["ds"], "이름", filter=flt) if pid(r["id"]) not in self.item_of]
        if len(found) > 1:
            raise Failed(f"노션에 같은 제목이 {len(found)}개라 어느 것이 이 글인지 몰라요")
        return found[0] if found else None

    def change(self, f, n, page, it, blocks, was=None):
        """노션에서 바뀐 칸 하나를 엔그램의 바꿀 값으로. 넣을 수 없으면 None. was 는 노션의 옛 본문(merge_body)."""
        v = n[f]
        if f == "project":
            to = self.project(v, page) if v else None
            return {"project_id": to} if to or not v else None
        if f == "body":
            return self.merge_body(n, page, it, blocks, was)
        if f == "when":
            if not v:  # 일정은 날이 꼭 있어야 한다
                self.note("날짜를 지운 일정(그대로 둠)", page)
                return None
            local = when(raw(page, "날짜"), it["tz"] or self.tz)
            return dict(zip(("day", "starts_at", "end_day", "ends_at"), local))
        return {f: v}

    def merge_body(self, n, page, it, blocks, was=None):
        """노션에서 고친 줄만 엔그램 본문에 옮긴다. 넣을 수 없으면 None.
        엔그램 본문을 노션 모양으로 바꿨다 되돌린 글(지금 노션이 보여 줄 글)을 바탕으로, 노션 글과 견줘 바뀐 줄을 찾는다.
        두 본문이 다른 채 맞춘 글(봇이 엔그램에만 쓴 줄이 있는 글 등)은 was(노션의 옛 본문)를 바탕으로 해서 엔그램에만 있는 줄을 지킨다.
        노션이 못 담는 모양([[이름|별칭]], 깊은 목록, 번호, 빈 줄 등)은 바탕과 엔그램이 다른 줄로 남고, 노션에서 고치지 않았으면 그대로 둔다.
        노션 고침이 그런 줄에 걸리면 본문을 통째로 바꾸지 않고 알린다."""
        had = bool(re.match(r"#[ \t]", it["body"]))
        title = n["title"] or it["title"]
        theirs = self.body(page, blocks, it["kind"], it["type"], title, had)
        base = was if was is not None else blocks_md(nm.md_blocks(nm.drop_title(it["body"], it["title"]), self.resolve), self.name, page["url"])
        if it["kind"] == "note" and not it["type"] and (had or re.match(r"#[ \t]", base)):
            base = f"# {it['title']}\n\n{base}".rstrip()
        out = theirs if base == it["body"] else merge_lines(base, it["body"], theirs)
        if out is None:
            return self.note("노션 고침이 엔그램에만 있는 모양에 걸린 본문(못 넣음)", page)
        if len(it["body"]) >= LONG and len(out) < len(it["body"]) // 2:
            return self.note("긴 본문이 반 넘게 줄어드는 고침(못 넣음)", page, f"{len(it['body'])}자 → {len(out)}자")
        return {"body": out}

    def add_areas(self, num, page):
        """노션 노트의 영역 가운데 엔그램 노트에 없는 것을 잇는다. 프로젝트를 거쳐 이미 걸린 영역은 뺀다.
        엔그램에서 뗀 영역(뗀 기록이 있고 지금 연결이 없음)은 다시 잇지 않는다: 새 화면에서 사람이 잘못 붙은 별을 뗀 것이
        노션 영역 칸에 남아 있다고 되살아나지 않게. 노션 영역 칸은 고치지 않는다(엔그램 영역은 노션으로 보내지 않는다)."""
        it = self.items.get(num) or {}
        have = {self.page_of.get(a) for a in self.areas[num] | self.areas[it.get("project_id")]}
        for r in raw(page, nm.AREA) or []:
            to = self.item_of.get(pid(r["id"]))
            if self.items.get(to, {}).get("subkind") != "area":
                self.note("엔그램에 없는 영역", page, pid(r["id"]))
            elif pid(r["id"]) not in have and (num, to) in self.detached:
                self.count["엔그램에서 뗀 영역(다시 안 붙임)"] += 1
            elif pid(r["id"]) not in have:
                self.count["이을 영역"] += 1
                if self.eng:
                    self.eng.call("POST", "/link", {"from": num, "to": to, "kind": "area", "props": {}})

    def fill_mirrors(self, limit):
        """본문이 다른 채 맞췄는데 노션 본문 글(mirror)이 없는 짝(이 판 앞에 맞춘 것)에 한 번에 limit 개씩 채운다.
        노션 본문이 맞춘 때 그대로일 때만. 그래야 나중에 노션에서 고쳐도 엔그램에만 있는 줄을 덮지 않는다."""
        tried = self.state.setdefault("mirror_tried", [])
        for p, st in self.state["pages"].items():
            b, it = (st.get("base") or {}).get("body"), self.items.get(st["id"])
            if limit <= 0:
                break
            if not b or b[0] == b[1] or "mirror" in st or p in tried or not it or it["status"] == "cancelled":
                continue
            limit -= 1
            try:
                blocks = fetch(self.api, p)
            except (Failed, OSError):
                continue
            self.keep(blocks, None, upload=False)
            if words(blocks) == b[0]:
                st["mirror"] = blocks_md(blocks, self.name, f"https://app.notion.com/p/{p}")
                self.count["노션 본문 글을 채운 짝"] += 1
            else:  # 노션에서 그 뒤 고쳤다. 그 페이지를 맞출 때 채운다
                tried.append(p)

    def missing(self, live):
        """짝인데 노션 할 일·노트 DB 에 없는 페이지와 엔그램 글(엔그램에서 이미 숨긴 것은 뺀다). 끝낸 할 일은 세기만 한다."""
        out = []
        for p in sorted(self.paired):
            it = self.items.get(self.item_of.get(p))
            if p in live or not it or it["status"] == "cancelled":
                continue
            if it["kind"] == "task" and it["status"] == "done":  # 끝낸 일을 취소로 바꾸면 기록의 뜻이 달라진다
                self.count["노션에서 지운 끝낸 할 일(그대로 둠)"] += 1
                continue
            out.append((p, it))
        return out

    def sweep(self, live, limit):
        """노션 휴지통에 간 짝 글을 엔그램에서 숨기고(상태 cancelled), 이 도구가 숨긴 글이 노션에 다시 있으면 되살린다.
        live: 할 일·노트 DB 에 지금 있는 페이지 id → (DB, 페이지). 돌려주는 것: 숨길 글이 limit 를 넘어 멈췄으면 그 수, 아니면 0."""
        gone = self.missing(live)
        if len(gone) > limit:  # 노션 DB 를 잘못 읽었거나 한꺼번에 지웠다. 하나도 숨기지 않는다
            self.count["멈춤: 노션에서 지운 글이 한도보다 많음(숨기지 않음)"] = len(gone)
            return len(gone)
        for p, it in gone:
            try:
                page = self.api.call("GET", f"/v1/pages/{p}")
            except (Failed, OSError):  # 403·404·끊김: 지운 것으로 보지 않는다
                self.count["노션에서 못 읽은 짝 글(그대로 둠)"] += 1
                continue
            if page.get("in_trash") is not True:
                self.count["노션 DB 밖에 있는 짝 글(그대로 둠)"] += 1
                continue
            self.hide(it, page, "cancelled", "노션에서 지운 글(엔그램에서 숨김)")
        for p, (_, page) in live.items():
            it = self.items.get(self.item_of.get(p))
            if p not in self.paired or not it or it["status"] != "cancelled":
                continue
            actor, prev = it.get("hid") or (None, None)
            if actor != self.actor:  # 엔그램에서 사람이나 봇이 숨긴 글은 그대로(점검이 보여 준다)
                continue
            self.hide(it, page, prev if prev and prev != "cancelled" else "todo" if it["kind"] == "task" else "active",
                      "노션에서 되살린 글(엔그램도 되살림)")
        return 0

    def hide(self, it, page, status, what):
        self.note(what, page, f"#{it['id']} → {status}")
        if not self.eng:
            return
        try:
            out = self.eng.call("PUT", "/item", {"id": it["id"], "expected_version": it["version"], "changes": {"status": status}, "said_by": "bot"})
        except Rejected as x:
            return self.note("엔그램이 받지 않음", page, str(x))
        except OSError as x:  # 다음에 살필 때 다시
            return self.note("실패(다음에 다시)", page, str(x))
        it.update(status=status, version=(out.get("item") or {}).get("version", it["version"]))

    # ── 노션에 올린 그림·파일

    def keep(self, blocks, page, upload):
        """노션에 올린 그림·파일 블록이 엔그램 주소를 가리키게 고친다. 이미 올린 것은 상태 파일(files)의 주소를 쓰고, upload 면 새로 올린다.
        돌려주는 것: (엔그램 주소를 가리키게 된 블록들, 새로 올린 [(블록 id, 주소)]). 새 주소는 글을 넣은 뒤에 상태 파일에 적는다
        (못 넣으면 그 그림은 본문에 없어 엔그램이 며칠 뒤 치운다)."""
        files, kept, new = self.state.get("files") or {}, [], []
        for b in blocks:
            t, d = b["type"], b.get(b["type"]) or {}
            k, n = self.keep(d.get("children") or [], page, upload)
            kept, new = kept + k, new + n
            if t not in FILES or d.get("type") != "file":
                continue
            ref = files.get(pid(b["id"]))
            if not ref and upload and (ref := self.put(t, d, page)):
                new.append((pid(b["id"]), ref))
            if ref:
                d["external"] = {"url": ref}
                kept.append(b)
        return kept, new

    def put(self, t, d, page):
        """노션에 올린 그림·파일 하나를 엔그램에 올린다. 돌려주는 것: /img/번호 또는 /file/번호. 못 하면 None(노션 링크로 둔다)."""
        img, kind = t == "image", "그림" if t == "image" else "파일"
        if not self.eng:
            self.count[f"올릴 {kind}"] += 1
            return "/img/0" if img else "/file/0"
        url = d["file"]["url"]
        try:
            raw = download(url, IMAGE_TOP if img else FILE_MAX)
            if raw is None:
                return self.note(f"너무 커서 못 올린 {kind}(노션 링크로 둠)", page)
            if img:
                mime = sniff(raw)
                if not mime or len(raw) > IMAGE_MAX or (mime == "image/jpeg" and len(raw) > PHOTO_MAX):
                    raw, mime = shrink(raw), "image/jpeg"
                    if raw is None:
                        return self.note("JPEG 로 못 줄인 그림(노션 링크로 둠)", page)
                    self.count["JPEG 로 줄인 그림"] += 1
                ref = f"/img/{self.eng.call('POST', '/image', {'mime': mime, 'hex': raw.hex()})['id']}"
            else:
                name = d.get("name") or urllib.parse.unquote(os.path.basename(urllib.parse.urlparse(url).path))
                name = d["name"] = re.sub(r"[\x00-\x1f\x7f/\\]", "", name).strip()[:200] or "파일"
                body = {"name": name, "mime": mimetypes.guess_type(name)[0] or "", "hex": raw.hex()}
                ref = f"/file/{self.eng.call('POST', '/file', body)['id']}"
        except (OSError, Rejected) as x:
            return self.note(f"못 올린 {kind}(노션 링크로 둠)", page, str(x)[:200])
        self.count[f"올린 {kind}"] += 1
        return ref

    def attach(self, it, page):
        """짝 글: 노션에 올린 그림·파일 가운데 엔그램 본문에 없는 것을 엔그램에 올려 본문 끝에 붙인다.
        노션에서 고친 것을 아직 맞추지 않은 글은 건너뛴다(맞춘 뒤 다시 돌리면 한다)."""
        p = pid(page["id"])
        st = self.state["pages"].get(p)
        blocks = fetch(self.api, page["id"])
        b = ((st or {}).get("base") or {}).get("body")
        if b and words(blocks) != b[0]:
            return self.note("노션에서 고친 것을 아직 맞추지 않은 짝 글(그림은 다음에)", page)
        kept, new = self.keep(blocks, page, upload=True)
        lines = [block_md(x, self.name, page["url"]) for x in kept if f"({x[x['type']]['external']['url']})" not in it["body"]]
        if not lines:
            return
        self.note("그림·파일을 붙일 짝 글", page, f"#{it['id']} {len(lines)}개")
        if not self.eng:
            return
        body = "\n\n".join(x for x in (it["body"].rstrip(), *lines) if x)
        out = self.eng.call("PUT", "/item", {"id": it["id"], "expected_version": it["version"], "changes": {"body": body},
                                             "said_by": "bot", "whole_body": True})
        version = (out.get("item") or {}).get("version")
        self.state.setdefault("files", {}).update(new)
        # 그림 주소 글은 견줄 값에 안 들어가 맞춘 값은 그대로다. 맞춘 판만 올려, 동기화가 이 고침을 엔그램 쪽 고침으로 다시 보지 않게 한다
        for rec in (st, self.state["seeds"].get(p)):
            if rec and rec.get("v") == it["version"] and version:
                rec["v"] = version
        if st and st.get("mirror") is not None:  # 노션 본문 글도 같은 주소로(나중에 노션에서 고친 줄을 옮길 때 그림 줄이 같아야 한다)
            st["mirror"] = blocks_md(blocks, self.name, page["url"])
        it.update(body=body, version=version or it["version"])

    def fill(self, live, save):
        """노션에만 있는 것 들이기. live: 할 일·노트 DB 에 지금 있는 페이지 id → (DB, 페이지)."""
        notes = {self.norm(" ".join(it["title"].split())) for it in self.data["items"] if it["kind"] == "note"}
        made = set()
        for p, (db, page) in live.items():
            if db != "notes" or p in self.item_of or page["created_time"] >= self.since:
                continue
            if self.norm(" ".join(nm.title_of(page).split())) in notes:
                self.note("엔그램에 제목이 같은 노트가 있는 옛 노션 노트(안 넣음)", page)
                continue
            self.run([(db, page)], old=True)
            made.add(p)
            save()
        for p, (db, page) in live.items():
            it = self.items.get(self.item_of.get(p))
            if p in made or not it or it["status"] == "cancelled" or "version" not in it:
                continue
            try:
                self.attach(it, page)
            except Rejected as x:
                self.note("엔그램이 받지 않음", page, str(x))
            except (OSError, Failed) as x:
                self.note("실패(다음에 다시)", page, str(x))
            save()

    def run(self, pages, quiet=False, old=False):
        """[(db, 페이지)] 를 하나씩. 돌려주는 것: 다음에 다시 할 페이지 id 들."""
        again = []
        for db, page in pages:
            try:
                self.one(db, page, quiet, old)
            except Rejected as x:
                self.note("엔그램이 받지 않음", page, str(x))
            except (OSError, Failed) as x:
                self.note("실패(다음에 다시)", page, str(x))
                again.append([db, page["id"]])
        return again


class Failed(Exception):
    """노션 요청 하나의 실패. 옮기기 도구는 SystemExit 로 멈추지만 여기서는 그 글만 미룬다."""


class Notion(nm.Notion):
    """write 가 아니면 읽기만 한다. 쓰는 요청은 보내지 않고 멈춘다."""

    def __init__(self, token, write=False):
        super().__init__(token=token)
        self.write = write

    def call(self, method, path, body=None):
        if not (self.write or method == "GET" or method == "POST" and path.split("?")[0].endswith("/query")):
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


def live_pages(api, m, props=None):
    """할 일·노트 DB 에 지금 있는 페이지(휴지통에 간 것은 오지 않는다). props 가 없으면 제목만."""
    return {pid(r["id"]): (db, r) for db in PROPS for r in nm.rows(api, m["dbs"][db]["ds"], *(props or {}).get(db, ("이름",)))}


def incident(state_dir, source, fail, text):
    """장애 기록 한 줄(engram-base incidents::record 와 같은 규칙): 그 출처의 직전 줄과 같으면 안 쓰고, ok 는 직전이 fail 일 때만."""
    path, text = os.path.join(state_dir, "incidents.tsv"), re.sub(r"[\t\r\n]", " ", text)
    last = None
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f.read().splitlines()[-300:]:
                at = line.split("\t", 3)
                if len(at) >= 3 and at[1] == source and at[2] in ("fail", "ok"):
                    last = (at[2] == "fail", at[3] if len(at) > 3 else "")
    except FileNotFoundError:
        pass
    if last == (fail, text) or not fail and not (last and last[0]):
        return
    now = dt.datetime.now(zoneinfo.ZoneInfo("Asia/Seoul")).strftime("%Y-%m-%dT%H:%M:%S+09:00")
    try:
        fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
        with os.fdopen(fd, "a", encoding="utf-8") as f:
            f.write(f"{now}\t{source}\t{'fail' if fail else 'ok'}\t{text}\n")
    except OSError:
        pass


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


def settings(path):
    """설정, 상태 파일 자리, since, 짝 기록, 노션 토큰."""
    with open(path, "rb") as f:
        conf = tomllib.load(f)
    sync = conf.get("sync") or {}
    state_path = os.path.expanduser(sync.get("state") or f"{nm.HOME}/state/notion-sync.json")
    first = sync.get("since")
    if not first:
        raise SystemExit("설정 [sync] 의 since 가 없어요(이 시각 뒤에 고친 것부터 가져와요)")
    first = dt.datetime.fromisoformat(str(first))
    if first.tzinfo is None:
        raise SystemExit("since 에 시간대를 붙여요(예: 2026-01-31T09:00:00+09:00)")
    map_path = os.path.expanduser(conf.get("map") or f"{nm.HOME}/state/notion-map.json")
    m = nm.load_map(map_path)
    if set(PROPS) - set(m["dbs"]) or "projects" not in m["dbs"]:
        raise SystemExit(f"짝 파일 {map_path} 에 DB 가 없어요. 같은 글을 두 번 넣지 않게 멈춰요")
    tok = read_file(conf.get("token_file") or f"{nm.HOME}/config/notion-token")
    if not tok:
        raise SystemExit("노션 토큰 파일이 없어요")
    return conf, sync, state_path, first, m, tok


def iso(t):
    return t.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("command", choices=["pull", "sync", "fill", "check"])
    ap.add_argument("--config", default=f"{nm.HOME}/config/notion.toml")
    ap.add_argument("--dry-run", action="store_true", help="읽기만 하고 개수를 보여 준다")
    ap.add_argument("--only-new", action="store_true", help="sync 만: 엔그램에서 새로 쓴 글만 노션에 보내고, 고친 칸은 보내지 않는다")
    ap.add_argument("--again", type=int, nargs="+", default=[], metavar="번호", help="이 엔그램 글들은 맞춘 기록을 지우고 처음부터 다시 견준다")
    ap.add_argument("--trash-max", type=int, metavar="수", help="이번 한 번만: 노션 휴지통을 지금 살피고, 숨길 글 한도를 이 수로")
    ap.add_argument("--baseline", action="store_true", help="check 만: 지금 문제들을 기준으로 다시 잡는다(알리지 않는다)")
    a = ap.parse_args(argv)
    if a.only_new and a.command != "sync":
        raise SystemExit("--only-new 는 sync 에만 써요")
    if a.baseline and a.command != "check":
        raise SystemExit("--baseline 은 check 에만 써요")
    if a.command == "fill" and (a.again or a.trash_max is not None):
        raise SystemExit("fill 은 --again, --trash-max 를 받지 않아요")
    if a.command == "check" and (a.dry_run or a.again or a.trash_max is not None):
        raise SystemExit("check 는 읽기만 해서 --dry-run, --again, --trash-max 를 받지 않아요")
    conf, sync, path, first, m, tok = settings(a.config)
    actor = sync.get("actor") or "notion-sync"
    humans = sync.get("humans")
    if humans is not None and (not isinstance(humans, list) or not all(isinstance(h, str) and h for h in humans)):
        raise SystemExit("설정 [sync] humans 는 사람 이름표 목록이에요(예: humans = [\"<주인 이름표>\"])")
    if humans is not None and actor in humans:
        raise SystemExit(f"[sync] humans 에 이 도구의 이름표({actor})가 있어요. 노션에서 온 것을 다시 보내게 돼요")
    if a.command == "check":
        return check(a, conf, sync, path, first, m, tok, actor, humans)
    if a.command == "sync" and not humans:
        raise SystemExit("sync 는 설정 [sync] humans(사람 이름표 목록)가 있어야 돌아요. 사람이 엔그램에서 바꾼 것만 노션에 보내요")
    lock = os.open(path + ".lock", os.O_WRONLY | os.O_CREAT, 0o600)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        print("앞의 동기화나 점검이 아직 돌고 있어요")
        return 0
    push = a.command == "sync"
    api, state = Notion(tok, write=push and not a.dry_run), load_state(path)
    started = dt.datetime.now(dt.timezone.utc)
    try:
        pages = [] if a.command == "fill" else changed(api, m, state["cursor"] or iso(first), state["retry"])
    except Failed as x:
        raise SystemExit(str(x))
    db_name = conf.get("db") or "knowledge"
    data = read_engram(db_name, actor)
    eng = None if a.dry_run else Engram(sync.get("url") or "http://127.0.0.1:8765", actor,
                                        read_file(sync.get("token_file") or f"{nm.HOME}/state/tokens/{actor}"))
    cache = {}

    def projects():
        if not cache:
            cache.update({pid(r["id"]): r for r in nm.rows(api, m["dbs"]["projects"]["ds"], "이름", "상태", nm.AREA)})
        return cache

    run = Sync(api, eng, m, state, data, conf.get("owners", {}), iso(first), projects, push=push and not a.only_new,
               humans=humans, history=History(db_name) if humans is not None else None, actor=actor)
    save = (lambda: nm.save_map(path, state)) if eng else lambda: None
    if a.command == "fill":  # 커서와 다시 할 글은 그대로 둔다(동기화 차례가 아니다)
        try:
            run.fill(live_pages(api, m, PROPS), save)
        except Failed as x:
            run.count["멈춤(다음에 이어서)"] += 1
            print(str(x), file=sys.stderr)
        return finish(run, path, started, a.dry_run, "노션에만 있는 것 들이기")
    again = []
    for num in a.again:
        p, it = run.page_of.get(num), run.items.get(num)
        if not p or not it:
            raise SystemExit(f"#{num} 은 노션에 짝이 없어요")
        state["pages"].pop(p, None)
        state["seeds"].pop(p, None)
        if p not in {pid(page["id"]) for _, page in pages}:
            pages.append(("notes" if it["kind"] == "note" else "tasks", api.call("GET", f"/v1/pages/{p}")))
    for one in pages:  # 하나 넣을 때마다 적어, 멈춰도 넣은 것까지는 남는다
        again += run.run([one])
        save()
    trash_at = state.get("trash_at")
    due = a.trash_max is not None or not trash_at or \
        started - dt.datetime.fromisoformat(trash_at) >= dt.timedelta(minutes=float(sync.get("trash_every", TRASH_EVERY)))
    try:
        for db, p in run.edited({pid(page["id"]) for _, page in pages}):
            page = api.call("GET", f"/v1/pages/{p}")
            if page.get("in_trash"):
                run.count["노션에서 지운 글(휴지통 살필 때 숨김)"] += 1
                continue
            again += run.run([(db, page)], quiet=True)
            save()
        if eng:
            run.fill_mirrors(int(sync.get("mirror_fill", 10)))
            save()
        if due:  # 노션 휴지통: 짝 글이 DB 에서 사라졌으면 하나씩 물어 휴지통에 간 것만 숨긴다
            limit = a.trash_max if a.trash_max is not None else int(sync.get("trash_max", TRASH_MAX))
            over = run.sweep(live_pages(api, m), limit)
            if eng:
                state["trash_at"] = iso(started)
                incident(os.path.dirname(path), "notion-sync", bool(over), f"노션에서 지운 짝 글 {over}개가 한도 {limit}개를 넘어 엔그램에서 숨기지 않았어요."
                         f" 맞으면 --trash-max {over} 로 한 번 돌려요" if over else "노션 휴지통 살피기 정상")
            save()
        run.seed()
        if push:
            new = run.fresh(actor, conf.get("day_types", []))
            if new:
                full = {**nm.read_db(db_name), **{k: conf.get(k, d) for k, d in (("day_types", []), ("owners", {}), ("note_areas", {}), ("new_dbs", []))}}
                run.send_new(new, full, save)
    except Failed as x:  # 노션이 답하지 않는다. 여기까지는 적고 다음에 잇는다
        run.count["멈춤(다음에 이어서)"] += 1
        print(str(x), file=sys.stderr)
    if eng:
        state.update(cursor=iso(started - OVERLAP), retry=again + run.wait, mode=a.command)
        save()
    return finish(run, path, started, a.dry_run, f"노션에서 읽은 글 {len(pages)}", again)


def finish(run, path, started, dry_run, head, again=()):
    if run.report:
        nm.save_map(os.path.join(os.path.dirname(path), "notion-sync-report.json"), {"at": iso(started), "dry_run": dry_run, "rows": run.report})
    print(head + (" (세기만 했어요. 아무것도 쓰지 않았어요)" if dry_run else ""))
    for what, n in sorted(run.count.items()):
        print(f"{what} {n}")
    return 1 if again or any(k.startswith(("멈춤", "실패")) for k in run.count) else 0


# ───────── 점검(읽기만) ─────────

def author_of(it, actor, humans):
    """엔그램이 아는 노트 작성자: 나 / 봇. 모르면 None. 노션에서 온 글은 들일 때 적은 said_by 로 안다."""
    if it["by"] == actor:
        return BOT if it.get("said") == "bot" else nm.ME
    if humans is None:
        return None
    return nm.ME if it["by"] in humans else BOT


def check(a, conf, sync, path, first, m, tok, actor, humans):
    """읽기만 하는 점검. 상태 파일과 짝 기록은 읽기만 하고 잠금 파일도 만들지 않는다. 노션에는 읽는 요청만(Notion 이 쓰기를 막는다),
    엔그램은 읽기 전용 트랜잭션으로만 읽고 API 는 부르지 않는다. 쓰는 것은 점검 기록 파일과 장애 기록 한 줄뿐이다."""
    ck = conf.get("check") or {}
    lock = None
    if os.path.exists(path + ".lock"):  # 동기화가 도는 중이면 끝날 때까지 기다린다(함께 잡는 잠금이라 동기화는 그동안 한 번 쉰다)
        lock = os.open(path + ".lock", os.O_RDONLY)
        until = time.monotonic() + float(ck.get("wait", 900))
        while True:
            try:
                fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if time.monotonic() >= until:
                    os.close(lock)
                    print("동기화가 오래 돌고 있어 이번에는 점검하지 않았어요")
                    return 0
                time.sleep(min(5.0, max(0.0, until - time.monotonic())))
    try:
        return examine(a, conf, ck, path, first, m, tok, actor, humans)
    finally:
        if lock is not None:
            os.close(lock)


def examine(a, conf, ck, path, first, m, tok, actor, humans):
    state = copy.deepcopy(load_state(path))
    state_dir = os.path.dirname(path)
    out_path = os.path.expanduser(ck.get("file") or os.path.join(state_dir, "notion-check.json"))
    try:
        with open(out_path, encoding="utf-8") as f:
            old = json.load(f)
    except (FileNotFoundError, json.JSONDecodeError):
        old = {}
    api = Notion(tok)  # 읽기만
    db_name = conf.get("db") or "knowledge"
    data = read_engram(db_name, actor, CHECK_SQL)
    since = iso(first)
    run = Sync(api, None, m, state, data, conf.get("owners", {}), since, humans=humans, actor=actor)
    try:
        live = live_pages(api, m, PROPS)
    except Failed as x:
        print(f"노션을 못 읽어 점검하지 않았어요: {x}", file=sys.stderr)
        return 2
    probs, counts = {}, collections.Counter()

    def add(key, what, p=None, detail="", count=True):
        page = live.get(p, (None, None))[1] if p else None
        probs[key] = {"what": what, "page": f"https://app.notion.com/p/{p}" if p else "", "title": nm.title_of(page) if page else "",
                      "detail": detail}
        counts[what] += count

    # 짝: 옮기기 짝 기록(할 일·노트 DB), 이 도구가 노션에서 들인 글(source_key), 상태 파일
    pairs, pages_of = collections.defaultdict(set), collections.defaultdict(set)
    for key, e in m["pages"].items():
        db, num = key.split(":", 1)
        if db in PROPS and num.isdigit():
            pairs[pid(e["id"])].add(int(num))
    for p, num in data["made"].items():
        if run.items.get(num, {}).get("kind") in ("task", "event", "note"):
            pairs[p].add(num)
    for p, s in state["pages"].items():
        pairs[p].add(s["id"])
    for p, ids in pairs.items():
        for num in ids:
            pages_of[num].add(p)
    counts["짝"] = len(pairs)
    for p, ids in sorted(pairs.items()):
        if len(ids) > 1:
            add(f"dup:page:{p}", "중복: 노션 페이지 하나에 엔그램 글 여럿", p, " ".join(f"#{i}" for i in sorted(ids)))
    for num, ps in sorted(pages_of.items()):
        if len(ps) > 1:
            add(f"dup:item:{num}", "중복: 엔그램 글 하나에 노션 페이지 여럿", sorted(ps)[0], f"#{num} " + " ".join(sorted(ps)))
    for p, ids in sorted(data["sources"].items()):
        add(f"dup:source:{p}", "중복: 노션 페이지 하나에서 엔그램 글이 여럿 생김", p, " ".join(f"#{i}" for i in sorted(ids)))

    cache, body, budget, pending = old.get("body") or {}, {}, int(ck.get("body_max", 1000)), 0
    for p, ids in sorted(pairs.items()):
        num = run.item_of.get(p, min(ids))
        it, (db, page), st = run.items.get(num), live.get(p, (None, None)), state["pages"].get(p) or {}
        if it is None:
            add(f"lost:{p}", "짝인 엔그램 글이 없음", p, f"#{num}")
            continue
        if page is None:
            if it["status"] == "cancelled":
                counts["양쪽에서 지운 짝"] += 1
            elif it["kind"] == "task" and it["status"] == "done":
                counts["노션에서 지운 끝낸 할 일(그대로 둠)"] += 1
            else:
                add(f"gone_notion:{p}", "노션에서만 지움(엔그램에 남음)", p, f"#{num}")
            continue
        if it["status"] == "cancelled":
            add(f"gone_engram:{p}", "엔그램에서만 지움(노션에 남음)", p, f"#{num}")
            continue
        holds = st.get("holds") or {}
        for f in holds:
            add(f"hold:{p}:{f}", "보류(같은 칸을 양쪽에서 고침)", p, f"#{num} {f}")
        n, e = from_notion(page, it["kind"], [], run.tz), from_engram(it, run.page_of, run.tz)
        c = cache.get(p)
        if not (c and c["t"] == page["last_edited_time"] and c["v"] == it["version"]):
            if budget > 0:
                budget -= 1
                try:
                    c = {"t": page["last_edited_time"], "v": it["version"], "n": words(fetch(api, page["id"])),
                         "e": body_words(it["body"], it["title"])}
                except (Failed, OSError):  # 못 읽으면 지난번 값을 그대로 쓴다(없으면 다음에)
                    counts["본문을 못 읽은 짝"] += 1
            else:
                c = None
                pending += 1
        if c:
            body[p] = c
            n["body"], e["body"] = c["n"], c["e"]
        else:
            n.pop("body"), e.pop("body")
        base = st.get("base") or {}
        for f in n:
            if n[f] == e[f] or f in holds:
                continue
            if base.get(f) == [n[f], e[f]]:  # 동기화가 알고 둔 차이(봇이 엔그램에만 쓴 것, 옮길 때부터 다른 본문)
                counts["값이 다른 짝(동기화가 알고 둔 것)"] += 1
            else:
                add(f"diff:{p}:{f}", "값이 다른 짝", p, f"#{num} {f}")
        if it["kind"] == "note":
            mark, mine = picked(page, AUTHOR), author_of(it, actor, humans)
            if mark in (nm.ME, BOT) and mine and mark != mine:  # 엔그램 작성자는 바꿀 수 없어 알리지 않고 세기만 한다
                counts["「작성」과 엔그램 작성자가 다른 노트"] += 1
            elif mark is None and mine == BOT:
                counts["「작성」이 빈 봇 노트"] += 1
    for p, s in sorted(state.get("sending", {}).items()):
        add(f"sending:{p}", "노션에 만들다 멈춘 글", None, f"#{p}")
    for db, page_id in state.get("retry", []):
        add(f"retry:{pid(page_id)}", "다음에 다시 할 글", pid(page_id))
    cursor = state.get("cursor")
    for p, (db, page) in sorted(live.items()):
        if p in pairs or p in run.item_of:
            continue
        if page["created_time"] < since:
            counts["짝 없는 옛 노션 글(안 넣음)"] += 1
        elif cursor and page["created_time"] >= cursor or not cursor:
            counts["동기화가 아직 안 본 새 노션 글"] += 1
        else:
            add(f"missing_engram:{p}", "엔그램에 없는 노션 글", p)
    if state.get("mode") == "sync" and humans:  # 노션에 보내는 동안만 「노션에 없는 엔그램 글」을 따진다
        seen = dt.datetime.fromisoformat(cursor) if cursor else None
        new = [it for it in run.fresh(actor, conf.get("day_types", [])) if seen and dt.datetime.fromisoformat(it["at"]) < seen]
        if new:
            full = {**nm.read_db(db_name), **{k: conf.get(k, d) for k, d in (("day_types", []), ("owners", {}), ("note_areas", {}), ("new_dbs", []))}}
            nm.STOPPED = set()
            specs = {sp["ids"][0]: sp for sp in nm.plan(full, since[:10])[0]}
            for it in new:
                if specs.get(it["id"], {}).get("db") in PROPS:
                    add(f"missing_notion:{it['id']}", "노션에 없는 엔그램 글", None, f"#{it['id']} {it['title']}")
    counts["본문을 아직 안 견준 짝"] = pending

    now = iso(dt.datetime.now(dt.timezone.utc))
    cur = set(probs)
    if a.baseline or "baseline" not in old:
        base, base_at, filling = set(cur), now, pending > 0
    else:
        base, base_at, filling = set(old["baseline"]), old.get("baseline_at"), bool(old.get("filling"))
        base = cur | base if filling else base  # 본문을 다 견줄 때까지는 나오는 문제를 기준에 더한다
        filling = filling and pending > 0
    base &= cur  # 풀린 문제는 기준에서 뺀다. 다시 생기면 새 문제다
    new = sorted(cur - base)
    fresh = [k for k in new if k not in set(old.get("last") or [])]
    kinds = collections.Counter(probs[k]["what"] for k in new)
    if new:
        incident(os.path.dirname(path), "notion-check", True, f"노션 동기화 점검: 새 문제 {len(new)}개(" + ", ".join(f"{w} {c}" for w, c in sorted(kinds.items())) + ")")
    elif not filling:
        incident(os.path.dirname(path), "notion-check", False, "노션 동기화 점검: 새 문제 없음")
    nm.save_map(out_path, {"at": now, "baseline_at": base_at, "filling": filling, "baseline": sorted(base), "last": sorted(cur), "new": new,
                           "counts": dict(counts), "rows": [{"key": k, "new": k in new, **probs[k]} for k in sorted(cur)], "body": body})
    print(f"노션 동기화 점검 {now}" + (" (기준을 잡는 중: 본문을 다 견줄 때까지 알리지 않아요)" if filling else ""))
    for what, c in sorted(counts.items()):
        print(f"{what} {c}")
    print(f"문제 {len(cur)}, 기준 {len(base)}, 새 문제 {len(new)}(오늘 처음 {len(fresh)})")
    for k in new[:30]:
        r = probs[k]
        print(f"  새: {r['what']} {r['title']} {r['detail']} {r['page']}".rstrip())
    return 1 if new else 0


if __name__ == "__main__":
    raise SystemExit(main())
