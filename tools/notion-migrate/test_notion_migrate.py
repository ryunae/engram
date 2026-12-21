import contextlib
import io
import json
import os
import tempfile
import unittest
from unittest import mock

import notion_migrate as nm


def kinds(blocks):
    return [b["type"] for b in blocks]


def words(rich):
    return "".join(t["text"]["content"] for t in rich if t["type"] == "text")


class Fake:
    """노션 대신 요청을 모으고 id 를 지어 준다. answers[(method, path)] 가 있으면 그 답을 준다."""

    def __init__(self, answers=None):
        self.calls, self.n, self.dry, self.reads, self.answers = [], 0, None, True, answers or {}

    def call(self, method, path, body=None):
        self.calls.append((method, path, body))
        self.n += 1
        return self.answers.get((method, path.split("?")[0])) or {"id": f"p{self.n}", "data_sources": [{"id": f"ds{self.n}"}],
                                                                  "results": [], "has_more": False, "properties": {}}


def item(id, kind="note", title="", body="", **kw):
    base = {"id": id, "kind": kind, "type": None, "subkind": None, "title": title, "body": body, "tags": [], "by": "user",
            "at": "2026-12-01T09:00:00.123+09:00", "status": "active", "day": "2026-12-01", "starts_at": None, "ends_at": None,
            "end_day": None, "tz": None, "repeat": None, "assignee": None, "project_id": None, "props": {}, "folder": None,
            "status_at": None, "claim": None}
    return {**base, **kw}


def data(items, links=(), aliases=(), rules=None):
    return {"tz": "Asia/Seoul", "items": list(items), "links": list(links), "aliases": list(aliases), "labels": {"area": "영역", "related": "관련", "depends_on": "선행", "parent": "부모"},
            "types": {}, "rules": rules}


def dbs():
    return {db: {"id": db, "ds": f"ds-{db}"} for db in nm.DBS}


def title(sp):
    return words(sp["props"]["title"]["title"])


class Markdown(unittest.TestCase):
    def test_blocks(self):
        md = "# 제목\n\n문단 **굵게** `코드`\n이어짐\n\n- 하나\n  - 둘\n- [x] 끝남\n1. 번호\n\n> 인용\n\n---\n\n```py\nx = 1\n```\n\n| a | b |\n|---|---|\n| 1 | 2 \\| 3 |\n"
        b = nm.md_blocks(md)
        self.assertEqual(kinds(b), ["heading_1", "paragraph", "bulleted_list_item", "to_do", "numbered_list_item",
                                    "quote", "divider", "code", "table"])
        para = b[1]["paragraph"]["rich_text"]
        self.assertEqual(words(para), "문단 굵게 코드\n이어짐")
        self.assertTrue(para[1]["annotations"]["bold"] and para[3]["annotations"]["code"])
        self.assertEqual(kinds(b[2]["bulleted_list_item"]["children"]), ["bulleted_list_item"])
        self.assertTrue(b[3]["to_do"]["checked"])
        self.assertEqual(b[7]["code"]["language"], "python")
        rows = b[8]["table"]["children"]
        self.assertEqual(b[8]["table"]["table_width"], 2)
        self.assertEqual([words(c) for c in rows[1]["table_row"]["cells"]], ["1", "2 | 3"])

    def test_deep_list_flattens_to_two_levels(self):
        b = nm.md_blocks("- a\n  - b\n    - c\n      - d")
        c = b[0]["bulleted_list_item"]["children"][0]["bulleted_list_item"]["children"]
        self.assertEqual([words(x["bulleted_list_item"]["rich_text"]) for x in c], ["c", "d"])
        self.assertNotIn("children", c[0]["bulleted_list_item"])

    def test_mention_and_unresolved_link(self):
        b = nm.md_blocks("[[있음]] 과 [[없음|별칭]]", lambda ref: "page-1" if ref == "있음" else None)
        rich = b[0]["paragraph"]["rich_text"]
        self.assertEqual(rich[0], {"type": "mention", "mention": {"type": "page", "page": {"id": "page-1"}}})
        self.assertEqual(words(rich), " 과 [[없음|별칭]]")

    def test_link(self):
        rich = nm.inline("[글](https://a.b/c) 와 https://x.y/z.", lambda r: None)
        self.assertEqual(rich[0]["text"]["link"]["url"], "https://a.b/c")
        self.assertEqual(rich[2]["text"], {"content": "https://x.y/z", "link": {"url": "https://x.y/z"}})
        self.assertEqual(rich[3]["text"]["content"], ".")

    def test_callout(self):
        md = "> [!warning]- 조심\n> 첫 줄\n> - 가\n>   - 나\n>     - 다\n>\n> > [!info] 안쪽\n\n> 그냥 인용"
        out = nm.md_blocks(md)
        call = out[0]
        self.assertEqual(call["type"], "callout")
        self.assertEqual(call["callout"]["icon"], {"type": "emoji", "emoji": "⚠️"})
        self.assertEqual(words(call["callout"]["rich_text"]), "조심")
        kinds = [b["type"] for b in call["callout"]["children"]]
        self.assertEqual(kinds, ["paragraph", "bulleted_list_item", "quote"])
        item = call["callout"]["children"][1]  # 콜아웃 안 목록은 한 단계까지만 들여 쓴다(요청당 깊이 2): 「다」는 「나」 옆으로
        self.assertEqual([words(b["bulleted_list_item"]["rich_text"]) for b in nm.kids(item)], ["나", "다"])
        self.assertFalse(any(nm.kids(b) for b in nm.kids(item)))
        self.assertEqual(out[1]["type"], "quote")  # [!..] 없는 인용은 그대로
        self.assertEqual(words(nm.md_blocks("> [!note]")[0]["callout"]["rich_text"]), "Note")  # 제목이 없으면 종류 이름

    def test_drop_title(self):
        self.assertEqual(nm.drop_title("\n# 제목\n\n본문", "제목"), "본문")
        self.assertEqual(nm.drop_title("## 제목\n본문", "제목"), "본문")
        self.assertEqual(nm.drop_title("# 다른 제목\n본문", "제목"), "# 다른 제목\n본문")
        self.assertEqual(nm.drop_title("본문\n# 제목", "제목"), "본문\n# 제목")

    def test_unknown_language_and_unclosed_fence(self):
        b = nm.md_blocks("```nope\na\nb")
        self.assertEqual(b[0]["code"]["language"], "plain text")
        self.assertEqual(words(b[0]["code"]["rich_text"]), "a\nb")


