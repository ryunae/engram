import contextlib
import io
import json
import os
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
        return {"items": [{"id": self.n}], "project": {"id": self.n}}


def pull(items=(), pages=None, blocks=None, eng="new", state=None, areas=(), made=None, projects=None, fail=None, push=False):
    state = state if state is not None else {"cursor": None, "pages": {}, "retry": []}
    return ns.Sync(Api(blocks), Eng(fail) if eng == "new" else eng, {"dbs": {}, "pages": pages or {}}, state,
                   {"tz": "Asia/Seoul", "items": list(items), "areas": list(areas), "made": made or {}}, {}, SINCE, projects, push)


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


class ReadOnly(unittest.TestCase):
    def test_notion_writes_are_refused(self):
        for method, path in (("POST", "/v1/pages"), ("PATCH", "/v1/pages/x"), ("DELETE", "/v1/blocks/x")):
            with self.assertRaises(RuntimeError):
                ns.Notion("t").call(method, path)


if __name__ == "__main__":
    unittest.main()
