import contextlib
import io
import json
import os
import re
import shutil
import struct
import subprocess
import tempfile
import unittest
from unittest import mock

import notion_sync as ns

nm = ns.nm
SINCE = "2026-12-21T13:28:00.000Z"


def rich(s, **ann):
    return {"type": "text", "plain_text": s, "text": {"content": s}, "annotations": ann, "href": None}


def mention(page_id, s="글"):
    return {"type": "mention", "plain_text": s, "mention": {"type": "page", "page": {"id": page_id}}, "annotations": {},
            "href": f"https://app.notion.com/p/{page_id}"}


def para(*parts):
    return {"type": "paragraph", "id": "b-1", "paragraph": {"rich_text": [rich(p) if isinstance(p, str) else p for p in parts]}}


def page(page_id, title, created="2026-12-23T01:00:00.000Z", **props):
    """props 의 값은 노션이 돌려주는 모양의 (종류, 값)."""
    cols = {"이름": ("title", [rich(title)]), "완료": ("checkbox", False), "명료화": ("select", None), "날짜": ("date", None),
            "담당": ("select", None), "진행 상태": ("select", None), "결과": ("url", None), "프로젝트": ("relation", []), **props}
    return {"id": page_id, "url": f"https://app.notion.com/p/{page_id}", "created_time": created, "last_edited_time": created,
            "properties": {k: {"type": t, t: v} for k, (t, v) in cols.items()}}


def item(id, kind="task", title="글", body="", **kw):
    return {"id": id, "kind": kind, "type": None, "subkind": None, "title": title, "body": body, "status": "todo" if kind == "task" else "active",
            "day": None, "starts_at": None, "ends_at": None, "end_day": None, "tz": None, "project_id": None, "version": 3, **kw}


class Api:
    """노션 대신: 페이지 id → 블록들."""

    def __init__(self, blocks=None):
        self.blocks, self.sent, self.dry, self.reads = blocks or {}, [], None, True
        self.rows = {}  # data source id → 페이지들(조회)

    def call(self, method, path, body=None):
        if method != "GET":
            self.sent.append((method, path, body))
            kids = (body or {}).get("children")
            if kids:  # 넣은 블록을 자리에 맞게 둔다
                have, at = self.blocks.setdefault(path.split("/")[3], []), body["position"] if "position" in body else {"type": "end"}
                new = [{**b, "id": f"new{len(self.sent)}-{i}"} for i, b in enumerate(kids)]
                where = 0 if at["type"] == "start" else len(have) if at["type"] == "end" else 1 + [b["id"] for b in have].index(at["after_block"]["id"])
                have[where:where] = new
                return {"results": new}
            if method == "DELETE":
                for have in self.blocks.values():
                    have[:] = [b for b in have if b["id"] != path.split("/")[3]]
            if path.split("?")[0].endswith("/query"):
                return {"results": self.rows.get(path.split("/")[3], []), "has_more": False}
            return {}
        return {"results": self.blocks.get(path.split("/")[3], []), "has_more": False}


class Eng:
    def __init__(self, fail=None):
        self.calls, self.n, self.fail = [], 100, fail

    def call(self, method, path, body):
        self.calls.append((method, path, body))
        if self.fail:
            raise self.fail
        self.n += 1
        return {"items": [{"id": self.n}], "project": {"id": self.n}, "id": self.n}


class Hist:
    """엔그램 변경 기록 대신: 번호 → [(판, 이름표, 열쇠들)], (번호, 판) → 그 판의 값들."""

    def __init__(self, events=None, states=None):
        self.ev, self.st = events or {}, states or {}

    def events(self, item_id):
        return self.ev.get(item_id, [])

    def state(self, item_id, version):
        return self.st[(item_id, version)]


ME = "owner"  # 시험용 사람 이름표


def pull(items=(), pages=None, blocks=None, eng="new", state=None, areas=(), made=None, projects=None, fail=None, push=False,
         humans=None, history=None, detached=()):
    state = state if state is not None else {"cursor": None, "pages": {}, "retry": []}
    data = {"tz": "Asia/Seoul", "items": list(items), "areas": list(areas), "made": made or {}, "detached": list(detached)}
    return ns.Sync(Api(blocks), Eng(fail) if eng == "new" else eng, {"dbs": {}, "pages": pages or {}}, state, data, {}, SINCE, projects,
                   push, humans=humans, history=history)


class Markdown(unittest.TestCase):
    def test_round_trip(self):
        md = ("# 제목\n\n문단 **굵게** `코드` [이름](https://a.b/c)\n이어짐\n\n- 하나\n    - 둘\n- [x] 끝남\n1. 번호\n\n> 인용\n> 둘째\n\n"
              "> [!warning] 조심\n> 안쪽\n\n---\n\n```python\nx = '```'\n```\n\n| a | b |\n|---|---|\n| 1 | 2 \\| 3 |")
        blocks = nm.md_blocks(md)
        got = ns.blocks_md(blocks)
        self.assertEqual(nm.plain(nm.md_blocks(got)), nm.plain(blocks))
        self.assertEqual([b["type"] for b in nm.md_blocks(got)], [b["type"] for b in blocks])
        for line in ("    - 둘", "- [x] 끝남", "> [!warning] 조심", "| 1 | 2 \\| 3 |", "문단 **굵게** `코드` [이름](https://a.b/c)"):
            self.assertIn(line, got)

    def test_marks_hug_the_word(self):
        self.assertEqual(ns.rich_md([rich("앞"), rich(" 굵게 ", bold=True), rich("뒤")], None), "앞 **굵게** 뒤")

    def test_mentions_files_and_child_pages(self):
        name = {"aa": "연결 글"}.get
        blocks = [para("보기 ", mention("a-a")), para(mention("bb", "모르는 글")),
                  {"type": "image", "id": "c-c", "image": {"type": "file", "file": {"url": "https://s3/x?sig"}, "caption": []}},
                  {"type": "child_page", "id": "dd", "child_page": {"title": "아래"}}, {"type": "새것", "id": "ee", "새것": {}}]
        self.assertEqual(ns.blocks_md(blocks, name, "https://n/p"),
                         "보기 [[연결 글]]\n\n[모르는 글](https://app.notion.com/p/bb)\n\n[그림](https://n/p#cc)\n\n"
                         "[아래](https://app.notion.com/p/dd)\n\n[노션에서 보기](https://n/p#ee)")

    def test_child_page_is_not_opened(self):
        api = Api({"p": [{"type": "child_page", "id": "q", "has_children": True, "child_page": {"title": "아래"}}], "q": [para("속")]})
        self.assertNotIn("children", ns.fetch(api, "p")[0]["child_page"])

    def test_meeting_notes(self):
        ids = {"summary_block_id": "s", "notes_block_id": "m", "transcript_block_id": "t"}
        meet = {"type": "meeting_notes", "id": "k", "has_children": True, "meeting_notes": {"is_full_page": True, "status": "notes_ready", "children": ids}}
        api = Api({"p": [meet], "s": [para("요점")], "m": [], "t": [para("긴 말")]})
        blocks = ns.fetch(api, "p")
        md = ns.blocks_md(blocks, page_url="u")
        self.assertEqual(md, "## 요약\n\n요점\n\n[녹취록은 노션에서 보기](u#k)")
        self.assertTrue(ns.lossy(blocks[0]))
        self.assertEqual(ns.unread(blocks), set())
        self.assertEqual(ns.unread([{"type": "새 종류", "id": "x", "새 종류": {}}]), {"새 종류"})

    def test_wiki_links_compare_equal(self):
        self.assertEqual(ns.body_words("보기 [[연결 글]] 끝", "글"), ns.words([para("보기 ", mention("aa"), " 끝")]))


class MeetingNotes(unittest.TestCase):
    """노션은 회의록 요약을 쓰거나 다시 써도 페이지 고친 시각을 안 바꾼다. 만든 뒤 하루 동안 다시 읽는다."""

    def go(self, status, created=None, items=(), state=None):
        created = created or ns.iso(ns.dt.datetime.now(ns.dt.timezone.utc))
        ids = {"summary_block_id": "s", "notes_block_id": "m", "transcript_block_id": "t"}
        meet = {"type": "meeting_notes", "id": "k", "has_children": True, "meeting_notes": {"status": status, "children": ids}}
        p = pull(items, blocks={"n1": [meet], "s": [para("요점")] if status == "notes_ready" else [], "m": [], "t": [para("말")]}, state=state)
        p.run([("notes", page("n1", "회의", created=created))])
        return p

    def test_summary_not_ready_is_read_again(self):
        p = self.go("transcription_in_progress")
        self.assertEqual((len(p.eng.calls), p.wait), (1, [["notes", "n1"]]))  # 글은 넣고, 요약은 다음에
        body = p.eng.calls[0][2]["items"][0]["body"]
        p = self.go("notes_ready", items=[item(101, "note", "회의", body)], state=p.state)  # 다음 실행: 요약이 나왔다
        self.assertEqual(p.eng.calls[0][2]["changes"]["body"], "# 회의\n\n## 요약\n\n요점\n\n[녹취록은 노션에서 보기](https://app.notion.com/p/n1#k)")

    def test_ready_is_read_again_within_a_day(self):
        # 요약이 나온 뒤에 녹음을 이어 가면 노션이 요약을 다시 쓴다(12/29 회의). 그래서 요약이 나왔어도 하루 동안은 다시 읽는다
        self.assertEqual(self.go("notes_ready").wait, [["notes", "n1"]])

    def test_old_is_not_read_again(self):
        self.assertEqual(self.go("notes_ready", created="2026-12-23T01:00:00.000Z").wait, [])
        self.assertEqual(self.go("transcription_in_progress", created="2026-12-23T01:00:00.000Z").wait, [])