class Limits(unittest.TestCase):
    def test_chunks_count_utf16(self):
        self.assertEqual(nm.chunks("가" * 4500), ["가" * 2000, "가" * 2000, "가" * 500])
        parts = nm.chunks("😀" * 1001)  # 이모지는 UTF-16 으로 두 칸
        self.assertEqual([len(p) for p in parts], [1000, 1])

    def test_long_paragraph_splits_into_blocks(self):
        b = nm.md_blocks("가" * (2000 * nm.RICH_MAX + 1))
        self.assertEqual(kinds(b), ["paragraph", "paragraph"])
        self.assertTrue(all(len(t["text"]["content"]) <= 2000 for x in b for t in x["paragraph"]["rich_text"]))

    def test_big_table_splits_with_header(self):
        md = "| h |\n|---|\n" + "".join(f"| {i} |\n" for i in range(150))
        t = nm.md_blocks(md)
        self.assertEqual(len(t), 2)
        self.assertEqual([len(x["table"]["children"]) for x in t], [100, 52])
        self.assertEqual(words(t[1]["table"]["children"][0]["table_row"]["cells"][0]), "h")

    def test_batches(self):
        para = {"type": "paragraph", "paragraph": {"rich_text": []}}
        self.assertEqual([len(x) for x in nm.batches([para] * 250)], [100, 100, 50])
        nested = {"type": "bulleted_list_item", "bulleted_list_item": {"rich_text": [], "children": [para] * 99}}
        self.assertEqual([len(x) for x in nm.batches([nested] * 15)], [10, 5])  # 1000 블록 한도




