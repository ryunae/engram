# DESIGN_SPEC

엔그램 새 화면(`crates/engram-web`)의 디자인 기준이다. 옛 화면(`engram-statuspage`)에는 적용하지 않는다.
값은 `crates/engram-web/assets/tokens.css` 가 정본이고, 이 문서는 그 값이 왜 그런지와 어디서 왔는지를 적는다.
고칠 때는 토큰과 이 문서를 같은 PR에서 바꾼다.

- 확인한 날: 2026-12-29. 모든 규칙 끝의 `[...]` 는 맨 아래 「출처」의 문서다. 출처가 「프로젝트」인 것은 이 저장소 주인이 정한 것이다.
- 기준 순서: 1) 프로젝트가 정한 것 2) Apple Human Interface Guidelines 3) 나머지 다섯(Fluent 2, Material 3, Atlassian, IBM Carbon, Ant Design).
  Apple HIG 에 웹 숫자가 없는 곳(간격 눈금, 모서리 값, 화면 구간)만 다섯에서 가져온다. 다섯이 서로 다르면 가장 많이 겹치는 값을 고른다.
- 겹친 규칙과 고른 값은 12장에 모았다.

## 0. 화면마다 끝내기 전 점검

1. 간격은 `--sp-*` 토큰만 썼다(2장). 시험 `css_spacing_uses_one_scale` 이 막는다.
2. 글자는 `--fs-*` 다섯 크기, 굵기는 `--w-*` 셋만 썼다. 13px 아래 글자가 없다(3장).
3. 모서리는 `50%` 나 `var(--r-*)` 만 썼다(4장).
4. 누르는 것은 모두 44x44 이상이다. 붙은 누름 칸 사이는 8 이상이다(5장).
5. 한 묶음에 주 단추는 하나다. 단추 글은 동사다. 지우기는 주 단추가 아니다(5장).
6. 글자 대비는 4.5:1 이상이다. 입력 칸 같은 컨트롤 테두리는 `--edge` 로 3:1 이상이고 시험 `css_control_edge_contrast` 가 막는다. 색만으로 알리지 않는다(6장).
7. 360, 768, 1180, 1440, 1920 에서 가로 스크롤과 겹침이 없다(7장).
8. 목록 줄은 줄 전체를 누른다. 고른 줄은 `--sur` 바탕으로만 표시한다(8장).
9. 프로젝트 UI 규칙 10개(1장)를 다시 본다.

## 1. 프로젝트가 정한 것 (바꾸지 않는다)

| 무엇 | 값 | 출처 |
|---|---|---|
| 화면 구간 | 폰 0~767, 패드 768~1199, 데스크톱 1200 이상. CSS 는 모바일 우선 `min-width: 768px`, `min-width: 1200px` 만 | 프로젝트 |
| 확인 폭 | 360(폰 하한), 768, 1180(아이패드 가로), 1440, 1920(맥 2배 배율 모니터) | 프로젝트 |
| 누름 칸 | 44px 이상 | 프로젝트, [Apple 접근성] [Apple 단추] |
| 바탕과 글꼴 | 흰 바탕(어두운 모드는 무채색), 고딕(Pretendard). 바탕, 글꼴, 강조색을 통째로 바꾸는 안은 내지 않는다 | 프로젝트 |
| 강조색 | 호박색 `--acc` 하나. 지금 선과 그 시각, 기다림 수에만 쓴다. 주 단추는 강조색이 아니라 글자색 채움 | 프로젝트 |
| 부품 | 새 모양은 한 화면 전용 CSS 가 아니라 공용 부품(`parts.css` 공용 클래스 + `parts.rs` 공용 함수)으로 만든다. 같은 종류 입력 칸은 화면이 달라도 같은 폭과 높이 | 프로젝트 |
| 모서리 | `50%` 나 `var(--r-*)` 만 | 프로젝트 |
| 화면 글자 | 키보드에 있는 글자만. 칸 구분은 ` \| `. 가운뎃점, 낫표, 말줄임 한 글자, 화살표 글자를 쓰지 않는다. 단추 글에 기호를 쓰지 않고 선 아이콘(`icons.svg`)을 쓴다 | 프로젝트 |
| 기술 | Node, npm, JS 프레임워크를 쓰지 않는다. 빌드 없는 손 JS 만. CSS data URI 금지 | 프로젝트 |

UI 규칙 10개(프로젝트):