class Values(unittest.TestCase):
    def test_when(self):
        tz = "Asia/Seoul"
        self.assertEqual(ns.when({"start": "2026-12-24"}, tz), ["2026-12-24", None, None, None])
        self.assertEqual(ns.when({"start": "2026-12-24T23:30:00.000Z", "end": "2026-12-25T01:00:00.000Z"}, tz), ["2026-12-25", "08:30", None, "10:00"])
        ev = item(1, "event", day="2026-12-25", starts_at="08:30:00", ends_at="10:00:00")
        self.assertEqual(ns.from_engram(ev, {}, tz)["when"], ["2026-12-25", "08:30", None, "10:00"])

    def test_decide(self):
        self.assertEqual(ns.decide(["a", "a"], "b", "a"), "notion")
        self.assertEqual(ns.decide(["a", "a"], "a", "b"), "engram")
        self.assertEqual(ns.decide(["a", "a"], "b", "c"), "both")
        self.assertEqual(ns.decide(["a", "a"], "b", "b"), "same")
        self.assertEqual(ns.decide(["a", "x"], "a", "x"), "same")  # 옮길 때부터 달랐고 그 뒤 아무도 안 고쳤다
        self.assertEqual(ns.decide(["a", "a"], None, "a"), "notion")  # 노션에서 지운 칸
        self.assertEqual(ns.decide(None, None, "a"), "engram")
        self.assertEqual(ns.decide(None, "b", "a"), "notion")


class Create(unittest.TestCase):
    def test_bot_task(self):
        pages = {"projects:7": {"id": "pr-7"}}
        p = pull([item(7, "project", "가게")], pages, {"n1": [para("내용")]})
        pg = page("n1", "봇 일", 담당=("select", {"name": "클로드코드"}), 완료=("checkbox", True), 날짜=("date", {"start": "2026-12-24"}),
                  프로젝트=("relation", [{"id": "pr7"}]), 결과=("url", "https://github.com/a/b/pull/3"))
        self.assertEqual(p.run([("tasks", pg)]), [])
        (method, path, body), = p.eng.calls
        self.assertEqual((method, path, body["source_key"], body["said_by"]), ("POST", "/capture", "notion:n1", "bot"))
        self.assertEqual(body["items"], [{"kind": "task", "title": "봇 일", "body": "내용", "project_id": 7, "status": "done", "day": "2026-12-24",
                                          "props": {"for": "claude-code", "pr": "https://github.com/a/b/pull/3"}}])
        self.assertEqual(p.state["pages"]["n1"]["id"], 101)

    def test_event_and_note_with_area(self):
        area = item(5, "project", "건강", subkind="area")
        p = pull([area], {"areas:5": {"id": "ar5"}}, {"n2": [{"type": "heading_1", "id": "h", "heading_1": {"rich_text": [rich("다른 머리")]}}]})
        ev = page("n1", "모임", 명료화=("select", {"name": "일정"}), 날짜=("date", {"start": "2026-12-26T10:00:00+09:00"}))
        note = page("n2", "메모", **{nm.AREA: ("relation", [{"id": "ar5"}])})
        p.run([("tasks", ev), ("notes", note)])
        self.assertEqual(p.eng.calls[0][2]["items"][0], {"kind": "event", "title": "모임", "body": "", "day": "2026-12-26", "starts_at": "10:00"})
        self.assertEqual(p.eng.calls[1][2]["items"][0]["body"], "# 메모\n\n# 다른 머리")  # 제목이 본문 첫 줄에 밀리지 않는다
        self.assertEqual(p.eng.calls[2][1:], ("/link", {"from": 102, "to": 5, "kind": "area", "props": {}}))

    def test_old_page_without_a_pair_is_only_counted(self):
        p = pull()
        p.run([("tasks", page("n1", "옛글", created="2026-11-01T00:00:00.000Z"))])
        self.assertEqual((p.eng.calls, dict(p.count)), ([], {"짝 없는 옛 노션 글(안 넣음)": 1}))

    def test_lost_state_does_not_create_twice(self):
        p = pull([item(9, title="새 글")], made={"n1": 9})
        p.run([("tasks", page("n1", "새 글"))])
        self.assertEqual(p.eng.calls, [])

    def there(self, title, status="진행 중"):
        return lambda: {"pr9": page("pr9", title, 상태=("status", {"name": status}), **{nm.AREA: ("relation", [{"id": "ar5"}])})}

    def with_project(self, page_id):
        return page(page_id, "글 " + page_id, 프로젝트=("relation", [{"id": "pr9"}]))

    def test_missing_project_is_made_once(self):
        p = pull([item(5, "project", "건강", subkind="area")], {"areas:5": {"id": "ar5"}}, projects=self.there("새 가게", "중단"))
        p.run([("tasks", self.with_project("n1")), ("tasks", self.with_project("n2"))])
        self.assertEqual([c[1] for c in p.eng.calls], ["/project", "/capture", "/capture"])
        self.assertEqual(p.eng.calls[0][2], {"source_key": "notion:pr9", "name": "새 가게", "subkind": "project", "status": "보류", "parent": 5})
        self.assertEqual([c[2]["items"][0]["project_id"] for c in p.eng.calls[1:]], [101, 101])

    def test_project_that_cannot_be_read_is_left_out_and_not_recorded(self):
        p = pull()
        p.run([("tasks", self.with_project("n1"))])
        self.assertNotIn("project_id", p.eng.calls[0][2]["items"][0])
        self.assertNotIn("project", p.state["pages"]["n1"]["base"])

    def test_project_found_by_name(self):
        p = pull([item(7, "project", "새 가게")], projects=self.there("새 가게"))
        p.run([("tasks", self.with_project("n1"))])
        self.assertEqual([c[1] for c in p.eng.calls], ["/capture"])
        self.assertEqual(p.eng.calls[0][2]["items"][0]["project_id"], 7)

    def test_dry_run_writes_nothing(self):
        p = pull([item(1, title="옛 제목")], {"tasks:1": {"id": "n2"}}, eng=None)
        p.run([("tasks", page("n1", "글")), ("tasks", page("n2", "새 제목"))])
        self.assertEqual(p.state["pages"], {})
        self.assertEqual((p.count["새 할 일(나)"], p.count["고칠 글"]), (1, 1))


PNG = b"\x89PNG\r\n\x1a\n" + b"0" * 20
OLD = "2026-11-01T00:00:00.000Z"


def img(block_id, caption=()):
    return {"type": "image", "id": block_id, "image": {"type": "file", "file": {"url": "https://s3/x?sig"}, "caption": list(caption)}}