class Plan(unittest.TestCase):
    def sample(self):
        d = data([
            item(1, "project", "개인", subkind="area", status="활성"),
            item(2, "project", "엔그램", subkind="repo", status="보관", project_id=1, props={"repo_url": "https://g/e", "dev_path": "x"}),
            item(3, title="노트", body="[[다른 노트]] 와 [[엔그램]]", tags=["a/b", "혼자"], project_id=2, type="볼트 노트"),
            item(4, title="다른 노트", tags=["a/b"]),
            item(5, "task", "봇 일", status="todo", project_id=2,
                 props={"pr": "https://g/pr/1", "for": "devbot(개발)", "kind": "decision", "branch": "b"}),
            item(6, "task", "사람 일", status="todo", day="2026-12-24", project_id=2),
            item(7, "task", "오래 끝난 일", status="done", status_at="2026-01-01T00:00:00+09:00"),
            item(8, "task", "최근 끝난 일", status="done", status_at="2026-12-01T00:00:00+09:00"),
            item(9, "task", "취소된 봇 일", status="cancelled", props={"repo": "o/r"}),
            item(10, "event", "약속", starts_at="09:00:00"),
            item(11, type="기억", title="선호 하나", body="\n# 줄 하나\n둘", props={"종류": "선호", "출처": "사용자가 말함"}),
            item(12, title="봇 공통 규칙"),
            item(13, type="밥", props={"아침": "밥"}),
            item(14, type="습관", props={"r1": "했음"}),
            item(15, title="버린 노트", status="cancelled"),
            item(16, "log", "작업일지"),
            item(17, "task", "끝난 봇 일", status="done", status_at="2026-12-20T00:00:00+09:00", props={"repo": "o/r"}),
            item(18, "task", "기다리는 봇 일", status="blocked", props={"repo": "o/r", "for": "muse", "kind": "hold"}),
            item(19, "task", "옛 봇 일", status="done", project_id=2, props={"repo": "o/r"}),
            item(20, "task", "하는 중", status="todo", assignee="claude-code", claim={"at": "x", "until": "y"}, props={"repo": "o/r"}),
            item(21, "task", "모르는 봇", status="todo", props={"for": "dohwa"}),
            item(22, "task", "막힌 사람 일", status="blocked"),
        ], links=[[3, 4, "related", None], [6, 1, "area", None], [5, 18, "depends_on", None]], rules=12)
        d["types"], d["day_types"] = {"습관": {"props": [{"name": "r1", "label": "걷기"}]}}, ["밥", "습관"]
        d["owners"] = {"devbot": "개발봇"}  # 설정 [owners] 가 표에 더한다
        return d

    def test_where_each_kind_goes(self):
        specs, target = nm.plan(self.sample(), since="2026-06-24")
        by = {sp["key"]: sp for sp in specs}
        self.assertEqual(list(by), ["areas:1", "projects:2", "notes:3", "notes:4", "tasks:5", "tasks:6", "tasks:8", "tasks:10",
                                    "tasks:18", "tasks:20", "tasks:21", "tasks:22"])  # 기억·하루 기록은 꺼져 있다
        proj = by["projects:2"]
        self.assertEqual(proj["rels"], {"영역 · 자원": ["areas:1"]})
        self.assertEqual(proj["props"]["상태"], {"status": {"name": "중단"}})
        self.assertEqual(proj["head"], [{"type": "bookmark", "bookmark": {"url": "https://g/e"}}])  # 저장소 주소는 본문 맨 위
        self.assertEqual(nm.render(proj, {}, target)[1][0]["type"], "bookmark")
        note = by["notes:3"]
        self.assertEqual(sorted(note["props"]), ["title"])  # 새 칸 없음
        self.assertEqual(note["rels"], {"프로젝트": ["projects:2"], "연결된 노트": ["notes:4"], "영역 · 자원": ["areas:1"]})  # 영역은 프로젝트의 영역
        self.assertEqual(by["notes:4"]["rels"]["연결된 노트"], ["notes:3"])  # 관련은 양쪽 노트의 연결된 노트 칸에
        self.assertEqual(target("다른 노트", note), "notes:4")
        self.assertEqual(target("노트", note), None)  # 자기 자신
        self.assertEqual(target("#7", note), None)  # 옮기지 않은 글
        person = by["tasks:6"]
        self.assertEqual(person["props"]["담당"], {"select": {"name": "나"}})
        self.assertEqual(person["props"]["완료"], {"checkbox": False})
        self.assertEqual(person["props"]["날짜"], {"date": {"start": "2026-12-24"}})
        self.assertNotIn("명료화", person["props"])
        self.assertEqual(person["rels"], {"프로젝트": ["projects:2"]})
        self.assertEqual(by["tasks:22"]["props"]["진행 상태"], {"select": {"name": "보류"}})
        self.assertEqual(by["tasks:10"]["props"]["명료화"], {"select": {"name": "일정"}})
        bot = by["tasks:5"]
        self.assertEqual({k: v for k, v in bot["props"].items() if k in ("담당", "명료화", "진행 상태", "결과", "완료")}, {
            "담당": {"select": {"name": "개발봇"}}, "명료화": {"select": {"name": "위임"}}, "진행 상태": {"select": {"name": "확인 필요"}},
            "결과": {"url": "https://g/pr/1"}, "완료": {"checkbox": False}})
        self.assertEqual(bot["rels"], {"프로젝트": ["projects:2"]})
        wait = by["tasks:18"]
        self.assertEqual(wait["props"]["진행 상태"], {"select": {"name": "보류"}})
        self.assertEqual(wait["props"]["담당"], {"select": {"name": "뮤즈"}})
        self.assertEqual(wait["rels"], {"프로젝트": ["projects:2"]})  # 같은 저장소의 다른 일에서 프로젝트를 찾는다
        doing = by["tasks:20"]
        self.assertEqual(doing["props"]["진행 상태"], {"select": {"name": "진행 중"}})
        self.assertEqual(doing["props"]["담당"], {"select": {"name": "클로드코드"}})
        self.assertNotIn("날짜", doing["props"])  # 봇 일은 날짜를 비운다
        odd = by["tasks:21"]
        self.assertEqual(odd["props"]["담당"], {"select": {"name": "나"}})
        self.assertEqual(odd["props"]["진행 상태"], {"select": {"name": "시작 안 함"}})
        for sp in specs:  # 쓰는 선택지는 노션에 이미 있는 것뿐
            for (db, col), allowed in [*nm.OPTIONS.items(), (("tasks", "담당"), {*nm.owners(self.sample()).values(), "나"})]:
                v = sp["props"].get(col) if sp["db"] == db else None
                if v:
                    self.assertIn((v.get("select") or v.get("status"))["name"], allowed, (sp["key"], col))
            if sp["db"] != "areas":  # 기존 칸(has)과 새 칸(add) 말고는 쓰지 않는다
                self.assertLessEqual(set(sp["props"]) | set(sp["rels"]), {"title", *nm.DBS[sp["db"]]["has"], *nm.DBS[sp["db"]]["add"]}, sp["key"])
        pages = {k: {"id": f"id-{k}"} for k in by}
        for sp in specs:  # 본문은 원래 내용만: 엔그램 흔적(번호·날짜·태그·속성·구분선)이 없다
            sent = nm.render(sp, pages, target)[1]
            self.assertNotIn("엔그램", nm.plain(sent), sp["key"])
            self.assertNotIn("divider", [b["type"] for b in sent], sp["key"])
            self.assertEqual(nm.plain(sent), nm.plain(nm.md_blocks("\n\n".join(sp["body"]), lambda r: target(r, sp) and "id")), sp["key"])  # 보낸 글 = 원래 본문
        box = nm.inbox(specs)
        self.assertEqual((box["노트 영역 빔"], box["노트 영역 빔, 프로젝트는 있음"]), (1, 0))
        self.assertEqual((box["할 일 안 끝남·명료화 빔"], box["할 일 안 끝남·명료화 빔, 날짜 있음"], box["할 일 안 끝남·명료화 빔, 프로젝트 있음"]), (2, 2, 1))

    def test_clients_repos_areas_and_status(self):
        d = data([
            item(1, "project", "회사", subkind="area"),
            item(2, "project", "거래처 운영", subkind="area"),
            item(3, "project", "쓰지 않는 영역", subkind="area"),
            item(4, "project", "가게", subkind="client", status="활성"),
            item(5, title="가게 노트", project_id=4),
            item(6, "project", "engram", subkind="repo", status="진행중"),
            item(7, "project", "빈 저장소", subkind="repo", status="진행중"),
            item(8, "task", "일", status="todo", project_id=6),
            item(9, "project", "상태 없는 일", subkind="project", status=None, project_id=1),
            item(10, "project", "계획", subkind="project", status="계획중", project_id=1),
            item(11, "project", "가게 행사", subkind="project", status="완료"),
        ], links=[[4, 2, "parent", None], [2, 1, "parent", None], [11, 4, "parent", None]])
        by = {sp["key"]: sp for sp in nm.plan(d, since="2026-06-24")[0]}
        self.assertEqual(sorted(k for k in by if not k.startswith("tasks")),
                         ["areas:1", "areas:2", "notes:5", "projects:10", "projects:11", "projects:6", "projects:9"])
        note = by["notes:5"]
        self.assertEqual(note["rels"], {"영역 · 자원": ["areas:2"]})  # 거래처의 영역(짝 표로 노션 영역에 간다)
        self.assertEqual(by["projects:11"]["rels"], {"영역 · 자원": ["areas:2"]})  # 거래처 아래 프로젝트도
        status = {k: by[k]["props"]["상태"]["status"]["name"] for k in ("projects:6", "projects:9", "projects:10", "projects:11")}
        self.assertEqual(status, {"projects:6": "중단", "projects:9": "진행 중", "projects:10": "시작 안 함", "projects:11": "완료"})

    def test_note_areas_and_skip_ids(self):
        d = data([
            item(1, "project", "회사", subkind="area"),
            item(2, "project", "일", subkind="project", project_id=1),
            item(3, title="프로젝트 노트", project_id=2, tags=["커피"]),
            item(4, title="태그 둘", tags=["커피", "카페", "커피콩"]),
            item(5, title="목록에만", tags=["모름"]),
            item(6, title="태그와 목록", tags=["카페"]),
            item(7, title="빈 목록"),
            item(8, title="아무 데도"),
            item(9, title="뺄 노트"),
            item(10, title="민감 노트", tags=["민감"]),
            item(11, title="1화 시작", type="원고 글", project_id=2, tags=["커피"]),
            item(12, title="프로젝트 없는 원고", type="원고 글"),
        ])
        d.update(note_areas={"커피": "요리", "카페": ["플레이스", "요리"]}, note_area_ids={"5": ["독서", "코딩"], "6": ["독서"], "7": []},
                 skip_ids=[9])
        by = {sp["key"]: sp for sp in nm.plan(d, since="2026-06-24")[0]}
        area = lambda k: by[k]["rels"].get("영역 · 자원")
        self.assertEqual(area("notes:3"), ["areas:1"])  # 프로젝트의 영역이 먼저
        self.assertEqual(area("notes:4"), ["areas:name=요리", "areas:name=플레이스"])  # 맞는 태그 모두, 한 번씩
        self.assertEqual(area("notes:5"), ["areas:name=독서", "areas:name=코딩"])  # 그다음 note-areas.json
        self.assertEqual(area("notes:6"), ["areas:name=플레이스", "areas:name=요리"])  # 태그가 맞으면 목록은 안 본다
        self.assertIsNone(area("notes:7"))  # 빈 목록과 어디에도 없는 노트는 비운다(수집함)
        self.assertIsNone(area("notes:8"))
        self.assertNotIn("notes:9", by)  # skip_ids
        self.assertIn("notes:10", by)  # 태그로는 빼지 않는다
        self.assertEqual(area("notes:11"), ["areas:name=글쓰기"])  # 원고 글은 프로젝트의 영역 대신 글쓰기만
        self.assertEqual(by["notes:11"]["rels"]["프로젝트"], ["projects:2"])  # 프로젝트 연결은 그대로
        self.assertEqual(title(by["notes:11"]), "1화 시작")
        self.assertEqual(area("notes:12"), ["areas:name=글쓰기"])

    def test_new_dbs_when_turned_on(self):
        d = self.sample()
        d["new_dbs"] = ["memories", "days"]
        by = {sp["key"]: sp for sp in nm.plan(d, since="2026-06-24")[0]}
        self.assertEqual([k for k in by if k.split(":")[0] in ("memories", "days")], ["memories:11", "memories:12", "days:2026-12-01"])
        mem = by["memories:11"]
        self.assertEqual(mem["props"]["종류"], {"select": {"name": "선호"}})
        self.assertEqual(words(mem["props"]["요약"]["rich_text"]), "줄 하나")
        self.assertEqual(by["memories:12"]["props"]["종류"], {"select": {"name": "공통규칙"}})
        day = by["days:2026-12-01"]
        self.assertEqual(title(day), "2026-12-01")
        self.assertEqual(words(day["props"]["아침"]["rich_text"]), "밥")
        self.assertEqual(day["props"]["걷기"], {"checkbox": True})
        self.assertNotIn("엔그램 번호", day["props"])

    def test_event_dates(self):
        self.assertEqual(nm.event_date(item(1, day="2026-12-01", end_day="2026-12-03"), "Asia/Seoul"),
                         {"start": "2026-12-01", "end": "2026-12-03"})
        self.assertEqual(nm.event_date(item(1, starts_at="09:00:00", ends_at="10:00:00"), "Asia/Seoul"),
                         {"start": "2026-12-01T09:00:00", "time_zone": "Asia/Seoul", "end": "2026-12-01T10:00:00"})