1. 목록이나 카드 왼쪽에 굵은 색 테두리를 넣지 않는다. 색 구분이 필요하면 이름 옆 작은 점.
2. 제목, 입력 칸, 단추 아래의 뻔한 설명 글은 지운다.
3. 모달 위에 모달을 띄우지 않는다. 같은 모달 안의 칸이나 드롭다운으로 받는다. [Apple 모달]도 같다.
4. 제목과 단추는 하는 일을 그대로 쓴다("파일 올리기"). [Apple 글쓰기]도 같다.
5. 다 만든 뒤 덜어 낸다(인사말 부제, 꼭 필요하지 않은 지표 카드, 줄마다 붙은 설명 줄).
6. 배지는 예외 상태에만(지연, 막힘). 정상, 완료에는 달지 않는다.
7. 불러올 때 화면이 밀리지 않게 그림 자리를 같은 비율과 높이로 잡아 둔다.
8. 목록은 줄 전체를 누른다. 오른쪽 "보기" 단추 대신 화살표만 두고, 올리면 줄 전체가 밝아진다. [Apple 목록]의 펼침 화살표 = 이동과 같다.
9. 배치는 잘 만든 실제 앱의 관례를 따른다.
10. 로딩 스켈레톤은 실제 화면 구조와 똑같이(아바타와 글줄 모양). [Carbon 불러오기]도 스켈레톤을 담는 칸과 자료에만 쓴다.

## 2. 간격: 눈금 하나 (IBM Carbon spacing scale)

| 토큰 | 값 | Carbon | 주로 쓰는 곳 |
|---|---|---|---|
| `--sp-05` | 2px | `$spacing-01` | 글줄과 그 아래 작은 글 사이, 옆 메뉴 칸 사이 |
| `--sp-1` | 4px | `$spacing-02` | 작은 컨트롤(단추, 탭, 링크, 칩) 안 아이콘과 글 |
| `--sp-2` | 8px | `$spacing-03` | 기본 단위. 단추 사이, 칩 사이, 줄과 안내 글의 아이콘과 글 |
| `--sp-3` | 12px | `$spacing-04` | 단추 안 좌우, 1200 이상 칸 안 좌우 |
| `--sp-4` | 16px | `$spacing-05` | 폰과 패드 화면 가장자리, 구역 사이 |
| `--sp-5` | 24px | `$spacing-06` | 큰 묶음 사이 |
| `--sp-6` | 32px | `$spacing-07` | 배치 여백 |
| `--sp-7` | 40px | `$spacing-08` | 배치 여백 |
| `--sp-8` | 48px | `$spacing-09` | 빈 칸 안내의 위아래 |

- 이름은 차례다. `--sp-5` 는 20 이 아니라 24 다. 기존 `--sp-1`~`--sp-4` 는 값을 바꾸지 않았다.
- `padding`, `margin`, `gap` 에는 위 토큰만 적는다. px 를 바로 적으면 시험 `css_spacing_uses_one_scale`(`src/assets.rs`)이 실패한다.
  예외는 둘뿐이다: calc 안의 선 굵기 `1px`, 그리고 `--touch-pad`(아래).
- `--ico: 22px` 는 줄 앞 아이콘 칸의 크기이고, `--touch-pad = (44 - 22) / 2 = 11px` 는 그 칸이나 22 높이 글줄을 44 누름 칸으로 넓히는 여백이다(`padding: var(--touch-pad)` 와 `margin: calc(-1 * var(--touch-pad))` 를 짝으로 쓴다). 눈금 밖의 유일한 값이다.
- 다른 것에 맞추는 들여쓰기(아이콘 칸 + 사이, 원고 차례 단계)는 토큰의 calc 로 적는다. 글 안 목록 기호 자리는 글자 크기를 따라가야 하니 em 으로 적는다.
- 눈금 밖 값을 옮길 때는 가까운 쪽으로, 가운데면 큰 쪽으로 옮긴다. 큰 쪽으로 옮겨 한 줄에 들던 것이 넘치면 작은 쪽으로 옮긴다.
- 쓰는 곳 [Atlassian 간격] [Ant 가까움]: 0~8 은 부품 안, 12~24 는 부품 사이, 32 이상은 배치. 가까운 것은 붙이고(8), 다른 묶음은 벌린다(16, 24).

왜 Carbon 눈금인가:

- Apple HIG 는 웹 간격 숫자를 주지 않는다. 대신 컨트롤 둘레 여백을 테두리 있는 것은 약 12pt, 없는 것은 약 24pt 로 권한다 [Apple 접근성]. 둘 다 이 눈금에 있다.
- Carbon 은 "2, 4, 8 의 배수"만 쓴다 [Carbon 간격]. Fluent 2 와 Atlassian 은 6, 10, 20 같은 사이 값을 더 두는데, Fluent 는 2, 6, 10 이 자기 아이콘 여백을 맞추려고 있다고 적는다 [Fluent 배치]. 엔그램은 그 아이콘을 쓰지 않으니 사이 값이 필요 없다.
- Ant 의 세 간격 8, 16, 24 [Ant 가까움], Material 3 의 누름 칸 사이 8dp [M3 구조], Atlassian 의 폰 가장자리 16 [Atlassian 그리드] 가 모두 이 눈금 안에 있다.
- 기존 토큰 `--sp-1`~`--sp-4`(4, 8, 12, 16)가 그대로 이 눈금의 한 부분이라 이름을 바꿀 곳이 없다.
- 대가: 원래 6px 이던 단추 사이, 칩 사이, 안내 글 아이콘 사이는 8 로, 단추와 탭 안 아이콘과 글 사이는 4 로 옮겨 여러 화면이 2px 씩 바뀌었다. 단추 안을 8 로 넓히면 1200 에서 기다림 카드의 단추 셋이 두 줄이 되어 4 로 내렸다(위 옮김 규칙). 같은 까닭으로 768 위 막대에 모듈 탭이 많을 때 탭 안 좌우는 4, 폰 주 보기 일정 칸은 좌우 0 위아래 2 다(전 6, 1). 어디가 바뀌었는지는 PR 앞뒤 그림에 있다.

## 3. 글자

| 토큰 | 값 | 쓰는 곳 |
|---|---|---|
| `--fs` | 16px (768 부터 15px) | 본문, 줄 제목 |
| `--fs-btn` | 14px | 단추, 칩, 표 |
| `--fs-sub` | 13px | 시각, 작은 이름, 묶음 이름, 옆 메뉴 이름. 이 아래로는 쓰지 않는다 |
| `--fs-h2` | 18px | 화면과 구역 제목, 로고 |
| `--fs-now` | 30px | 지금 시각 하나 |

- 크기는 다섯 개다. Ant 는 한 체계 안 글자 크기를 3~5개로 줄이라고 한다 [Ant 글꼴].
- 가장 작은 글은 13px 다(프로젝트). Apple 의 최소(iOS 11pt, macOS 10pt) [Apple 접근성] [Apple 글꼴] 보다 크게 잡았다. 글꼴이 한글이라 같은 px 에서 획이 더 빽빽하다.
- 본문 16/15 는 Apple 본문(iOS 17pt, macOS 13pt) [Apple 글꼴] 사이이고, Carbon 의 두 기준(14 제품, 16 표현) [Carbon 글자] 안에 있다. Ant, Fluent, Atlassian 의 14 [Ant 글꼴] [Fluent 글자] [Atlassian 글자] 보다 크다. 폰에서 읽는 글이 많아서다.
- 굵기는 셋: `--w-reg` 400, `--w-mid` 600, `--w-strong` 700. 글꼴 파일이 400, 600, 700 뿐이라 500 은 600 으로 그려진다. Apple 은 가는 굵기를 피하라고 한다 [Apple 글꼴]. CSS 에 숫자 굵기를 바로 적지 않는다(시험 `css_radius_weight_and_type_use_tokens`).
  - 굵게(700): 화면과 구역 제목, 지금 시각, 묻는 질문, 주 단추.
  - 중간(600): 줄 제목, 단추, 켜진 탭, 묶음 이름(13px 회색 작은 머리. `.sec h3`, `.dl`, `.chg h2` 가 같은 모양이다).
  - 보통(400): 나머지. 칸 이름(`dt`)도 보통이다.
- 줄 높이: 본문 1.55, 제목 1.2~1.35. Material 3 은 제목 약 1.2, 본문 약 1.5 [M3 글자 쓰기], Apple 은 긴 글에 넉넉한 줄 높이를 권한다 [Apple 글꼴].
- 수는 고정 폭 숫자(`font-variant-numeric: tabular-nums`)로 쓴다 [Ant 글꼴] [M3 글자 쓰기]. 표의 수는 오른쪽 맞춤 [Ant 맞춤].
- 남은 어긋남(첫 화면 밖, 시험의 알고 남긴 목록): 별자리 지도 글(`.map`, SVG 안 단위라 화면 px 가 아니다), 별 머리 제목 24px(`.shd h1`), 폰 주 보기 일정 칸 11px(`.slot`), 연결 번호 2.5rem(`.seat .code-big`). 각 화면을 고칠 때 토큰으로 옮긴다.

## 4. 모서리