class Files(unittest.TestCase):
    """노션에 올린 그림·파일은 엔그램에 올리고, 본문은 엔그램 주소를 가리킨다."""

    def setUp(self):
        patch = mock.patch.object(ns, "download", return_value=PNG)
        self.down = patch.start()
        self.addCleanup(patch.stop)

    def test_new_note_points_at_engram(self):
        pdf = {"type": "pdf", "id": "f-1", "pdf": {"type": "file", "file": {"url": "https://s3/a/%EB%A9%94%EB%89%B4.pdf?sig"}, "caption": []}}
        p = pull(blocks={"n1": [para("내용"), img("i-1", [rich("가게 앞")]), pdf]})
        p.run([("notes", page("n1", "메모"))])
        self.assertEqual([c[1] for c in p.eng.calls], ["/image", "/file", "/capture"])
        self.assertEqual(p.eng.calls[0][2], {"mime": "image/png", "hex": PNG.hex()})
        self.assertEqual(p.eng.calls[1][2], {"name": "메뉴.pdf", "mime": "application/pdf", "hex": PNG.hex()})
        self.assertEqual(p.eng.calls[2][2]["items"][0]["body"], "# 메모\n\n내용\n\n![가게 앞](/img/101)\n\n[메뉴.pdf](/file/102)")
        self.assertEqual(p.state["files"], {"i1": "/img/101", "f1": "/file/102"})
        b = p.state["pages"]["n1"]["base"]["body"]
        self.assertEqual(b[0], b[1])  # 그림 블록에는 글이 없고 엔그램 주소 글은 견줄 값에서 뺀다

    def test_external_image_stays_a_link(self):
        ext = {"type": "image", "id": "e-1", "image": {"type": "external", "external": {"url": "https://a.b/c.png"}, "caption": []}}
        p = pull(blocks={"n1": [ext]})
        p.run([("notes", page("n1", "메모"))])
        self.assertEqual([c[1] for c in p.eng.calls], ["/capture"])
        self.assertIn("[그림](https://a.b/c.png)", p.eng.calls[0][2]["items"][0]["body"])

    def test_too_big_stays_a_notion_link(self):
        self.down.return_value = None
        p = pull(blocks={"n1": [img("i-1")]})
        p.run([("notes", page("n1", "메모"))])
        self.assertEqual([c[1] for c in p.eng.calls], ["/capture"])
        self.assertIn("[그림](https://app.notion.com/p/n1#i1)", p.eng.calls[0][2]["items"][0]["body"])
        self.assertEqual((p.state.get("files"), p.count["너무 커서 못 올린 그림(노션 링크로 둠)"]), ({}, 1))

    def test_other_kinds_are_made_jpeg(self):
        self.down.return_value = b"\x00\x00\x00\x18ftypheic"
        with mock.patch.object(ns, "shrink", return_value=b"\xff\xd8\xffjpeg"):
            p = pull(blocks={"n1": [img("i-1")]})
            p.run([("notes", page("n1", "메모"))])
        self.assertEqual(p.eng.calls[0][1:], ("/image", {"mime": "image/jpeg", "hex": b"\xff\xd8\xffjpeg".hex()}))

    def test_big_photos_are_made_smaller(self):
        small, big = b"\xff\xd8\xff" + b"0" * 100, b"\xff\xd8\xff" + b"0" * ns.PHOTO_MAX
        self.down.side_effect = [small, big]
        with mock.patch.object(ns, "shrink", return_value=b"\xff\xd8\xffsmall") as shrink:
            p = pull(blocks={"n1": [img("i-1"), img("i-2")]})
            p.run([("notes", page("n1", "메모"))])
        self.assertEqual(shrink.call_args_list, [mock.call(big)])
        self.assertEqual([c[2]["hex"] for c in p.eng.calls[:2]], [small.hex(), b"\xff\xd8\xffsmall".hex()])

    @unittest.skipUnless(shutil.which("sips"), "맥의 sips 가 있어야 함")
    def test_shrink_keeps_small_pictures_small(self):
        with tempfile.TemporaryDirectory() as d:
            def made(w, h):
                src = os.path.join(d, f"{w}.bmp")
                row = b"\x10\x80\xf0" * w + b"\0" * (-3 * w % 4)
                with open(src, "wb") as f:
                    f.write(b"BM" + struct.pack("<IHHI", 54 + len(row) * h, 0, 0, 54) + struct.pack("<IiiHHIIiiII", 40, w, h, 1, 24, 0, 0, 0, 0, 0, 0) + row * h)
                with open(src, "rb") as f:
                    out = ns.shrink(f.read())
                with open(os.path.join(d, "o.jpg"), "wb") as f:
                    f.write(out)
                r = subprocess.run(["sips", "-g", "pixelWidth", "-g", "pixelHeight", os.path.join(d, "o.jpg")], capture_output=True, text=True)
                return out[:3], tuple(int(x) for x in re.findall(r"pixel(?:Width|Height): (\d+)", r.stdout))
            self.assertEqual(made(3200, 2400), (b"\xff\xd8\xff", (1600, 1200)))
            self.assertEqual(made(800, 600), (b"\xff\xd8\xff", (800, 600)))

    def test_notion_edit_keeps_the_engram_image(self):
        p = pull(blocks={"n1": [para("내용"), img("i-1")]})
        p.run([("notes", page("n1", "메모"))])
        body = p.eng.calls[-1][2]["items"][0]["body"]
        p = pull([item(102, "note", "메모", body)], made={"n1": 102}, blocks={"n1": [para("고친 내용"), img("i-1")]}, state=p.state)
        p.run([("notes", page("n1", "메모"))])
        self.assertEqual(p.eng.calls[0][2]["changes"], {"body": "# 메모\n\n고친 내용\n\n![그림](/img/101)"})
        self.assertEqual(self.down.call_count, 1)

    def fill(self, eng="new"):
        have = item(7, "note", "있는 노트", "# 있는 노트\n\n본문")
        state = {"cursor": None, "retry": [], "pages": {}, "seeds": {"n7": {"id": 7, "v": 3, "e": {}}}}
        blocks = {"o1": [para("옛 내용")], "o2": [para("겹침")], "n7": [para("본문"), img("i-7")]}
        p = pull([have, item(8, "note", "같은 제목", status="cancelled")], {"notes:7": {"id": "n7", "own": False}}, blocks, eng, state)
        if p.eng:
            real = p.eng.call
            p.eng.call = lambda m, path, body: {**real(m, path, body), "item": {"version": 4}}
        live = {"o1": ("notes", page("o1", "옛 노트", created=OLD)), "o2": ("notes", page("o2", "같은 제목", created=OLD)),
                "n7": ("notes", page("n7", "있는 노트", created=OLD)), "t1": ("tasks", page("t1", "옛 일", created=OLD))}
        p.fill(live, lambda: None)
        return p, live

    def test_fill_adds_old_notes_and_images_once(self):
        p, live = self.fill()
        self.assertEqual([c[1] for c in p.eng.calls], ["/capture", "/image", "/item"])
        made = p.eng.calls[0][2]
        self.assertEqual((made["source_key"], made["items"][0]["body"], made["occurred_at"]), ("notion:o1", "# 옛 노트\n\n옛 내용", OLD))
        self.assertEqual(p.eng.calls[2][2]["changes"], {"body": "# 있는 노트\n\n본문\n\n![그림](/img/102)"})
        self.assertEqual((p.state["seeds"]["n7"]["v"], p.state["files"]), (4, {"i7": "/img/102"}))
        self.assertEqual(p.count["엔그램에 제목이 같은 노트가 있는 옛 노션 노트(안 넣음)"], 1)
        p.fill(live, lambda: None)
        self.assertEqual((len(p.eng.calls), self.down.call_count), (3, 1))

    def test_fill_waits_for_a_notion_edit_to_be_synced(self):
        p = pull([item(7, "note", "글", "# 글\n\n본문")], {"notes:7": {"id": "n7"}}, {"n7": [para("고친 본문"), img("i-7")]},
                 state={"cursor": None, "retry": [], "pages": {"n7": {"id": 7, "v": 3, "base": {"body": [ns.words([para("본문")])] * 2}}}})
        p.attach(p.items[7], page("n7", "글"))
        self.assertEqual((p.eng.calls, self.down.call_count), ([], 0))

    def test_fill_dry_run_writes_nothing(self):
        p, _ = self.fill(eng=None)
        self.assertEqual((p.count["새 노트"], p.count["올릴 그림"], p.count["그림·파일을 붙일 짝 글"], self.down.call_count), (1, 1, 1, 0))
        self.assertNotIn("files", p.state)

    def test_engram_refs_are_not_compared(self):
        self.assertEqual(ns.body_words("![사진 설명](/img/3)\n\n[메뉴 판.pdf](/file/4)", ""), "")
        self.assertEqual(ns.words([img("i-1")]), "")


class Areas(unittest.TestCase):
    """노션 노트의 영역 칸을 엔그램 영역 연결로 잇는다. 엔그램에서 뗀 영역(별 고치기)은 노션 칸에 남아도 다시 잇지 않는다."""

    def go(self, detached=(), areas=()):
        note = item(1, "note", "메모")
        stars = [item(5, "project", "건강", subkind="area"), item(6, "project", "운동", subkind="area")]
        pages = {"notes:1": {"id": "n1"}, "areas:5": {"id": "ar5"}, "areas:6": {"id": "ar6"}}
        p = pull([note, *stars], pages, {"n1": []}, detached=detached, areas=areas)
        p.run([("notes", page("n1", "메모", **{nm.AREA: ("relation", [{"id": "ar5"}, {"id": "ar6"}])}))])
        return [c[2]["to"] for c in p.eng.calls if c[1] == "/link"], p

    def test_areas_missing_in_engram_are_linked(self):
        self.assertEqual(self.go()[0], [5, 6])

    def test_area_detached_in_engram_is_not_linked_again(self):
        linked, p = self.go(detached=[[1, 5]])
        self.assertEqual(linked, [6])
        self.assertEqual(p.count["엔그램에서 뗀 영역(다시 안 붙임)"], 1)

    def test_linked_area_is_left_alone(self):
        self.assertEqual(self.go(areas=[[1, 5], [1, 6]])[0], [])