class Sync(unittest.TestCase):
    def setUp(self):
        self.d = data([item(1, title="앞", body="[[뒤]] 를 본다"), item(2, title="뒤", body="그냥 글")])
        self.m = {"dbs": dbs(), "pages": {}}
        self.api = Fake()

    def run_once(self, **kw):
        return nm.migrate(self.api, self.m, lambda: None, self.d, **kw)

    def test_mentions_wait_then_fill_and_rerun_is_quiet(self):
        done = self.run_once()
        self.assertEqual(done[("노트", "new")], 2)
        posts = [c for c in self.api.calls if c[0] == "POST" and c[1] == "/v1/pages"]
        self.assertNotIn("children", posts[0][2])  # 「뒤」가 아직 없어 본문을 미룬다
        self.assertEqual(sorted(posts[0][2]["properties"]), ["title"])  # 칸은 제목뿐(새 칸 없음)
        front, back = self.m["pages"]["notes:1"]["id"], self.m["pages"]["notes:2"]["id"]
        fill = [c for c in self.api.calls if c[1] == f"/v1/blocks/{front}/children"]
        self.assertEqual(fill[0][2]["children"][0]["paragraph"]["rich_text"][0]["mention"]["page"]["id"], back)
        before = len(self.api.calls)
        self.assertEqual(self.run_once()[("노트", "same")], 2)
        writes = [c for c in self.api.calls[before:] if c[0] != "GET" and not c[1].endswith("/query")]
        self.assertEqual(writes, [])  # 다시 돌려도 읽기만 하고 쓰지 않는다

    def test_changed_body_is_replaced(self):
        self.run_once()
        self.d["items"][1]["body"] = "고친 글"
        self.assertEqual(self.run_once()[("노트", "fixed")], 1)
        patch = [c for c in self.api.calls if c[0] == "PATCH" and c[1] == f"/v1/pages/{self.m['pages']['notes:2']['id']}"]
        self.assertEqual(patch[-1][2], {"erase_content": True})

    def test_only_ids(self):
        self.assertEqual(self.run_once(only={2})[("노트", "new")], 1)
        self.assertEqual(list(self.m["pages"]), ["notes:2"])
        self.run_once()
        for it in self.d["items"]:
            it["body"] += " 고침"
        before = len(self.api.calls)
        self.run_once(only={2})
        touched = {c[1].split("/")[3] for c in self.api.calls[before:] if c[0] == "PATCH"}
        self.assertEqual(touched, {self.m["pages"]["notes:2"]["id"]})  # 연결 단계도 고른 페이지만 고친다
        with self.assertRaises(SystemExit):  # 옮기지 않는 번호가 섞이면 아무것도 하지 않는다
            nm.migrate(Fake(), {"dbs": dbs(), "pages": {}}, lambda: None, self.d, only={1, 99})

    def test_limit_and_kind(self):
        self.assertEqual(self.run_once(kind="notes", limit=1)[("노트", "new")], 1)
        self.assertEqual(list(self.m["pages"]), ["notes:1"])

    def test_missing_or_broken_map_stops(self):
        with tempfile.TemporaryDirectory() as d:
            conf = os.path.join(d, "c.toml")
            open(conf, "w").write("")
            for cmd in ("migrate", "verify"):  # 짝 파일이 없으면 엔그램을 읽기도 전에 멈춘다(새로 넣지 않는다)
                with self.assertRaises(SystemExit) as e, mock.patch.object(nm, "read_db", side_effect=AssertionError("DB 를 읽었다")):
                    nm.main([cmd, "--config", conf, "--map", os.path.join(d, "없음.json")])
                self.assertIn("없음.json 이 없어요", str(e.exception))
            for bad in ("{", "[]", '{"dbs": {}}'):
                path = os.path.join(d, "m.json")
                open(path, "w").write(bad)
                with self.assertRaises(SystemExit):
                    nm.load_map(path)

    def test_matched_rows_are_only_linked(self):
        self.d = data([item(1, "project", "개인", subkind="area", body="엔그램 본문"),
                       item(2, "project", "회사 일", subkind="area"),
                       item(4, title="노트", project_id=1), item(5, title="회사 노트", project_id=2)])
        row = {"id": "theirs", "properties": {"이름": {"type": "title", "title": [{"plain_text": "업무"}]}}}
        self.api.answers = {("POST", "/v1/data_sources/ds-areas/query"): {"results": [row], "has_more": False}}
        done = nm.migrate(self.api, self.m, lambda: None, self.d, matches={"areas": {"개인": "업무", "회사 일": "업무"}})
        self.assertEqual(done[("영역 · 자원", "linked")], 2)  # 엔그램 둘이 노션 하나로
        self.assertEqual(self.m["pages"]["areas:1"], {"id": "theirs", "p": "", "b": "", "own": False})
        self.assertEqual(self.m["pages"]["areas:2"]["id"], "theirs")
        self.assertFalse([c for c in self.api.calls if "theirs" in c[1]])  # 이름·상태·본문·엔그램 번호 아무것도 안 쓴다
        made = {words(c[2]["properties"]["title"]["title"]): c[2]["properties"] for c in self.api.calls if c[1] == "/v1/pages"}
        self.assertEqual(made["노트"]["영역 · 자원"], {"relation": [{"id": "theirs"}]})
        self.assertEqual(made["회사 노트"]["영역 · 자원"], {"relation": [{"id": "theirs"}]})

    def test_never_links_to_own_rows_by_name(self):
        self.d = data([item(1, "project", "같은 이름", subkind="project")])
        self.m["pages"]["projects:9"] = {"id": "mine", "p": "", "b": ""}  # 이 도구가 전에 만든 행
        row = {"id": "mine", "properties": {"이름": {"type": "title", "title": [{"plain_text": "같은 이름"}]}}}
        self.api.answers = {("POST", "/v1/data_sources/ds-projects/query"): {"results": [row], "has_more": False}}
        self.assertEqual(self.run_once()[("프로젝트", "new")], 1)
        self.assertNotEqual(self.m["pages"]["projects:1"]["id"], "mine")

    def test_note_area_names_link_to_notion_rows(self):
        self.d = data([item(1, title="노트", tags=["커피"]), item(2, title="다른", tags=["책"])])
        self.d["note_areas"] = {"커피": "요리/음료", "책": "없는 영역"}
        row = {"id": "cook", "properties": {"이름": {"type": "title", "title": [{"plain_text": "요리/음료"}]}}}
        self.api.answers = {("POST", "/v1/data_sources/ds-areas/query"): {"results": [row], "has_more": False}}
        with self.assertRaises(SystemExit) as e:  # 노션에 없는 영역 이름이면 쓰기 전에 멈춘다
            self.run_once()
        self.assertIn("「없는 영역」", str(e.exception))
        self.assertFalse([c for c in self.api.calls if c[0] != "POST" or c[1] == "/v1/pages"])
        self.d["note_areas"]["책"] = "요리/음료"
        self.run_once()
        made = {words(c[2]["properties"]["title"]["title"]): c[2]["properties"] for c in self.api.calls if c[1] == "/v1/pages"}
        self.assertEqual(made["노트"]["영역 · 자원"], {"relation": [{"id": "cook"}]})
        self.assertEqual(self.m["pages"]["areas:name=요리/음료"]["own"], False)

    def test_missing_match_stops_before_writing(self):
        self.d = data([item(1, "project", "개인", subkind="area"), item(4, title="노트", project_id=1)])
        with self.assertRaises(SystemExit) as e:
            nm.migrate(self.api, self.m, lambda: None, self.d, matches={"areas": {"개인": "없는 이름"}})
        self.assertIn("「개인」 = 「없는 이름」", str(e.exception))
        self.assertEqual({c[0] for c in self.api.calls}, {"POST"})  # 조회만
        self.assertFalse([c for c in self.api.calls if c[1] == "/v1/pages"])
        with self.assertRaises(SystemExit) as e:  # 영역은 새로 만들지 않으니 짝 표가 없고 같은 이름도 없으면 멈춘다
            nm.migrate(Fake(), {"dbs": dbs(), "pages": {}}, lambda: None, self.d)
        self.assertIn("「개인」 = 「개인」", str(e.exception))

    def test_areas_never_made_even_without_reading(self):
        self.api.reads = False  # 토큰 없는 dry-run: 짝을 못 맞춰도 영역 행은 만들지 않는다
        done = nm.migrate(self.api, self.m, lambda: None, data([item(1, "project", "개인", subkind="area"), item(4, title="노트", project_id=1)]))
        self.assertEqual(done[("영역 · 자원", "no match")], 1)
        self.assertEqual([words(c[2]["properties"]["title"]["title"]) for c in self.api.calls if c[1] == "/v1/pages"], ["노트"])

    def test_plain_compares_text_only(self):
        sent = nm.md_blocks("# 가\n\n- [[x]] 나", lambda r: "id")
        got = json.loads(json.dumps(sent))
        for b in got:
            for t in b[b["type"]]["rich_text"]:
                if t["type"] == "text":
                    t["plain_text"] = t.pop("text")["content"]
        self.assertEqual(nm.plain(sent), nm.plain(got))
        self.assertEqual(nm.plain(sent), "가나")