| 토큰 | 값 | 쓰는 곳 |
|---|---|---|
| `--r-xs` | 4px | 글 안 코드, 일정 띠 같은 작은 것 |
| `--r-s` | 8px | 단추, 입력 칸, 줄, 탭 |
| `--r-m` | 12px | 카드, 묻는 카드, 아래 입력 칸 |
| `--r-pill` | 999px | 알약, 상태 배지, 짧은 막대 |
| `50%` | | 동그라미(끝내기 단추, 날짜 동그라미) |

- 4, 8, 12 는 Fluent(4 기본, 8, 12) [Fluent 모양], Material 3(4, 8, 12, 16...) [M3 모서리], Atlassian(4, 8, 12, 쓰임별: 단추 6, 카드 8, 큰 칸과 모달 12) [Atlassian 모서리] 이 모두 가진 값이다. 전의 10px, 5px 는 여섯 체계 어디에도 없어 8, 4 로 옮겼다.
- 화면 가장자리에 붙은 칸은 모서리를 둥글리지 않는다 [Fluent 모양] (1200 이상 아래 입력 칸).

## 5. 누름 칸과 단추

- 누름 칸은 44x44 이상 [Apple 단추] [Apple 접근성]. Material 3 와 Fluent(Android)는 48 을 권하지만 [M3 구조] [Fluent 배치], Material 3 도 "iOS 는 44" 와 포인터 44 를 적는다. 44 로 둔다.
- 붙은 누름 칸 사이는 8 이상 [M3 구조]. Apple 은 테두리 있는 컨트롤 둘레 약 12pt 를 권하는데 [Apple 접근성], 엔그램 단추는 보이는 테두리가 곧 44 누름 칸이라 8 로 둔다.
  예외: 폰 「나를 기다리는 것」 카드의 단추 셋은 360 에서 한 줄에 들도록 사이 4 다(프로젝트, 12/29 승인 화면).
- 작은 아이콘이나 22 높이 글줄은 보이는 크기를 두고 누름 칸만 `--touch-pad` 로 넓힌다(2장).
- 한 묶음에 주 단추는 하나 [Ant 단추]. Apple 은 한 화면에 눈에 띄는 단추를 한두 개로 둔다 [Apple 단추].
- 고르는 것은 크기가 아니라 모양으로 가른다 [Apple 단추]. 주 단추는 글자색 채움, 나머지는 테두리 단추.
- 지우기와 그만두기는 주 단추로 두지 않고 줄 끝에 둔다 [Apple 단추]. 받아들이기, 거절하기처럼 맞선 둘은 같은 모양이 기본인데 [Ant 대비], 엔그램은 묻는 카드의 안전한 쪽(받아들이기)만 주 단추로 둔다(프로젝트).
- 단추 글은 동사로, 하는 일을 그대로 [Apple 글쓰기] [UI 규칙 4]. 단추 안 진행 표시는 단추 안에 [Apple 단추].

## 6. 색과 대비

- 색은 쓰임 이름(`--bg`, `--sur`, `--inp`, `--line`, `--edge`, `--ink`, `--sub`, `--acc`, `--warn`)으로만 쓰고 이름과 다른 데 쓰지 않는다 [Apple 색]. 값은 `tokens.css` 의 `light-dark()` 하나에서 밝은 모드와 어두운 모드가 같이 바뀐다.
- 글자 대비는 WCAG AA 4.5:1 이상, 큰 글(18pt 이상이나 굵게)은 3:1 이상 [Apple 접근성] [Fluent 접근성] [Atlassian 색]. Ant 의 AAA 7:1 권고 [Ant 글꼴] 는 전체 기준으로 두지 않는다.
- 색만으로 알리지 않는다 [Apple 접근성] [Atlassian 색]. 경고는 경고 아이콘과 글을 함께 쓴다.
- 어두운 모드는 무채색 바탕 세 단(바탕, 올린 칸, 선). 높은 칸일수록 밝다 [Apple 어두운 모드] [Atlassian 높이].
- 잰 값(2026-12-29, WCAG 공식으로 계산):

| 앞 색 / 뒤 색 | 밝은 모드 | 어두운 모드 |
|---|---|---|
| `--ink` / `--bg` | 18.42 | 17.18 |
| `--sub` / `--bg` | 6.74 | 7.43 |
| `--sub` / `--sur` | 6.13 | 6.76 |
| `--acc` / `--bg` | 5.96 | 8.99 |
| `--warn` / `--bg` | 5.62 | 7.47 |
| `--onacc` / `--acc` (기다림 알약) | 5.96 | 8.90 |
| `--edge` / `--bg` (컨트롤 테두리) | 3.62 | 3.78 |
| `--edge` / `--sur` | 3.29 | 3.44 |
| `--edge` / `--inp` (칸 안) | 3.62 | 3.33 |
| `--line` / `--bg` (구분선, 기준 밖) | 1.29 | 1.34 |