class Update(unittest.TestCase):
    def go(self, it, pg, base=None, own=True, blocks=None, **kw):
        state = {"cursor": None, "retry": [], "pages": {"n1": {"id": it["id"], "base": base}} if base else {}}
        db = "notes" if it["kind"] == "note" else "tasks"
        p = pull([it], {f"{db}:{it['id']}": {"id": "n1", **({} if own else {"own": False})}}, {"n1": blocks or []}, state=state, **kw)
        self.again = p.run([(db, pg)])
        return p

    def base(self, **kw):
        same = {"title": "글", "body": "", "project": None, "status": "todo", "day": None, **kw}
        return {k: v if isinstance(v, list) else [v, v] for k, v in same.items()}

    def test_done_in_notion(self):
        p = self.go(item(1), page("n1", "글", 완료=("checkbox", True)))
        self.assertEqual(p.eng.calls, [("PUT", "/item", {"id": 1, "expected_version": 3, "changes": {"status": "done"}, "said_by": "bot", "whole_body": True})])
        self.assertEqual(p.state["pages"]["n1"]["base"]["status"], ["done", "done"])

    def test_first_time_keeps_engram_value_when_notion_is_empty(self):
        p = self.go(item(1, day="2026-12-01", body="긴 글"), page("n1", "글"))
        self.assertEqual(p.eng.calls, [])
        self.assertEqual(p.state["pages"]["n1"]["base"]["day"], [None, "2026-12-01"])

    def test_different_fields_both_survive(self):
        p = self.go(item(1, title="엔그램 제목"), page("n1", "글", 완료=("checkbox", True)), self.base())
        self.assertEqual(p.eng.calls[0][2]["changes"], {"status": "done"})
        self.assertEqual(p.state["pages"]["n1"]["base"]["title"], ["글", "글"])  # 다음 단계에서 노션으로 보낼 수 있게 남긴다
        self.assertEqual(p.count["노션에 보낼 고친 글"], 1)

    def test_same_field_is_held_until_equal(self):
        p = self.go(item(1, title="엔그램 제목"), page("n1", "노션 제목"), self.base())
        self.assertEqual(p.eng.calls, [])
        st = p.state["pages"]["n1"]
        self.assertEqual((st["holds"], st["base"]["title"]), ({"title": {"notion": "노션 제목", "engram": "엔그램 제목"}}, ["글", "글"]))
        p = self.go(item(1, title="노션 제목"), page("n1", "노션 제목"), st["base"])
        self.assertNotIn("holds", p.state["pages"]["n1"])

    def test_body_of_a_page_that_was_already_in_notion_is_kept(self):
        it = item(1, "note", "글", "# 글\n\n엔그램 본문")
        self.assertEqual(self.go(it, page("n1", "글"), own=False, blocks=[para("노션 본문")]).eng.calls, [])
        p = self.go(it, page("n1", "글"), blocks=[para("노션 본문")])
        self.assertEqual(p.eng.calls[0][2]["changes"], {"body": "# 글\n\n노션 본문"})

    def test_second_run_changes_nothing(self):
        it = item(1, "note", "글", "# 글\n\n옛 본문")
        pg, blocks = page("n1", "새 제목"), [para("새 본문")]
        p = self.go(it, pg, blocks=blocks)
        got = p.eng.calls[0][2]["changes"]
        p = self.go({**it, **got}, pg, p.state["pages"]["n1"]["base"], blocks=blocks)
        self.assertEqual((p.eng.calls, dict(p.count)), ([], {"그대로": 1}))

    def test_new_title_does_not_make_the_body_look_edited(self):
        it, blocks = item(1, "note", "옛 제목", "# 옛 제목\n\n엔그램 본문"), [para("노션 본문")]
        pg = page("n1", "새 제목")
        p = self.go(it, pg, own=False, blocks=blocks)
        self.assertEqual(p.eng.calls[0][2]["changes"], {"title": "새 제목"})
        p = self.go({**it, "title": "새 제목"}, pg, p.state["pages"]["n1"]["base"], own=False, blocks=blocks, push=True)
        self.assertEqual((p.api.sent, p.eng.calls, dict(p.count)), ([], [], {"그대로": 1}))
        # 엔그램에서 제목만 바꿔도 본문은 보내지 않는다
        base = {"title": ["옛 제목"] * 2, "project": [None, None], "body": [ns.words(blocks), ns.body_words(it["body"], "옛 제목")]}
        p = self.go({**it, "title": "새 제목"}, page("n1", "옛 제목"), base, blocks=blocks, push=True)
        self.assertEqual([c[2] for c in p.api.sent], [{"properties": {"이름": {"title": nm.text("새 제목")}}}])
        p = self.go({**it, "title": "새 제목"}, pg, p.state["pages"]["n1"]["base"], blocks=blocks, push=True)
        self.assertEqual(p.api.sent, [])

    def test_notion_edit_keeps_what_notion_cannot_hold(self):
        # 노션이 못 담는 모양: 별칭 링크, 다섯 단계 목록, 각주 번호. 노션에서는 다른 문단 하나만 고쳤다
        body = "# 글\n\n[[다른 글|별칭]] 을 본다.\n\n- a\n    - b\n        - c\n            - d\n\n2. 둘째\n\n고칠 문단"
        it = item(1, "note", "글", body)
        notion = nm.md_blocks(nm.drop_title(body, "글"))[:-1] + [para("노션에서 고친 문단")]
        p = self.go(it, page("n1", "글"), self.base(body=[ns.body_words(body, "글")] * 2), blocks=notion)
        self.assertEqual(p.eng.calls[0][2]["changes"], {"body": body.replace("고칠 문단", "노션에서 고친 문단")})

    def test_notion_edit_on_a_line_notion_cannot_hold_is_not_written(self):
        body = "# 글\n\n- a\n    - b\n        - c\n            - d\n\n다른 문단"
        it = item(1, "note", "글", body)
        notion = nm.md_blocks("- a\n    - b\n        - c\n        - d 고침\n\n다른 문단")
        p = self.go(it, page("n1", "글"), self.base(body=[ns.body_words(body, "글")] * 2), blocks=notion)
        self.assertEqual((p.eng.calls, p.count["노션 고침이 엔그램에만 있는 모양에 걸린 본문(못 넣음)"]), ([], 1))
        self.assertEqual(p.state["pages"]["n1"]["base"]["body"], [ns.body_words(body, "글")] * 2)  # 다음에 다시 견준다

    def test_long_body_is_not_cut_in_half_from_notion(self):
        body = "# 글\n\n" + "\n\n".join(f"문단 {i} " + "가" * 100 for i in range(100))
        it = item(1, "note", "글", body)
        p = self.go(it, page("n1", "글"), self.base(body=[ns.body_words(body, "글")] * 2), blocks=[para("문단 0")])
        self.assertEqual((p.eng.calls, p.count["긴 본문이 반 넘게 줄어드는 고침(못 넣음)"]), ([], 1))

    def test_merge_lines(self):
        self.assertEqual(ns.merge_lines("a\nb\nc", "a\nB!\nb\nc", "a\nb\nc\nd"), "a\nB!\nb\nc\nd")  # 엔그램에만 있는 줄은 남는다
        self.assertEqual(ns.merge_lines("a\nb", "a\nb", "x\na\nb"), "x\na\nb")
        self.assertIsNone(ns.merge_lines("a\nb\nc", "a\nB\nc", "a\nb2\nc"))  # 엔그램만 다른 줄을 노션도 고쳤다
        self.assertEqual(ns.merge_lines("a\nb\nc", "a\nb\nc\nz", "a\nc"), "a\nc\nz")

    def test_deleted_in_engram_is_skipped(self):
        self.assertEqual(self.go(item(1, status="cancelled"), page("n1", "새 제목")).eng.calls, [])

    def test_failure_is_retried_and_rejection_is_not(self):
        p = self.go(item(1), page("n1", "새 제목"), fail=OSError("409: version_conflict"))
        self.assertEqual((self.again, p.state["pages"]), ([["tasks", "n1"]], {}))
        self.go(item(1), page("n1", "새 제목"), fail=ns.Rejected("422: secret"))
        self.assertEqual(self.again, [])


class Push(unittest.TestCase):
    """엔그램에서 고친 칸을 노션에 쓰기."""

    go, base = Update.go, Update.base

    def blk(self, id, s, kind="paragraph"):
        return {"type": kind, "id": id, kind: {"rich_text": [rich(s)]}}

    def test_done_and_title_go_out_and_notion_day_comes_in(self):
        p = self.go(item(1, title="엔그램 제목", status="done"), page("n1", "글", 날짜=("date", {"start": "2026-12-30"}), **{"진행 상태": ("select", {"name": "보류"})}),
                    self.base(status=["blocked", "blocked"]), push=True)
        self.assertEqual(p.api.sent, [("PATCH", "/v1/pages/n1", {"properties": {"이름": {"title": nm.text("엔그램 제목")}}}),
                                      ("PATCH", "/v1/pages/n1", {"properties": {"완료": {"checkbox": True}, "진행 상태": {"select": None}}})])
        self.assertEqual(p.eng.calls[0][2]["changes"], {"day": "2026-12-30"})
        self.assertEqual(p.state["pages"]["n1"]["base"]["status"], ["done", "done"])

    def body(self, old, md):
        blocks = {"n1": old}
        first = ns.words(old)
        it = item(1, "note", "글", "# 글\n\n" + md)
        p = pull([it], {"notes:1": {"id": "n1"}}, blocks, push=True,
                 state={"cursor": None, "retry": [], "pages": {"n1": {"id": 1, "base": {"title": ["글", "글"], "project": [None, None], "body": [first, first]}}}})
        p.run([("notes", page("n1", "글"))])
        return p, blocks["n1"]

    def test_only_changed_blocks_are_replaced(self):
        old = [self.blk("a", "하나"), self.blk("b", "둘"), {"type": "image", "id": "c", "image": {"type": "file", "file": {"url": "x"}, "caption": []}}, self.blk("d", "셋")]
        p, now = self.body(old, "하나\n\n둘 고침\n\n[그림](https://app.notion.com/p/n1#c)\n\n셋\n\n넷")
        self.assertEqual([b["id"] for b in now if not b["id"].startswith("new")], ["a", "c", "d"])
        self.assertEqual(nm.plain(now), "하나둘고침셋넷")
        self.assertEqual(p.state["pages"]["n1"]["base"]["body"][0], ns.words(now))

    def test_image_is_never_deleted(self):
        old = [self.blk("a", "하나"), {"type": "image", "id": "c", "image": {"type": "file", "file": {"url": "x"}, "caption": []}}]
        p, now = self.body(old, "하나 고침")
        self.assertEqual(p.api.sent, [])
        self.assertEqual(p.count["노션에만 있는 모양이 걸린 본문(못 보냄)"], 1)
        self.assertIsNone(p.state["pages"]["n1"]["v"])

    def test_checked_box_is_a_change(self):
        box = {"type": "to_do", "id": "a", "to_do": {"rich_text": [rich("하기")], "checked": False}}
        _, now = self.body([box], "- [x] 하기")
        self.assertEqual([b["to_do"]["checked"] for b in now], [True])

    def test_edit_of_a_page_never_compared_uses_the_seed(self):
        it = item(1, day="2026-12-01")
        p = pull([it], {"tasks:1": {"id": "n1"}})
        p.seed()
        self.assertEqual(p.edited(set()), [])
        p = pull([{**it, "status": "done", "version": 4}], {"tasks:1": {"id": "n1"}}, state=p.state, push=True)
        self.assertEqual(p.edited(set()), [("tasks", "n1")])
        p.run([("tasks", page("n1", "글"))], quiet=True)
        self.assertEqual([c[2]["properties"] for c in p.api.sent], [{"완료": {"checkbox": True}, "진행 상태": {"select": None}}])  # 노션에 비운 날짜는 그대로
        self.assertEqual(p.eng.calls, [])
        self.assertEqual(p.edited(set()), [])