def row(id, name, **dates):
    props = {"이름": {"type": "title", "title": [{"plain_text": name}]}}
    props.update({c: {"type": "date", "date": {"start": d}} for c, d in dates.items()})
    return {"id": id, "properties": props}


def para(t):
    return {"type": "paragraph", "paragraph": {"rich_text": [{"type": "text", "text": {"content": t}, "plain_text": t}]}}


class Existing(unittest.TestCase):
    def test_open_tasks_of_stopped_project_stay(self):
        d = data([item(1, "project", "engram", subkind="repo"), item(2, "project", "다른", subkind="repo"),
                  item(10, "task", "엔그램 사람 일", status="todo", project_id=1),
                  item(11, "task", "엔그램 봇 일", status="todo", assignee="claude-code", props={"repo": "o/engram"}),  # 저장소로 프로젝트를 안다
                  item(12, "task", "옛 일", status="done", project_id=1, props={"repo": "o/engram"}),
                  item(13, "task", "엔그램 끝난 사람 일", status="done", project_id=1, status_at="2026-12-20T00:00:00+09:00"),
                  item(14, "task", "다른 봇 일", status="todo", assignee="claude-code", project_id=2, props={"repo": "o/x"}),
                  item(15, "task", "막힌 엔그램 일", status="blocked", project_id=1)])
        got = {i for sp in nm.plan(d, "2026-06-01")[0] for i in sp["ids"]}
        self.assertEqual(got & {10, 11, 12, 13, 14, 15}, {13, 14})  # 열린 일(10·11·15)만 빠지고 끝난 사람 일·다른 프로젝트 일은 간다

    def setUp(self):
        self.d = data([item(20, title="같은 노트", body="# 같은 노트\n가나다라마바사아자차카타파하 첫 문단 내용입니다"),
                       item(21, title="본문 다른", body="완전히 다른 글 하나둘셋넷다섯여섯일곱여덟"),
                       item(22, title="이미 만든", body="x"),
                       item(23, title="새 노트", body="y"),
                       item(24, title="둘", body="똑같은 본문이 두 행에 있다 abcdefghij"),
                       item(25, title="짧음", body=""),
                       item(30, "task", "장보기", status="todo", day="2026-12-01"),
                       item(31, "task", "청소", status="todo", day="2026-12-02")])
        self.m = {"dbs": dbs(), "pages": {"notes:22": {"id": "made22", "p": "", "b": ""}, "notes:999": {"id": "made-new", "p": "", "b": ""}}}
        notes = [row("n1", " 같은 노트!"), row("n2", "본문 다른"), row("n3", "이미 만든"), row("made-new", "새 노트"),
                 row("n5", "둘"), row("n6", "둘"), row("n7", "짧음")]
        tasks = [row("t1", "장보기", 날짜="2026-02-05"), row("t2", "청소", 날짜="2026-12-02T09:00:00+09:00")]
        q = lambda rs: {"results": rs, "has_more": False}
        kids = {"n1": [para("내용"), para("가나다라마바사아자차카타파하 첫 문단 내용입니다. 더 있음")], "n2": [para("엉뚱한 내용 abcdefghijklmnopqrstu")],
                "n5": [para("똑같은 본문이 두 행에 있다 abcdefghij")], "n6": [para("똑같은 본문이 두 행에 있다 abcdefghij")], "n7": [], "t2": []}
        self.api = Fake({("POST", "/v1/data_sources/ds-notes/query"): q(notes), ("POST", "/v1/data_sources/ds-tasks/query"): q(tasks),
                         ("POST", "/v1/data_sources/ds-projects/query"): q([]),
                         **{("GET", f"/v1/blocks/{k}/children"): q(v) for k, v in kids.items()}})

    def test_same_title_and_start_is_linked_not_made(self):
        same, unclear, counts, twins = nm.existing(self.api, self.m, self.d, "2026-06-01")
        self.assertEqual(same, {"notes:20": "n1", "notes:25": "n7", "tasks:31": "t2"})  # 기호·공백 정리, 앞 머리 몇 글자, 둘 다 빈 본문, 시각 붙은 날짜
        self.assertEqual({u["id"]: u["why"] for u in unclear}, {21: "본문 다름", 24: "노션에 같은 행 여럿", 30: "날짜 다름"})
        self.assertEqual(counts["notes"], {"같음": 2, "애매": 2, "새로": 1})  # 23 은 노션 행이 이 도구가 만든 것이라 새로
        self.assertEqual(twins, [("notes:22", "이미 만든")])  # 이미 만든 페이지와 제목이 같은 기존 행은 알려만 준다
        self.assertFalse([c for c in self.api.calls if c[0] != "GET" and not c[1].split("?")[0].endswith("/query")])  # 읽기만
        self.assertFalse([c for c in self.api.calls if "n3" in c[1] or "made" in c[1]])  # 짝 기록의 행은 견주지도 않는다
        for k, page_id in same.items():
            self.m["pages"][k] = {"id": page_id, "p": "", "b": "", "own": False}
        self.api.calls.clear()
        nm.migrate(self.api, self.m, lambda: None, self.d)
        made = {words(c[2]["properties"]["title"]["title"]) for c in self.api.calls if c[1] == "/v1/pages"}
        self.assertEqual(made, {"본문 다른", "새 노트", "둘", "장보기"})  # 같은 것은 새로 만들지 않고, 애매는 아직 새로
        self.assertFalse([c for c in self.api.calls if c[0] != "GET" and any(i in c[1] for i in ("n1", "n7", "t2"))])  # 그 페이지는 안 고친다

    def test_finished_in_engram_is_finished_in_notion(self):
        d = data([item(1, "project", "끝난 일", status="완료", props={"status": "진행중"}),
                  item(2, "project", "속성만 완료", status="보관", props={"status": "완료"}),
                  item(3, "project", "하는 중", status="진행중"),
                  item(4, "task", "끝난 할 일", status="done", status_at="2026-12-20T00:00:00+09:00"),
                  item(5, "task", "안 끝난 할 일", status="todo")])
        got = {title(sp): sp["props"] for sp in nm.plan(d, "2026-06-01")[0]}
        self.assertEqual({k: v["상태"]["status"]["name"] for k, v in got.items() if "상태" in v},
                         {"끝난 일": "완료", "속성만 완료": "완료", "하는 중": "진행 중"})
        self.assertEqual({k: v["완료"]["checkbox"] for k, v in got.items() if "완료" in v}, {"끝난 할 일": True, "안 끝난 할 일": False})

    def test_unclear_tasks_are_skipped_unclear_notes_made(self):
        _, unclear, _, _ = nm.existing(self.api, self.m, self.d, "2026-06-01")
        self.d["unclear"] = unclear
        keys = {sp["key"] for sp in nm.plan(self.d, "2026-06-01")[0]}
        self.assertNotIn("tasks:30", keys)  # 애매 할 일은 건너뛴다
        self.assertTrue({"notes:21", "notes:24", "tasks:31"} <= keys)  # 애매 노트는 새로, 같은 할 일은 연결만
        again = nm.existing(self.api, self.m, self.d, "2026-06-01")[1]
        self.assertEqual(again, unclear)  # 다시 견줘도 애매 목록이 그대로다

    def test_two_engram_items_for_one_row_is_unclear(self):
        self.d["items"].append(item(26, title="같은 노트!", body="가나다라마바사아자차카타파하 첫 문단 내용입니다"))
        same, unclear, _, _ = nm.existing(self.api, self.m, self.d, "2026-06-01")
        self.assertNotIn("notes:20", same)
        self.assertEqual({u["id"]: u["why"] for u in unclear if u["why"].startswith("엔그램")}, {20: "엔그램 여럿이 노션 한 행에", 26: "엔그램 여럿이 노션 한 행에"})

    def test_same_start(self):
        self.assertTrue(nm.same_start("", ""))
        self.assertFalse(nm.same_start("글", ""))
        self.assertTrue(nm.same_start("짧은 글", "앞머리 짧은글 뒤"))
        self.assertFalse(nm.same_start("가" * 19 + "나", "가" * 19 + "다"))
        self.assertEqual(nm.norm_title("  ** 같은  노트!! "), "같은 노트")