- 모든 글자는 AA 를 넘는다.
- 선은 둘로 가른다.
  - `--line` 구분선: 줄 사이, 칸 사이, 표, 카드 둘레, 달력 칸. 옅게 둔다. 알아보는 데 꼭 있어야 하는 선이 아니라 3:1 기준 밖이다 [WCAG 비텍스트 대비] [M3 색 역할].
  - `--edge` 컨트롤 테두리: 입력 칸, 고르기 칸, 글 칸, 요일 고르기. 테두리가 있어야 칸인 줄 아는 것이라 바탕, 올린 칸, 칸 안 모두와 3:1 이상으로 둔다 [WCAG 비텍스트 대비] [Fluent 접근성] [Carbon 색 토큰]. 밝은 모드 `#86868d`, 어두운 모드 `#707070`.
- 글이나 아이콘이 있는 단추와 칩은 그것으로 알아보니 테두리에 3:1 이 필요 없다 [WCAG 비텍스트 대비]. 그래서 테두리 단추와 칩은 `--line` 그대로다. 체크 칸과 켜고 끄기의 테두리는 원래 `--sub`(6.74:1)다. 초점 테두리는 `--ink` 2.5px 다.
- 여섯 체계 모두 컨트롤 테두리와 구분선을 다른 이름으로 둔다. Apple 은 구분선 색(separator)을 따로 두고 쓰임 밖에 쓰지 말라 한다 [Apple 색]. Material 3 은 입력 칸 테두리에 outline, 구분선에 outline variant [M3 색 역할]. Carbon 은 입력 칸에 border-strong(3:1), 나머지에 border-subtle [Carbon 색 토큰]. Atlassian 은 폼 요소 테두리와 3:1 이 필요 없는 장식 테두리를 가른다 [Atlassian 토큰]. Ant 는 colorBorder 와 colorSplit 을 가르지만 [Ant 테마 토큰] colorBorder(`#d9d9d9`)가 1.41:1 이라 값은 따르지 않는다.
- 구분선까지 같은 색으로 진하게 하는 안도 그림으로 견줬다(2026-12-29). 줄, 표, 카드, 달력 칸 선의 대비가 1.29 에서 3.62 로 올라 화면 전체 인상이 바뀌고, 기준이 요구하지 않는 선이라 하지 않는다.

## 7. 배치

| 체계 | 구간 경계 |
|---|---|
| 엔그램 (프로젝트) | 768, 1200 |
| Apple | 기기 크기와 크기 등급으로 나눈다. 웹 숫자 없음 [Apple 배치] |
| Material 3 | 600, 840, 1200, 1600 [M3 구간] |
| Fluent 2 | 480, 640, 1024, 1366, 1920 [Fluent 배치] |
| Atlassian | 480, 768, 1024, 1440, 1768 [Atlassian 그리드] |
| Carbon | 672, 1056, 1312, 1584 [Carbon 그리드] |
| Ant | 1440 화판, 24 칸 [Ant 배치] |

- 여섯이 모두 달라 프로젝트의 768, 1200 을 그대로 둔다. 768 은 Atlassian, 1200 은 Material 3 의 large 시작과 같다.
- 차림: 폰은 아래 탭, 패드는 위 막대, 1200 이상은 왼쪽 옆 메뉴(76px)다. Material 3 도 좁은 화면의 아래 탭을 넓은 화면에서 옆 메뉴로 바꾼다 [M3 배치 바꾸기]. Apple 은 옆 메뉴 단계를 둘까지로 두고, macOS 에서 중요한 것을 옆 메뉴 맨 아래에 두지 말라고 한다 [Apple 옆 메뉴]. 엔그램 옆 메뉴 맨 아래는 「연결」과 「옛 화면」으로, 날마다 쓰는 것이 아니다.
- 읽는 폭: 한 칸 화면 본문은 `--page-w` 760px 까지. Atlassian 은 읽는 쪽을 864px 로 좁힌다 [Atlassian 그리드].
- 가장자리 여백: 폰과 패드 16, 1200 이상 칸 안 12. Atlassian 은 1024 부터 32 를 두는데 [Atlassian 그리드], 엔그램 1200 이상은 세 칸이 나란히 서서 칸마다 12 를 둔다.
- 맞춤: 같은 칸 안의 제목과 글은 한 시작선에 맞춘다 [Ant 맞춤] [Apple 배치]. 아래 입력 칸의 테두리도 칸 안 글줄의 시작선에 맞춘다.
- 중요한 것을 위와 앞에, 같은 것끼리 묶고, 여백과 선으로 가른다 [Apple 배치] [Atlassian 간격].