class SendNew(unittest.TestCase):
    def full(self, items):
        base = {"tags": [], "by": "user", "at": "2026-12-25T10:00:00+09:00", "repeat": None, "assignee": None, "props": {}, "folder": None,
                "status_at": None, "claim": None}
        return {"tz": "Asia/Seoul", "items": [{**base, **it} for it in items], "links": [], "aliases": [], "labels": {}, "types": {}, "rules": None}

    def test_new_task_is_made_once_and_remembered(self):
        it = item(1, title="새 일", by="user", at="2026-12-25T10:00:00+09:00")
        old = item(2, title="옛 일", by="user", at="2026-12-01T10:00:00+09:00")
        mine = item(3, title="노션에서 온 일", by="notion-sync", at="2026-12-25T10:00:00+09:00")
        p = pull([it, old, mine], push=True)
        p.m["dbs"] = {db: {"id": db, "ds": f"ds-{db}"} for db in nm.DBS}
        new = p.fresh("notion-sync", [])
        self.assertEqual([x["id"] for x in new], [1])
        real, made = p.api.call, []

        def call(method, path, body=None):
            if path == "/v1/pages":
                made.append(body)
                return {"id": "n-1"}
            if path == "/v1/pages/n-1" and method == "GET":
                return page("n-1", "새 일")
            if path.split("?")[0].endswith("/query"):
                return {"results": [], "has_more": False}
            return {"templates": []} if path.endswith("/templates") else real(method, path, body)
        p.api.call = call
        p.send_new(new, self.full([it, old, mine]), lambda: None)
        self.assertEqual((len(made), made[0]["properties"]["담당"]), (1, {"select": {"name": "나"}}))
        self.assertEqual((p.state["pages"]["n1"]["id"], p.state["sending"], p.count["노션에 보낼 새 글"]), (1, {}, 1))
        self.assertEqual(p.fresh("notion-sync", []), [])

    def test_lost_answer_finds_the_page_instead_of_making_another(self):
        it = item(1, title="새 일", by="user", at="2026-12-25T10:00:00+09:00")
        p = pull([it], push=True, state={"cursor": None, "retry": [], "pages": {}, "sending": {"1": {"at": SINCE}}})
        p.m["dbs"] = {db: {"id": db, "ds": f"ds-{db}"} for db in nm.DBS}
        seen = []

        def call(method, path, body=None):
            seen.append((method, path.split("?")[0]))
            if path.split("?")[0].endswith("/query"):
                return {"results": [page("n-1", "새 일")], "has_more": False}
            if path == "/v1/pages/n-1" and method == "GET":
                return page("n-1", "새 일")
            return {"templates": []} if path.endswith("/templates") else {"results": [], "has_more": False}
        p.api.call = call
        p.send_new([it], self.full([it]), lambda: None)
        self.assertNotIn(("POST", "/v1/pages"), seen)
        self.assertEqual(p.state["pages"]["n1"]["id"], 1)


    def test_lost_state_pairs_the_page_instead_of_making_another(self):
        it = item(1, title="새 일", by="user", at="2026-12-25T10:00:00+09:00")
        p = pull([it], push=True)  # 상태 파일을 잃어 짝도, 만들던 기록도 없다
        p.m["dbs"] = {db: {"id": db, "ds": f"ds-{db}"} for db in nm.DBS}
        seen, asked = [], []

        def call(method, path, body=None):
            seen.append((method, path.split("?")[0]))
            if path.split("?")[0].endswith("/query"):
                asked.append(body["filter"])
                return {"results": [page("n-1", "새 일")], "has_more": False}
            return {"templates": []} if path.endswith("/templates") else {"results": [], "has_more": False}
        p.api.call = call
        p.send_new(p.fresh("notion-sync", []), self.full([it]), lambda: None)
        self.assertEqual([x for x in seen if x[0] != "GET" and not x[1].endswith("/query")], [])  # 노션에 아무것도 쓰지 않는다
        self.assertEqual(asked[0]["and"][1]["created_time"], {"on_or_after": SINCE})
        self.assertEqual((p.state["pages"]["n1"], p.count["노션에 이미 있던 글(짝만 이음)"]), ({"id": 1, "v": None, "base": {}}, 1))
        self.assertEqual(p.fresh("notion-sync", []), [])

    def test_two_pages_with_the_same_title_are_not_guessed(self):
        it = item(1, title="새 일", by="user", at="2026-12-25T10:00:00+09:00")
        p = pull([it], push=True)
        p.m["dbs"] = {db: {"id": db, "ds": f"ds-{db}"} for db in nm.DBS}
        seen = []

        def call(method, path, body=None):
            seen.append((method, path.split("?")[0]))
            if path.split("?")[0].endswith("/query"):
                return {"results": [page("n-1", "새 일"), page("n-2", "새 일")], "has_more": False}
            return {"templates": []} if path.endswith("/templates") else {"results": [], "has_more": False}
        p.api.call = call
        p.send_new([it], self.full([it]), lambda: None)
        self.assertNotIn(("POST", "/v1/pages"), seen)
        self.assertEqual((p.state["pages"], p.count["실패(다음에 다시)"]), ({}, 1))

class Main(unittest.TestCase):
    """설정 읽기부터 상태 적기까지 한 번에. 노션과 엔그램만 가짜다."""

    def go(self, d, command, pages, items, made=None, again=()):
        api, eng = Api({"n1": [para("내용")]}), Eng()
        data = {"tz": "Asia/Seoul", "items": items, "areas": [], "made": made or {}}
        out = io.StringIO()
        with mock.patch.object(ns, "Notion", lambda tok, write=False: api), mock.patch.object(ns, "Engram", lambda *a: eng), \
                mock.patch.object(ns, "changed", lambda *a: pages), mock.patch.object(ns, "read_engram", lambda *a: data), \
                contextlib.redirect_stdout(out):
            real = api.call
            api.call = lambda m, path, body=None: page("n1", "새 글") if path == "/v1/pages/n1" else real(m, path, body)
            code = ns.main([command, "--config", f"{d}/notion.toml", *(["--again", *map(str, again)] if again else [])])
        with open(f"{d}/state.json", encoding="utf-8") as f:
            return code, json.load(f), eng, out.getvalue()

    def test_new_page_then_nothing_left(self):
        with tempfile.TemporaryDirectory() as d:
            files = {"notion.toml": f'map = "{d}/map.json"\ntoken_file = "{d}/tok"\n[sync]\nsince = "2026-12-21T22:28:00+09:00"\n'
                                    f'state = "{d}/state.json"\ntoken_file = "{d}/tok"\n',
                     "tok": "x", "map.json": json.dumps({"dbs": {k: {"ds": k} for k in (*ns.PROPS, "projects")}, "pages": {"tasks:9": {"id": "n9"}}})}
            for name, text in files.items():
                with open(os.path.join(d, name), "w", encoding="utf-8") as f:
                    f.write(text)
            old = item(9, title="옛 글")
            code, state, eng, out = self.go(d, "pull", [("tasks", page("n1", "새 글"))], [old])
            self.assertEqual((code, len(eng.calls), list(state["pages"]), list(state["seeds"])), (0, 1, ["n1"], ["n9"]), out)
            self.assertTrue(state["cursor"])
            os.remove(f"{d}/state.json.lock")  # 잠금은 프로세스가 끝나야 풀린다
            new = item(101, title="새 글", body="내용")
            code, state, eng, out = self.go(d, "pull", [("tasks", page("n1", "새 글"))], [old, new], {"n1": 101})
            self.assertEqual((code, eng.calls), (0, []), out)
            self.assertIn("그대로 1", out)
            os.remove(f"{d}/state.json.lock")  # 맞춘 것으로 적힌 글을 다시 넣는 길
            code, state, eng, out = self.go(d, "pull", [], [old, {**new, "body": "빠진 본문"}], {"n1": 101}, again=[101])
            self.assertEqual((code, [c[2]["changes"] for c in eng.calls], list(state["pages"])), (0, [{"body": "내용"}], ["n1"]), out)