class TplFake(Fake):
    """기본 템플릿을 뒤늦게 붙이는 노션 흉내. 템플릿을 입힌 뒤 GET 을 late 번 받을 때까지는 빈 페이지로 보인다."""
    TPL = {"notes": ({"type": "emoji", "emoji": "◻️"}, {"아래부터 시스템": "———주의———", "노트 상태": "일반 노트"}, []),
           "projects": ({"type": "icon", "icon": {"name": "folder", "color": "gray"}}, {"아래부터 시스템": "——— 주의 ———", "상태": "시작 안 함"},
                        [{"type": "heading_3", "heading_3": {"rich_text": [{"type": "text", "text": {"content": "노트"}}]}},
                         {"type": "unsupported", "unsupported": {}}])}

    def __init__(self, late=2):
        super().__init__()
        self.late, self.pages = late, {}

    @staticmethod
    def prop(name, v):
        if name == "상태" or name == "노트 상태":
            return {"type": "status", "status": {"name": v}}
        return {"type": "rich_text", "rich_text": [{"type": "text", "text": {"content": v}, "plain_text": v}]}

    def call(self, method, path, body=None):
        self.calls.append((method, path, body))
        self.n += 1
        part = path.split("?")[0].split("/")
        if path.endswith("/templates"):
            db = part[3][3:]
            return {"templates": [{"id": f"tpl-{db}", "name": "기본", "is_default": True}] if db in self.TPL else [], "has_more": False}
        if method == "GET" and part[2] == "pages" and part[3].startswith("tpl-"):
            icon, props, _ = self.TPL[part[3][4:]]
            return {"id": part[3], "icon": icon, "properties": {"이름": {"type": "title", "title": []}, **{n: self.prop(n, v) for n, v in props.items()}}}
        if method == "GET" and part[2] == "blocks" and part[3].startswith("tpl-"):
            return {"results": self.TPL[part[3][4:]][2], "has_more": False}
        if part[-1] == "query":
            ds = part[3]
            return {"results": [{"id": i, "properties": {}} for i, pg in self.pages.items() if pg["ds"] == ds], "has_more": False}
        if method == "POST" and path == "/v1/pages":
            i = f"p{self.n}"
            self.pages[i] = {"ds": body["parent"]["data_source_id"], "props": dict(body["properties"]), "blocks": [], "icon": None, "wait": None}
            assert "children" not in body
            if body.get("template") == {"type": "default"}:
                self.pages[i]["wait"] = self.late
            return {"id": i}
        pg = self.pages.get(part[3]) if len(part) > 3 else None
        if pg is None:
            return super().call(method, path, body)
        db = pg["ds"][3:]
        if method == "PATCH" and part[2] == "pages":
            if body.get("template"):
                assert body.get("erase_content") is True
                pg.update(blocks=[], icon=None, wait=self.late)
            pg["props"].update(body.get("properties", {}))
            return {"id": part[3]}
        if method == "GET" and part[2] == "pages":
            if pg["wait"] is not None:
                if pg["wait"] > 0:
                    pg["wait"] -= 1
                    return {"id": part[3], "icon": None, "properties": {}}
                icon, props, kids = self.TPL[db]  # 템플릿이 붙는다: 아이콘, 칸(우리 칸을 덮어쓴다), 본문 맨 앞
                pg.update(icon=icon, blocks=[json.loads(json.dumps(b)) for b in kids] + pg["blocks"], wait=None)
                pg["props"].update({n: self.prop(n, v) for n, v in props.items()})
            return {"id": part[3], "icon": pg["icon"], "properties": pg["props"]}
        if method == "GET" and part[2] == "blocks":
            return {"results": pg["blocks"], "has_more": False}
        if method == "PATCH" and part[2] == "blocks":
            assert pg["wait"] is None, "템플릿이 다 붙기 전에 본문을 붙였다"
            pg["blocks"] += json.loads(json.dumps(body["children"]))
            return {"results": []}
        raise AssertionError((method, path))