## 8. 목록과 고른 것

- 줄 전체를 누른다. 이동하는 줄은 오른쪽에 화살표만 둔다 [UI 규칙 8] [Apple 목록].
- 고른 줄과 고른 카드는 `--sur` 바탕 하나로만 표시하고 계속 보인다 [Apple 목록] [Apple 옆 메뉴]. 두꺼운 테두리나 왼쪽 색 선을 쓰지 않는다 [UI 규칙 1].
- 줄 높이는 44 이상. Carbon 표 줄은 24~64 다섯 단계인데 [Carbon 표], 엔그램은 누름 칸 때문에 44 아래를 쓰지 않는다.
- 줄 글은 짧게 [Apple 목록]. 줄마다 붙은 설명 줄은 덜어 낸다 [UI 규칙 5].

## 9. 움직임

- 토큰(`tokens.css`): `--t-fast` 120ms, `--t-move` 240ms, `--t-large` 300ms, `--t-linger` 400ms, `--ease`, `--ease-exit`, `--ease-pop`, 움직이는 거리 `--shift` 12px.
- Material 3 의 짧은 때(50~200ms)와 중간 때(250~400ms) [M3 움직임], Carbon 의 110~400ms [Carbon 움직임] 안에 있다. 그대로 둔다.
- 뜻이 있을 때만, 짧고 정확하게, 자주 하는 일에는 움직임을 줄인다 [Apple 움직임].
- `prefers-reduced-motion: reduce` 에서는 모두 끈다 [Apple 움직임].

## 10. 글(화면 문구)

- 단추는 동사("보내기"), "우리"를 쓰지 않는다, 오류는 문제 옆에, 빈 화면은 다음에 할 일을 준다 [Apple 글쓰기].
- 쉬운 말, 능동, 짧게 [Fluent 글]. 빈 화면 = 짧은 제목 + 까닭과 다음 할 일 + 하라는 말 단추 [Atlassian 빈 화면].
- 입력 칸은 이름과 안내 글을 가르고, 같은 종류 칸은 같은 폭 [Apple 입력 칸].
- UI 규칙 2, 4, 5 와 키보드 글자 규칙(1장)이 먼저다.

## 11. 불러오기와 모달

- 가능한 빨리 무언가를 보인다 [Apple 불러오기]. 스켈레톤은 실제 구조 그대로, 담는 칸과 자료에만 [UI 규칙 10] [Carbon 불러오기]. 메뉴, 알림, 모달에는 쓰지 않는다 [Carbon 불러오기].
- 그림 자리는 미리 잡는다 [UI 규칙 7].
- 모달 위에 모달을 띄우지 않는다 [UI 규칙 3] [Apple 모달].

## 12. 겹친 규칙과 고른 값

| 주제 | 서로 다른 값 | 고른 값과 까닭 |
|---|---|---|
| 간격 눈금 | Fluent 2~56(4 바탕, 6과 10 포함), Atlassian 0~80(8 바탕, 6과 20 포함), Carbon 2~160(2, 4, 8 배수), Ant 8+8n, Apple 숫자 없음 | Carbon. 사이 값이 없고 다른 넷의 쓰는 값을 다 품는다(2장) |
| 누름 칸 | Apple 44, Material 3 48(포인터 44), Fluent 웹 44, Android 48 | 44 (프로젝트, Apple) |
| 누름 칸 사이 | Apple 약 12pt(테두리 있는 것), Material 3 8dp | 8. 폰 묻는 카드만 4(프로젝트 승인 화면) |
| 화면 구간 | 여섯 다 다름(7장) | 768, 1200 (프로젝트) |
| 본문 크기 | Apple iOS 17, macOS 13, Ant, Fluent, Atlassian, Carbon 제품 14, Carbon 표현 16 | 폰 16, 768 부터 15 (프로젝트) |
| 가장 작은 글 | Apple 11(iOS), 10(macOS), Fluent 10 | 13 (프로젝트) |
| 굵기 | Ant, Atlassian 은 500 을 쓴다 | 400, 600, 700. 글꼴 파일이 그것뿐 |
| 컨트롤 테두리 | Carbon `#8d8d8d`(3:1), Material 3 outline, Atlassian 폼 테두리, Fluent 3:1, Ant `#d9d9d9`(1.41:1) | `--edge` 3:1 이상. 구분선 `--line` 은 따로 옅게 (WCAG, Apple 쓰임 이름) |
| 대비 | Apple, Fluent, Atlassian AA 4.5:1, Ant AAA 7:1 권고 | AA. 어두운 모드 작은 글은 7:1 가까이(Apple 어두운 모드). 지금 `--sub` 7.43 |
| 주 단추 색 | Apple 은 주 단추 바탕에 강조색 | 글자색 채움. 강조색은 지금 선과 기다림 수에만 (프로젝트) |
| 모서리 | Fluent 2, 4, 8, 12, Material 3 4, 8, 12, 16, 20, 28..., Atlassian 2, 4, 6, 8, 12, 16 | 4, 8, 12, 999, 50%. 셋 모두에 있는 값 |
| 움직임 | Material 3 50~500ms, Carbon 70~700ms | 지금 토큰 120~400ms 그대로 |
| 고른 줄 | 체계마다 바탕, 선, 굵은 글 | `--sur` 바탕 하나 (Apple 목록, UI 규칙 1) |