class Authorship(unittest.TestCase):
    """엔그램 → 노션은 사람이 바꾼 칸만. 누가 바꿨는지는 엔그램 변경 기록의 이름표로 본다."""

    base = Update.base

    def go(self, it, pg, base, events=(), states=None, blocks=None, push=True, seen=3, mirror=None):
        st = {"id": it["id"], "v": seen, "seen": seen, "base": base, **({"mirror": mirror} if mirror is not None else {})}
        db = "notes" if it["kind"] == "note" else "tasks"
        p = pull([it], {f"{db}:{it['id']}": {"id": "n1"}}, {"n1": list(blocks or [])}, state={"cursor": None, "retry": [], "pages": {"n1": st}},
                 push=push, humans=[ME], history=Hist({it["id"]: list(events)}, states))
        self.again = p.run([(db, pg)])
        return p

    def test_bot_edit_is_not_sent_and_does_not_pile_up(self):
        it = item(1, title="봇 제목", version=4)
        p = self.go(it, page("n1", "글"), self.base(), [(4, "claude-code", ["title"])])
        self.assertEqual((p.api.sent, p.eng.calls), ([], []))
        st = p.state["pages"]["n1"]
        self.assertEqual((st["base"]["title"], st["v"], st["seen"], "holds" in st), (["글", "봇 제목"], 4, 4, False))
        self.assertEqual(p.count["봇이 엔그램에서 고친 칸(노션에 안 보냄)"], 1)
        self.assertEqual(p.edited(set()), [])  # 다음 실행에서 다시 보지 않는다
        # 그 뒤 노션에서 다른 칸을 고쳐도 봇이 바꾼 엔그램 값은 그대로다
        p = self.go(it, page("n1", "글", 완료=("checkbox", True)), st["base"], [(4, "claude-code", ["title"])], seen=4)
        self.assertEqual(([c[2]["changes"] for c in p.eng.calls], p.api.sent), ([{"status": "done"}], []))
        self.assertEqual(p.state["pages"]["n1"]["base"]["title"], ["글", "봇 제목"])

    def test_pull_also_records_bot_edits_so_they_do_not_wait(self):
        it = item(1, title="봇 제목", version=4)
        p = self.go(it, page("n1", "글"), self.base(), [(4, "claude-code", ["title"])], push=False)
        self.assertEqual((p.state["pages"]["n1"]["v"], p.count["노션에 보낼 고친 글"]), (4, 0))

    def test_person_edit_is_sent(self):
        p = self.go(item(1, title="내 제목", version=4), page("n1", "글"), self.base(), [(4, ME, ["title"])])
        self.assertEqual([c[2] for c in p.api.sent], [{"properties": {"이름": {"title": nm.text("내 제목")}}}])

    def test_bot_task_finished_by_a_person_goes_to_notion(self):
        it = item(1, title="봇 일", status="done", version=4, by="claude-code")
        p = self.go(it, page("n1", "봇 일", 담당=("select", {"name": "클로드코드"})), self.base(title="봇 일"),
                    [(1, "claude-code", ["title", "status"]), (4, ME, ["status"])])
        self.assertEqual([c[2]["properties"] for c in p.api.sent], [{"완료": {"checkbox": True}, "진행 상태": {"select": None}}])

    def test_own_writes_do_not_echo(self):
        it = item(1, title="노션에서 온 제목", version=4)  # 이 도구가 쓴 판인데 맞춘 기록은 옛것이다
        p = self.go(it, page("n1", "글"), self.base(), [(4, "notion-sync", ["title"])])
        self.assertEqual((p.api.sent, p.eng.calls, p.count["엔그램 기록에 없는 차이(노션에 안 보냄)"]), ([], [], 1))
        p = self.go(it, page("n1", "노션 둘째"), self.base(), [(4, "notion-sync", ["title"])])
        self.assertEqual(([c[2]["changes"] for c in p.eng.calls], p.api.sent), ([{"title": "노션 둘째"}], []))
        self.assertNotIn("holds", p.state["pages"]["n1"])

    def test_bot_and_notion_on_the_same_field_takes_notion(self):
        p = self.go(item(1, title="봇 제목", version=4), page("n1", "노션 제목"), self.base(), [(4, "claude-code", ["title"])])
        self.assertEqual(([c[2]["changes"] for c in p.eng.calls], p.api.sent), ([{"title": "노션 제목"}], []))
        self.assertEqual(p.state["pages"]["n1"]["base"]["title"], ["노션 제목", "노션 제목"])
        self.assertNotIn("holds", p.state["pages"]["n1"])

    def test_person_and_notion_on_the_same_field_is_held_even_after_a_bot_edit(self):
        it = item(1, title="내 제목", version=4)
        p = self.go(it, page("n1", "노션 제목"), self.base(), [(4, ME, ["title"])])
        st = p.state["pages"]["n1"]
        self.assertEqual((p.eng.calls, p.api.sent, list(st["holds"]), st["seen"]), ([], [], ["title"], 3))  # seen 을 올리지 않는다
        # 그 뒤 봇이 같은 칸을 또 고쳐도 사람이 고친 칸이라 노션 값으로 풀지 않는다
        p = self.go({**it, "title": "봇 제목", "version": 5}, page("n1", "노션 제목"), st["base"], [(4, ME, ["title"]), (5, "claude-code", ["title"])])
        self.assertEqual((p.eng.calls, p.api.sent, list(p.state["pages"]["n1"]["holds"])), ([], [], ["title"]))

    def test_person_then_bot_sends_what_the_person_saved(self):
        mine, then = "# 글\n\n사람 글", "# 글\n\n사람 글\n\n봇 줄"
        it = item(1, "note", "글", then, version=5)
        p = self.go(it, page("n1", "글"), self.base(body=["", ""]), [(4, ME, ["body"]), (5, "claude-code", ["body"])],
                    {(1, 4): {"title": "글", "body": mine}})
        self.assertEqual(nm.plain(p.api.blocks["n1"]), "사람글")
        st = p.state["pages"]["n1"]
        self.assertEqual((st["v"], st["seen"], st["mirror"], "holds" in st), (5, 5, "사람 글", False))
        self.assertEqual(st["base"]["body"], [ns.words(p.api.blocks["n1"]), ns.body_words(then, "글")])
        # 사람 제목 뒤 봇 제목: 사람 제목을 보낸다
        p = self.go(item(2, title="봇 제목", version=5), page("n1", "글"), self.base(), [(4, ME, ["title"]), (5, "claude-code", ["title"])],
                    {(2, 4): {"title": "내 제목"}})
        self.assertEqual([c[2] for c in p.api.sent], [{"properties": {"이름": {"title": nm.text("내 제목")}}}])
        self.assertEqual(p.state["pages"]["n1"]["base"]["title"], ["내 제목", "봇 제목"])

    def test_bot_line_survives_a_later_notion_edit(self):
        blocks = [para("하나"), para("둘")]
        body = "# 글\n\n하나\n\n봇이 더한 줄\n\n둘"
        it, agreed = item(1, "note", "글", body, version=4), ns.words(blocks)
        p = self.go(it, page("n1", "글"), self.base(body=[agreed, agreed]), [(4, "claude-code", ["body"])], blocks=blocks)
        st = p.state["pages"]["n1"]
        self.assertEqual((p.api.sent, p.eng.calls, st["mirror"]), ([], [], "하나\n\n둘"))
        # 노션에서 「하나」를 고친다. 봇 줄은 남고 고친 줄만 들어온다
        p = self.go(it, page("n1", "글"), st["base"], [(4, "claude-code", ["body"])], blocks=[para("하나 고침"), para("둘")], seen=4,
                    mirror=st["mirror"])
        self.assertEqual(p.eng.calls[0][2]["changes"], {"body": "# 글\n\n하나 고침\n\n봇이 더한 줄\n\n둘"})
        self.assertEqual((p.state["pages"]["n1"]["mirror"], "holds" in p.state["pages"]["n1"]), ("하나 고침\n\n둘", False))

    def test_bot_body_and_notion_body_both_changed(self):
        notion, body = [para("하나 고침"), para("둘")], "# 글\n\n하나\n\n둘\n\n봇 줄"
        agreed = ns.words([para("하나"), para("둘")])
        it = item(1, "note", "글", body, version=4)
        p = self.go(it, page("n1", "글"), self.base(body=[agreed, agreed]), [(4, "claude-code", ["body"])], {(1, 3): {"title": "글", "body": "# 글\n\n하나\n\n둘"}},
                    blocks=notion)
        self.assertEqual(p.eng.calls[0][2]["changes"], {"body": "# 글\n\n하나 고침\n\n둘\n\n봇 줄"})
        # 노션의 옛 본문을 모르면(맞출 때 두 본문이 달랐고 mirror 도 없다) 보류
        p = self.go(it, page("n1", "글"), self.base(body=[agreed, "x"]), [(4, "claude-code", ["body"])], blocks=notion)
        self.assertEqual((p.eng.calls, list(p.state["pages"]["n1"]["holds"])), ([], ["body"]))

    def test_bot_written_items_are_not_sent(self):
        at = "2026-12-25T10:00:00+09:00"
        p = pull([item(1, title="내 글", by=ME, at=at), item(2, title="봇 글", by="claude-code", at=at)], push=True, humans=[ME], history=Hist())
        self.assertEqual(([x["id"] for x in p.fresh("notion-sync", [])], p.count["봇이 엔그램에 새로 쓴 글(노션에 안 보냄)"]), ([1], 1))

    def test_note_author_column(self):
        p = pull()
        p.run([("notes", page("n1", "봇 노트", 작성=("select", {"name": "봇"}))), ("notes", page("n2", "내 노트", 작성=("select", {"name": "나"}))),
               ("notes", page("n3", "빈 칸"))])
        self.assertEqual([c[2]["said_by"] for c in p.eng.calls], ["bot", "user", "user"])
        self.assertEqual(p.count["새 노트(봇)"], 1)

    def test_new_note_from_a_person_is_marked_me(self):
        it = item(1, "note", "새 노트", "# 새 노트\n\n내용", by=ME, at="2026-12-25T10:00:00+09:00")
        p = pull([it], push=True, humans=[ME], history=Hist())
        p.m["dbs"] = {db: {"id": db, "ds": f"ds-{db}"} for db in nm.DBS}
        made, real = [], p.api.call

        def call(method, path, body=None):
            if path == "/v1/pages":
                made.append(body)
                return {"id": "n-1"}
            if path == "/v1/pages/n-1" and method == "GET":
                return page("n-1", "새 노트")
            if path.split("?")[0].endswith("/query"):
                return {"results": [], "has_more": False}
            return {"templates": []} if path.endswith("/templates") else real(method, path, body)
        p.api.call = call
        p.send_new(p.fresh("notion-sync", []), SendNew.full(None, [it]), lambda: None)
        self.assertEqual(made[0]["properties"][ns.AUTHOR], {"select": {"name": "나"}})