class Template(unittest.TestCase):
    def setUp(self):
        nm.TEMPLATE_GAP = 0
        self.d = data([item(1, "project", "일", subkind="project", status="진행중", props={"repo_url": "https://g/r"}, body="프로젝트 글"),
                       item(2, title="노트", body="# 노트\n본문 [[일]]", project_id=1)])
        self.m, self.api = {"dbs": dbs(), "pages": {}}, TplFake()

    def run_once(self):
        return nm.migrate(self.api, self.m, lambda: None, self.d)

    def test_new_pages_use_default_template_then_body(self):
        self.run_once()
        posts = [c[2] for c in self.api.calls if c[1] == "/v1/pages" and c[0] == "POST"]
        self.assertTrue(all(p["template"] == {"type": "default"} and "children" not in p for p in posts))
        proj, note = (self.api.pages[self.m["pages"][k]["id"]] for k in ("projects:1", "notes:2"))
        self.assertEqual(proj["icon"], {"type": "icon", "icon": {"name": "folder", "color": "gray"}})  # 아이콘
        self.assertEqual(nm.pval(proj["props"]["아래부터 시스템"]), "——— 주의 ———")  # 템플릿 칸
        self.assertEqual(nm.pval(proj["props"]["상태"]), "진행 중")  # 템플릿이 덮어쓴 우리 칸은 다시 쓴다
        self.assertEqual([b["type"] for b in proj["blocks"]], ["heading_3", "unsupported", "bookmark", "paragraph"])  # 템플릿 본문 → 저장소 → 옮긴 본문
        self.assertEqual(note["icon"], {"type": "emoji", "emoji": "◻️"})
        self.assertEqual(nm.pval(note["props"]["아래부터 시스템"]), "———주의———")
        self.assertEqual(nm.plain(note["blocks"]), "본문")  # 첫 줄 같은 제목은 빠지고 멘션만 남는다
        self.assertTrue(all(e["t"] == "ok" for e in self.m["pages"].values()))
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(nm.verify(self.api, self.m, self.d), 0)
        self.assertIn("본문 projects:1: 같음", out.getvalue())
        note["icon"] = None  # 아이콘이 빠지면 verify 가 잡는다
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(nm.verify(self.api, self.m, self.d), 1)

    def test_old_page_gets_template_without_new_page(self):
        self.api.pages["old"] = {"ds": "ds-notes", "props": {}, "blocks": [{"type": "divider", "divider": {}}], "icon": None, "wait": None}
        self.m["pages"]["notes:2"] = {"id": "old", "p": "x", "b": "x"}  # 템플릿 없이 만든 옛 페이지(t 없음)
        self.run_once()
        self.assertEqual(len([c for c in self.api.calls if c[1] == "/v1/pages" and c[0] == "POST"]), 1)  # 프로젝트만 새로
        old = self.api.pages["old"]
        self.assertEqual(old["icon"], {"type": "emoji", "emoji": "◻️"})
        self.assertEqual([b["type"] for b in old["blocks"]], ["paragraph"])  # 옛 본문(끝 구분선)은 지워지고 옮긴 본문만
        self.assertEqual(self.m["pages"]["notes:2"]["t"], "ok")

    def test_slow_template_stops_then_resumes_without_duplicate(self):
        self.api.late = 10 ** 9
        nm.TEMPLATE_WAIT, wait = 0, nm.TEMPLATE_WAIT
        try:
            with self.assertRaises(SystemExit) as e:
                self.run_once()
        finally:
            nm.TEMPLATE_WAIT = wait
        self.assertIn("템플릿이 다 붙지 않았어요", str(e.exception))
        self.assertEqual({e["t"] for e in self.m["pages"].values()}, {"wait"})
        made = len(self.api.pages)
        for pg in self.api.pages.values():
            pg["wait"] = 0  # 이제 붙었다
        self.run_once()
        self.assertEqual(len(self.api.pages), made)  # 다시 만들지 않고
        self.assertFalse([c for c in self.api.calls if c[2] and c[2].get("template") and c[0] == "PATCH"])  # 다시 입히지도 않는다
        self.assertEqual({e["t"] for e in self.m["pages"].values()}, {"ok"})