## 13. 「지금」 화면 점검 (2026-12-29)

첫 화면 「지금」(`/now`)을 360, 768, 1180, 1440, 1920, 밝은 모드와 어두운 모드에서 이 문서로 봤다. 어긋난 곳과 고친 것:

| 어긋난 곳 | 기준 | 고친 것 |
|---|---|---|
| 1200 이상 옆 메뉴 이름이 12px | 3장, 13 아래 금지 | `--fs-sub` 13px |
| 로고 글자 19px(1200 이상 15px) | 3장, 크기 다섯 | `--fs-h2` 18px(1200 이상 `--fs`) |
| 고른 기다림 카드에 2px 검은 테두리 | 8장, 고른 것은 `--sur` 하나 | 테두리 뺌, 바탕만 |
| 가운데 칸 「바뀔 값」 머리 700, 「맨 위 기다림」과 구역 안 작은 머리는 600 | 3장, 묶음 이름은 600 | 600 |
| 폰 아래 탭 켜짐 막대 모서리 2px | 1장, 모서리는 토큰 | `--r-pill` |
| 1200 이상 세 칸에서 아래 입력 칸 테두리가 칸 글줄보다 4px 안쪽(92 대 88) | 7장, 한 시작선 | 세 칸일 때 입력 칸 좌우 여백 12 |
| 단추 안 아이콘과 글 사이 6, 단추 사이 6, 위 막대 링크 좌우 6, 기다림 알약 좌우 14 | 2장, 눈금 | 4, 8, 8, 16 |
| 1200 이상 옆 메뉴 좌우 6 | 2장 | 8 |
| 누름 칸 넓히기 11px 를 그냥 적음 | 2장 | `--touch-pad` |
| 버튼과 카드 모서리 10px, 작은 것 5px | 4장 | 8px, 4px |
| 아래 입력 칸 테두리가 바탕과 1.29:1 (구분선과 같은 색) | 6장, 컨트롤 테두리 3:1 | `--edge` 3.62:1 (어두운 모드 3.78:1) |

## 14. 못 열었거나 일부만 읽힌 문서

- Material 3 글자 크기 토큰 [M3 글자 크기]: 쪽은 열렸지만 크기 숫자는 접힌 칸 안에 있어 글로 나오지 않았다. "Major Second(1.125) 비율, 기준 14" 와 역할 이름만 확인했다. 이 문서는 Material 3 글자 크기 숫자를 쓰지 않는다.
- Material 3 간격 [M3 간격]: 묶기, 눈길 이끌기, 고른 간격 같은 원칙은 읽었지만 4dp 눈금 숫자는 글에 없었다. 간격 숫자는 Carbon 과 Atlassian 에서 가져왔다.
- Material 3 창 크기 등급(옛 주소 `foundations/layout/applying-layout/window-size-classes`): 처음 열 때 404 였다. 구간 숫자는 새 쪽 [M3 구간] 에서 읽었다. 옛 주소를 다시 열었을 때 나온 「Applying layout」 쪽에서 아래 탭을 옆 메뉴로 바꾸는 글을 읽었다 [M3 배치 바꾸기].
- Carbon 주소(`carbondesignsystem.com/elements/...`, `/components/...`, `/patterns/...`, `/guidelines/...`)는 모두 `www.carbondesignsystem.com/building-blocks/...` 로 옮겨져 있었다. 내용은 다 읽었고 출처에는 옮겨진 주소를 적었다.
- Apple HIG 는 스크립트로 그리는 쪽이라 그린 뒤의 글을 읽었다. 열세 쪽 모두 본문이 나왔다.

## 출처

W3C

- [WCAG 비텍스트 대비] https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html

Apple Human Interface Guidelines (기준)

