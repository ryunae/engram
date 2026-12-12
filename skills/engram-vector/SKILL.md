---
name: engram-vector
description: Engram 항목 검색이 키워드와 벡터를 한 목록으로 모으는 법을 적을 때 쓴다. 사용자가 의미 검색, 임베딩, 혼합 검색을 물을 때 적용한다.
disable-model-invocation: true
---

# Engram 벡터 검색

> 상태: `find`와 `search`가 키워드로 맞은 원문과 KURE 가까운 원문을 한 목록으로 모은다. 순서는 `nlpai-lab/KURE-Reranker-nano`가 정하고, 개수는 원문 단위로 자른다. 노트는 원문이 아니라 지금 제목·본문(낱말)과 지금 글의 벡터로 찾는다. 점수 바닥은 없다. 운영 서버는 `models = true`이고 모델 서버가 준비됐을 때 둘 다 쓴다. 아니면 키워드 순서만 남고 health의 `embed`와 `rerank`가 거짓이다.

키워드 인덱스는 PGroonga다. 벡터는 원문 글의 파생 인덱스다. 모델은 `nlpai-lab/KURE-v3`이고 차원은 1024다. 키는 원문 id, 조각 번호, 모델이다. 결과에서 손을 대는 번호는 그 원문으로 태어난 항목 id다. 항목 종류를 늘리지 않는다.

임베딩은 지우고 다시 만들 수 있다. 원문과 항목 행은 임베딩을 지워도 남는다. 모델 서버가 붙기 전에 쌓인 원문은 `engram-embed`가 채운다.

검색 도구 이름은 CLI의 `search` 하나다. MCP도 같은 이름을 `engram-mcp`의 `search`로 붙인다. 벡터 전용 봇을 만들지 않는다. 키워드가 0건이어도 가까운 원문이 한도에 차면 그 목록이 나간다.