def have(**cols):
    """노션 data source 답의 칸들. 값은 종류 이름, 또는 (종류, 연결 대상 ds), 또는 (종류, 선택지 목록)."""
    out = {}
    for name, v in cols.items():
        t, extra = (v, None) if isinstance(v, str) else v
        out[name] = {"type": t, t: {"data_source_id": extra} if t == "relation" else {"options": [{"name": o} for o in extra or []]}}
    return out


EXISTING = {
    "areas": have(이름="title", 상태=("status", ["영역", "자원"])),
    "projects": have(이름="title", **{"영역 · 자원": ("relation", "ds-areas")}, 상태=("status", ["시작 안 함", "진행 중", "완료", "중단"]),
                     시작일="date", 종료일="date"),
    "notes": have(이름="title", **{"영역 · 자원": ("relation", "ds-areas"), "연결된 노트": ("relation", "ds-notes")}, 프로젝트=("relation", "ds-projects")),
    "tasks": have(이름="title", 프로젝트=("relation", "ds-projects"), 완료="checkbox", 명료화=("select", ["일정", "다음행동", "위임"]),
                  날짜="date", 담당=("select", ["나", "클로드코드", "코덱스", "커서", "안티그래비티", "그록빌드", "뮤즈", "AI Agent"]),
                  **{"진행 상태": ("select", ["시작 안 함", "진행 중", "확인 필요", "보류"])}, 결과="url"),
}


class Schema(unittest.TestCase):
    def answers(self, existing):
        a = {("GET", f"/v1/databases/{db}"): {"data_sources": [{"id": f"ds-{db}"}]} for db in existing}
        a.update({("GET", f"/v1/data_sources/ds-{db}"): {"properties": props} for db, props in existing.items()})
        return a

    def test_schema_changes_nothing_in_existing_dbs(self):
        api, m = Fake(self.answers(EXISTING)), {"dbs": {}, "pages": {}}
        nm.schema(api, m, lambda: None, {"types": {}}, None, {db: db for db in EXISTING})
        self.assertEqual({c[0] for c in api.calls}, {"GET"})  # 칸도 행도 DB 도 바꾸지 않고 읽기만(뿌리 없이도 된다)
        self.assertEqual(sorted(m["dbs"]), sorted(EXISTING))  # 짝 파일에 기존 DB 만 적는다
        self.assertFalse(any(nm.DBS[db]["add"] for db in EXISTING))
        self.assertEqual(sorted(m["dbs"]), sorted(EXISTING))

    def test_check_only_reads(self):
        api = Fake(self.answers(EXISTING))
        with contextlib.redirect_stdout(io.StringIO()) as out:
            nm.schema(api, {"dbs": {}, "pages": {}}, lambda: None, {"types": {}, "new_dbs": ["days"]}, "root",
                      {db: db for db in EXISTING}, check=True)
        self.assertEqual({c[0] for c in api.calls}, {"GET"})
        self.assertIn("「할 일」 맞음. 더할 칸: 없음", out.getvalue())
        self.assertIn("만들 DB 「하루 기록」", out.getvalue())

    def test_new_dbs_when_turned_on(self):
        api, m = Fake(self.answers(EXISTING)), {"dbs": {}, "pages": {}}
        nm.schema(api, m, lambda: None, {"types": {}, "new_dbs": ["memories", "days"]}, "root", {db: db for db in EXISTING})
        made = [c for c in api.calls if c[1] == "/v1/databases"]
        self.assertEqual([words(c[2]["title"]) for c in made], ["봇 규칙 · 기억", "하루 기록"])
        self.assertTrue(all(c[2]["parent"] == {"type": "page_id", "page_id": "root"} for c in made))

    def test_stops_without_touching_when_existing_differs(self):
        broken = {**EXISTING, "tasks": have(이름="title", 프로젝트=("relation", "ds-other"), 완료="rich_text", 명료화=("select", ["다음행동"]),
                                            날짜="date")}
        api = Fake(self.answers(broken))
        with self.assertRaises(SystemExit) as e:
            nm.schema(api, {"dbs": {}, "pages": {}}, lambda: None, {"types": {}}, "root", {db: db for db in broken})
        msg = str(e.exception)
        for part in ("「프로젝트」", "「완료」: checkbox 이어야 하는데 rich_text", "선택지 「일정」", "선택지 「위임」", "「담당」: select 이어야 하는데 없음"):
            self.assertIn(part, msg)
        self.assertFalse([c for c in api.calls if c[0] == "PATCH" and c[1] == "/v1/data_sources/ds-tasks"])

    def test_needs_existing_db_ids(self):
        with self.assertRaises(SystemExit) as e:
            nm.schema(Fake(), {"dbs": {}, "pages": {}}, lambda: None, {"types": {}}, "root", {})
        self.assertIn("영역 · 자원", str(e.exception))

    def test_map_roundtrip(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "state", "map.json")
            self.assertEqual(nm.load_map(path), {"dbs": {}, "pages": {}})
            nm.save_map(path, {"dbs": {}, "pages": {"notes:1": {"id": "x", "p": "", "b": ""}}})
            self.assertEqual(nm.load_map(path)["pages"]["notes:1"]["id"], "x")
            self.assertEqual(os.stat(path).st_mode & 0o777, 0o600)


if __name__ == "__main__":
    unittest.main()