- [Apple 배치] https://developer.apple.com/design/human-interface-guidelines/layout
- [Apple 접근성] https://developer.apple.com/design/human-interface-guidelines/accessibility
- [Apple 단추] https://developer.apple.com/design/human-interface-guidelines/buttons
- [Apple 글꼴] https://developer.apple.com/design/human-interface-guidelines/typography
- [Apple 색] https://developer.apple.com/design/human-interface-guidelines/color
- [Apple 어두운 모드] https://developer.apple.com/design/human-interface-guidelines/dark-mode
- [Apple 목록] https://developer.apple.com/design/human-interface-guidelines/lists-and-tables
- [Apple 움직임] https://developer.apple.com/design/human-interface-guidelines/motion
- [Apple 글쓰기] https://developer.apple.com/design/human-interface-guidelines/writing
- [Apple 모달] https://developer.apple.com/design/human-interface-guidelines/modality
- [Apple 불러오기] https://developer.apple.com/design/human-interface-guidelines/loading
- [Apple 옆 메뉴] https://developer.apple.com/design/human-interface-guidelines/sidebars
- [Apple 입력 칸] https://developer.apple.com/design/human-interface-guidelines/text-fields

Fluent 2

- [Fluent 배치] https://fluent2.microsoft.design/layout
- [Fluent 글자] https://fluent2.microsoft.design/typography
- [Fluent 모양] https://fluent2.microsoft.design/shapes
- [Fluent 높이] https://fluent2.microsoft.design/elevation
- [Fluent 움직임] https://fluent2.microsoft.design/motion
- [Fluent 접근성] https://fluent2.microsoft.design/accessibility
- [Fluent 글] https://fluent2.microsoft.design/content-design

Material 3

- [M3 구간] https://m3.material.io/foundations/layout/breakpoints/overview
- [M3 간격] https://m3.material.io/foundations/layout/grids-spacing/spacing
- [M3 배치 바꾸기] https://m3.material.io/foundations/layout/applying-layout/window-size-classes (옛 주소, 14장)
- [M3 글자 크기] https://m3.material.io/styles/typography/type-scale-tokens
- [M3 글자 쓰기] https://m3.material.io/styles/typography/applying-type
- [M3 모서리] https://m3.material.io/styles/shape/corner-radius-scale
- [M3 구조] https://m3.material.io/foundations/designing/structure
- [M3 움직임] https://m3.material.io/styles/motion/easing-and-duration/tokens-specs
- [M3 상태 층] https://m3.material.io/foundations/interaction/states/state-layers
- [M3 색 역할] https://m3.material.io/styles/color/roles

Atlassian Design System

- [Atlassian 간격] https://atlassian.design/foundations/spacing
- [Atlassian 글자] https://atlassian.design/foundations/typography
- [Atlassian 모서리] https://atlassian.design/foundations/radius
- [Atlassian 높이] https://atlassian.design/foundations/elevation
- [Atlassian 그리드] https://atlassian.design/foundations/grid
- [Atlassian 색] https://atlassian.design/foundations/color
- [Atlassian 빈 화면] https://atlassian.design/foundations/content/designing-messages/empty-state
- [Atlassian 토큰] https://atlassian.design/components/tokens/all-tokens

IBM Carbon

- [Carbon 간격] https://www.carbondesignsystem.com/building-blocks/foundations/spacing/overview
- [Carbon 글자] https://www.carbondesignsystem.com/building-blocks/foundations/typography/type-sets
- [Carbon 그리드] https://www.carbondesignsystem.com/building-blocks/foundations/2x-grid/overview
- [Carbon 움직임] https://www.carbondesignsystem.com/building-blocks/foundations/motion/overview
- [Carbon 표] https://www.carbondesignsystem.com/building-blocks/core/components/data-table/specifications
- [Carbon 불러오기] https://www.carbondesignsystem.com/building-blocks/core/patterns/loading
- [Carbon 접근성] https://www.carbondesignsystem.com/building-blocks/foundations/accessibility/overview
- [Carbon 색 토큰] https://www.carbondesignsystem.com/building-blocks/foundations/color/tokens

Ant Design

- [Ant 배치] https://ant.design/docs/spec/layout
- [Ant 글꼴] https://ant.design/docs/spec/font
- [Ant 가까움] https://ant.design/docs/spec/proximity
- [Ant 맞춤] https://ant.design/docs/spec/alignment
- [Ant 대비] https://ant.design/docs/spec/contrast
- [Ant 테마 토큰] https://ant.design/docs/react/customize-theme
- [Ant 단추] https://ant.design/docs/spec/buttons
- [Ant 목록] https://ant.design/docs/spec/data-list