class Trash(unittest.TestCase):
    """노션 휴지통에 간 글은 엔그램에서 숨기고, 되살리면 되살린다."""

    def make(self, items, keys, answers=None):
        p = pull(items, {k: {"id": v} for k, v in keys.items()})
        self.asked, real = [], p.api.call

        def call(method, path, body=None):
            if method == "GET" and path.startswith("/v1/pages/"):
                self.asked.append(path.split("/")[3])
                a = (answers or {})[path.split("/")[3]]
                if isinstance(a, Exception):
                    raise a
                return a
            return real(method, path, body)
        p.api.call = call
        return p

    def test_only_pages_in_the_trash_are_hidden(self):
        items = [item(1), item(2, "note"), item(3), item(4, status="done"), item(5, "event", status="cancelled"), item(9, "note", type="기억")]
        keys = {"tasks:1": "n1", "notes:2": "n2", "tasks:3": "n3", "tasks:4": "n4", "tasks:5": "n5", "memories:9": "n9"}
        p = self.make(items, keys, {"n1": {**page("n1", "글"), "in_trash": True}, "n2": ns.Failed("노션 GET → 404"),
                                    "n3": page("n3", "글"), "n4": {**page("n4", "글"), "in_trash": True}})
        self.assertEqual(p.sweep({}, 20), 0)
        self.assertEqual(self.asked, ["n1", "n2", "n3"])  # 끝낸 일·이미 숨긴 글·기억 DB 페이지는 묻지도 않는다
        self.assertEqual(p.eng.calls, [("PUT", "/item", {"id": 1, "expected_version": 3, "changes": {"status": "cancelled"}, "said_by": "bot"})])
        self.assertEqual((p.count["노션에서 못 읽은 짝 글(그대로 둠)"], p.count["노션 DB 밖에 있는 짝 글(그대로 둠)"],
                          p.count["노션에서 지운 끝낸 할 일(그대로 둠)"]), (1, 1, 1))

    def test_too_many_at_once_hides_nothing(self):
        p = self.make([item(1), item(2), item(3)], {"tasks:1": "n1", "tasks:2": "n2", "tasks:3": "n3"})
        self.assertEqual(p.sweep({}, 2), 3)
        self.assertEqual((self.asked, p.eng.calls), ([], []))
        self.assertTrue(any(k.startswith("멈춤") for k in p.count))

    def test_restored_in_notion_is_restored_here(self):
        items = [item(6, status="cancelled", hid=["notion-sync", "todo"]), item(7, "note", status="cancelled", hid=["notion-sync", None]),
                 item(8, status="cancelled", hid=[ME, "todo"])]
        p = self.make(items, {"tasks:6": "n6", "notes:7": "n7", "tasks:8": "n8"})
        live = {k: ("tasks", page(k, "글")) for k in ("n6", "n7", "n8")}
        self.assertEqual(p.sweep(live, 20), 0)
        self.assertEqual([(c[2]["id"], c[2]["changes"]) for c in p.eng.calls], [(6, {"status": "todo"}), (7, {"status": "active"})])

    def test_guard_is_recorded_once_and_cleared(self):
        with tempfile.TemporaryDirectory() as d:
            ns.incident(d, "notion-sync", False, "정상")  # fail 앞의 ok 는 쓰지 않는다
            for _ in range(2):
                ns.incident(d, "notion-sync", True, "많음")
            ns.incident(d, "notion-check", True, "다른 출처")
            ns.incident(d, "notion-sync", False, "정상")
            ns.incident(d, "notion-sync", False, "정상")
            with open(f"{d}/incidents.tsv", encoding="utf-8") as f:
                rows = [ln.split("\t")[1:] for ln in f.read().splitlines()]
        self.assertEqual(rows, [["notion-sync", "fail", "많음"], ["notion-check", "fail", "다른 출처"], ["notion-sync", "ok", "정상"]])


class Mirror(unittest.TestCase):
    def test_mirror_is_filled_only_when_notion_is_unchanged(self):
        same, other = [para("노션 본문")], [para("그 뒤 고친 본문")]
        state = {"cursor": None, "retry": [], "pages": {
            "n1": {"id": 1, "v": 3, "base": {"body": [ns.words(same), "엔그램 본문"]}},
            "n2": {"id": 2, "v": 3, "base": {"body": [ns.words(same), "엔그램 본문"]}},
            "n3": {"id": 3, "v": 3, "base": {"body": ["같음", "같음"]}}}}
        p = pull([item(1, "note"), item(2, "note"), item(3, "note")], {}, {"n1": same, "n2": other, "n3": same}, state=state)
        p.fill_mirrors(10)
        pages = p.state["pages"]
        self.assertEqual((pages["n1"]["mirror"], "mirror" in pages["n2"], "mirror" in pages["n3"], p.state["mirror_tried"]),
                         ("노션 본문", False, False, ["n2"]))
        p.fill_mirrors(10)  # 한 번 본 것은 다시 읽지 않는다
        self.assertEqual(p.state["mirror_tried"], ["n2"])


class MainRuns(unittest.TestCase):
    """설정부터 상태 파일까지. 노션·엔그램·변경 기록만 가짜."""

    def go(self, d, args, items, rows=(), events=None, states=None, pages=()):
        api, eng = Api({f"p{i}": [] for i in range(1, 8)}), Eng()
        api.rows = {"tasks": list(rows), "notes": []}
        real = api.call
        api.call = lambda m, path, body=None: page(path.split("/")[3], "글") if m == "GET" and path.startswith("/v1/pages/") else real(m, path, body)
        data = {"tz": "Asia/Seoul", "items": items, "areas": [], "made": {}}
        out = io.StringIO()
        with mock.patch.object(ns, "Notion", lambda tok, write=False: api), mock.patch.object(ns, "Engram", lambda *a: eng), \
                mock.patch.object(ns, "changed", lambda *a: list(pages)), mock.patch.object(ns, "read_engram", lambda *a: data), \
                mock.patch.object(ns, "History", lambda db: Hist(events, states)), contextlib.redirect_stdout(out):
            code = ns.main([*args, "--config", f"{d}/notion.toml"])
        if os.path.exists(f"{d}/state.json.lock"):
            os.remove(f"{d}/state.json.lock")  # 잠금은 프로세스가 끝나야 풀린다
        with open(f"{d}/state.json", encoding="utf-8") as f:
            return code, json.load(f), api, eng, out.getvalue()

    def incidents(self, d):
        with open(f"{d}/incidents.tsv", encoding="utf-8") as f:
            return [ln.split("\t")[1:] for ln in f.read().splitlines()]

    def test_trash_guard_then_override_then_wait(self):
        items = [item(i) for i in range(1, 7)]
        with tempfile.TemporaryDirectory() as d:
            files(d, "trash_max = 2\n")
            code, state, api, eng, out = self.go(d, ["pull"], items)
            self.assertEqual((code, eng.calls), (1, []), out)  # 짝 6개가 노션 DB 에 없다: 한도 2 를 넘어 하나도 숨기지 않는다
            self.assertEqual([x[1] for x in api.sent if not x[1].split("?")[0].endswith("/query")], [])
            self.assertEqual(self.incidents(d)[0][:2], ["notion-sync", "fail"])
            code, state, api, eng, out = self.go(d, ["pull", "--trash-max", "10"], items)
            self.assertEqual((code, eng.calls), (0, []), out)  # 하나씩 물어보니 휴지통에 간 것은 없다
            self.assertIn("노션 DB 밖에 있는 짝 글(그대로 둠) 6", out)
            self.assertEqual(self.incidents(d)[-1][:2], ["notion-sync", "ok"])
            code, state, api, eng, out = self.go(d, ["pull"], items)  # 한 시간 안에는 다시 살피지 않는다
            self.assertEqual([x for x in api.sent if x[1].split("?")[0].endswith("/query")], [])
            self.assertEqual(state["mode"], "pull")

    def test_sync_sends_a_person_edit_and_keeps_a_bot_edit(self):
        with tempfile.TemporaryDirectory() as d:
            files(d, f'humans = ["{ME}"]\n')
            base = {"title": ["글", "글"], "project": [None, None], "status": ["todo", "todo"], "day": [None, None], "body": ["", ""]}
            with open(f"{d}/state.json", "w", encoding="utf-8") as f:
                json.dump({"cursor": None, "retry": [], "trash_at": "2999-01-01T00:00:00+00:00",
                           "pages": {"p1": {"id": 1, "v": 3, "base": base}, "p2": {"id": 2, "v": 3, "base": base}}}, f)
            items = [item(1, title="내 제목", version=4), item(2, title="봇 제목", version=4)]
            code, state, api, eng, out = self.go(d, ["sync"], items, events={1: [(4, ME, ["title"])], 2: [(4, "claude-code", ["title"])]})
            self.assertEqual(code, 0, out)
            self.assertEqual([(x[1], x[2]) for x in api.sent], [("/v1/pages/p1", {"properties": {"이름": {"title": nm.text("내 제목")}}})])
            self.assertEqual((state["pages"]["p2"]["base"]["title"], state["pages"]["p2"]["v"], state["mode"]), (["글", "봇 제목"], 4, "sync"))


def files(d, extra=""):
    """시험용 설정·짝 기록·토큰. 짝: 할 일 1~6 → p1~p6, 노트 3 → p3."""
    pages = {f"tasks:{i}": {"id": f"p{i}"} for i in (1, 2, 4, 5, 6)} | {"notes:3": {"id": "p3"}}
    out = {"notion.toml": f'map = "{d}/map.json"\ntoken_file = "{d}/tok"\n[sync]\nsince = "2026-12-21T22:28:00+09:00"\n'
                          f'state = "{d}/state.json"\ntoken_file = "{d}/tok"\n{extra}',
           "tok": "x", "map.json": json.dumps({"dbs": {k: {"ds": k} for k in (*ns.PROPS, "projects")}, "pages": pages})}
    for name, text in out.items():
        with open(os.path.join(d, name), "w", encoding="utf-8") as f:
            f.write(text)


class SyncNeedsPeople(unittest.TestCase):
    def test_sync_is_refused_without_people(self):
        with tempfile.TemporaryDirectory() as d:
            files(d)
            with self.assertRaises(SystemExit) as x:
                ns.main(["sync", "--config", f"{d}/notion.toml"])
            self.assertIn("humans", str(x.exception))
            files(d, 'humans = ["notion-sync"]\n')
            with self.assertRaises(SystemExit) as x:
                ns.main(["sync", "--config", f"{d}/notion.toml"])
            self.assertIn("이름표", str(x.exception))
            self.assertFalse(os.path.exists(f"{d}/state.json.lock"))


class Check(unittest.TestCase):
    """읽기만 하는 점검."""

    def scene(self):
        tasks = [page("p1", "같은 글"), page("p2", "노션 제목"), page("p5", "엔그램에서 지운 글"), page("p7", "보류 글"),
                 page("p8", "새 노션 글", created="2026-12-24T00:00:00.000Z"), page("p9", "옛 노션 글", created="2026-11-01T00:00:00.000Z"),
                 page("p10", "방금 쓴 글", created="2026-12-26T01:00:00.000Z")]
        notes = [page("p3", "노트", 작성=("select", {"name": "나"}))]  # 엔그램에서는 봇이 쓴 노트
        items = [item(1, title="같은 글"), item(2, title="다른 제목"), item(3, "note", "노트", "# 노트\n\n엔그램에만", by="claude-code"),
                 item(4, title="노션에서 지운 글"), item(5, title="엔그램에서 지운 글", status="cancelled"), item(6, title="끝낸 일", status="done"),
                 item(7, title="보류 글")]
        state = {"cursor": "2026-12-26T00:00:00.000Z", "retry": [], "mode": "pull", "pages": {
            "p3": {"id": 3, "v": 3, "base": {"title": ["노트", "노트"], "project": [None, None], "body": ["", ns.body_words("# 노트\n\n엔그램에만", "노트")]}},
            "p7": {"id": 7, "v": 3, "base": {"title": ["글", "글"]}, "holds": {"title": {"notion": "보류 글", "engram": "보류 글?"}}}}}
        data = {"tz": "Asia/Seoul", "items": items, "areas": [], "made": {}, "sources": {"p1": [1, 11]}}
        return tasks, notes, state, data

    def run_check(self, d, tasks, notes, data, *args):
        api = Api()
        api.rows = {"tasks": tasks, "notes": notes}
        out = io.StringIO()

        def no_engram(*a, **k):
            raise AssertionError("점검은 엔그램 API 를 부르지 않는다")
        with mock.patch.object(ns, "Notion", lambda tok, write=False: api), mock.patch.object(ns, "Engram", no_engram), \
                mock.patch.object(ns, "History", no_engram), mock.patch.object(ns, "read_engram", lambda db, actor, extra=None: dict(data)), \
                contextlib.redirect_stdout(out):
            code = ns.main(["check", "--config", f"{d}/notion.toml", *args])
        self.assertEqual([x for x in api.sent if not x[1].split("?")[0].endswith("/query")], [])  # 노션에 쓰지 않는다
        with open(f"{d}/notion-check.json", encoding="utf-8") as f:
            return code, json.load(f), out.getvalue()

    def snap(self, d):
        out = {}
        for name in ("state.json", "map.json", "state.json.lock"):
            path = f"{d}/{name}"
            if os.path.exists(path):
                with open(path, "rb") as f:
                    out[name] = (f.read(), os.stat(path).st_mtime_ns)
        return out

    def incidents(self, d):
        try:
            with open(f"{d}/incidents.tsv", encoding="utf-8") as f:
                return [ln.split("\t")[1:3] for ln in f.read().splitlines()]
        except FileNotFoundError:
            return []

    def test_counts_baseline_new_and_cleared(self):
        tasks, notes, state, data = self.scene()
        with tempfile.TemporaryDirectory() as d:
            files(d, f'humans = ["{ME}"]\n[check]\nwait = 0\n')
            with open(f"{d}/state.json", "w", encoding="utf-8") as f:
                json.dump(state, f)
            before = self.snap(d)
            code, got, out = self.run_check(d, tasks, notes, data)
            self.assertEqual(self.snap(d), before)  # 상태 파일·짝 기록은 그대로, 잠금 파일도 만들지 않는다
            self.assertEqual(code, 0, out)
            self.assertEqual(set(got["last"]), {"dup:source:p1", "diff:p2:title", "gone_notion:p4", "gone_engram:p5", "hold:p7:title",
                                                "missing_engram:p8"})
            self.assertEqual(got["new"], [])
            c = got["counts"]
            self.assertEqual((c["짝"], c["값이 다른 짝(동기화가 알고 둔 것)"], c["노션에서 지운 끝낸 할 일(그대로 둠)"], c["짝 없는 옛 노션 글(안 넣음)"],
                              c["동기화가 아직 안 본 새 노션 글"], c["「작성」과 엔그램 작성자가 다른 노트"]), (7, 1, 1, 1, 1, 1))
            self.assertEqual(self.incidents(d), [])  # 처음은 기준만 잡고 알리지 않는다
            # 새 문제: 엔그램에서 1 을 지웠다
            data["items"] = [{**it, "status": "cancelled"} if it["id"] == 1 else it for it in data["items"]]
            code, got, out = self.run_check(d, tasks, notes, data)
            self.assertEqual((code, got["new"]), (1, ["gone_engram:p1"]), out)
            self.assertEqual(self.incidents(d), [["notion-check", "fail"]])
            code, got, out = self.run_check(d, tasks, notes, data)  # 그대로면 장애 기록은 한 줄
            self.assertEqual((code, self.incidents(d)), (1, [["notion-check", "fail"]]))
            # 풀렸다. 기준에 있던 2 의 제목 차이도 풀리면 기준에서 빠져, 다시 생기면 새 문제다
            data["items"] = [{**it, "status": "todo"} if it["id"] == 1 else {**it, "title": "노션 제목"} if it["id"] == 2 else it for it in data["items"]]
            code, got, out = self.run_check(d, tasks, notes, data)
            self.assertEqual((code, got["new"], self.incidents(d)[-1]), (0, [], ["notion-check", "ok"]), out)
            self.assertNotIn("diff:p2:title", got["baseline"])
            data["items"] = [{**it, "title": "또 다른 제목"} if it["id"] == 2 else it for it in data["items"]]
            code, got, out = self.run_check(d, tasks, notes, data)
            self.assertEqual((code, got["new"]), (1, ["diff:p2:title"]))
            code, got, out = self.run_check(d, tasks, notes, data, "--baseline")  # 받아들이면 기준을 다시 잡는다
            self.assertEqual((code, got["new"]), (0, []))
            self.assertEqual(self.snap(d), before)

    def test_waits_for_a_running_sync_and_never_creates_the_lock(self):
        tasks, notes, state, data = self.scene()
        with tempfile.TemporaryDirectory() as d:
            files(d, '[check]\nwait = 0\n')
            with open(f"{d}/state.json", "w", encoding="utf-8") as f:
                json.dump(state, f)
            fd = os.open(f"{d}/state.json.lock", os.O_WRONLY | os.O_CREAT, 0o600)
            ns.fcntl.flock(fd, ns.fcntl.LOCK_EX)
            before = self.snap(d)
            try:
                out = io.StringIO()
                with mock.patch.object(ns, "read_engram", mock.Mock(side_effect=AssertionError)), contextlib.redirect_stdout(out):
                    self.assertEqual(ns.main(["check", "--config", f"{d}/notion.toml"]), 0)
                self.assertFalse(os.path.exists(f"{d}/notion-check.json"))
            finally:
                os.close(fd)
            code, got, out = self.run_check(d, tasks, notes, data)  # 잠금이 풀리면 돈다. 잠금 파일은 건드리지 않는다
            self.assertEqual(self.snap(d), before)

    def test_body_is_compared_once_per_edit(self):
        tasks, notes, state, data = self.scene()
        with tempfile.TemporaryDirectory() as d:
            files(d, '[check]\nwait = 0\nbody_max = 2\n')
            with open(f"{d}/state.json", "w", encoding="utf-8") as f:
                json.dump(state, f)
            code, got, out = self.run_check(d, tasks, notes, data)
            self.assertEqual((got["counts"]["본문을 아직 안 견준 짝"], got["filling"]), (2, True))
            code, got, out = self.run_check(d, tasks, notes, data)
            self.assertEqual((got["counts"]["본문을 아직 안 견준 짝"], got["filling"], len(got["body"])), (0, False, 4))
            self.assertEqual(self.incidents(d), [])  # 본문을 다 견줄 때까지 나온 문제는 기준이다


class ReadOnly(unittest.TestCase):
    def test_notion_writes_are_refused(self):
        for method, path in (("POST", "/v1/pages"), ("PATCH", "/v1/pages/x"), ("DELETE", "/v1/blocks/x")):
            with self.assertRaises(RuntimeError):
                ns.Notion("t").call(method, path)


if __name__ == "__main__":
    unittest.main()
