#!/bin/sh
# Run the item compare-and-swap model. Pass "broken" to show the invariant fail.
set -eu
cd "$(dirname "$0")"
if [ -n "${JAVA:-}" ]; then
  :
elif [ -x /opt/homebrew/opt/openjdk/bin/java ]; then
  JAVA=/opt/homebrew/opt/openjdk/bin/java
else
  echo "JDK 가 없습니다. brew install openjdk 후 JAVA 에 java 바이너리를 두세요." >&2
  exit 2
fi
JAR=vendor/tla2tools.jar
SQL=../../../engram/migrations/011_drop_item_project_text.sql
# jar 는 저장소에 넣지 않는다. TLA+ 1.7.4 릴리스의 파일이고, 받은 것이 그 파일인지 sha256 으로 본다
SUM=936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
if [ ! -f "$JAR" ]; then
  echo "없음: $JAR. 아래로 받은 뒤 다시 돌리세요." >&2
  echo "  mkdir -p \"$PWD/vendor\" && curl -fL -o \"$PWD/$JAR\" https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar" >&2
  exit 2
fi
if [ "$(shasum -a 256 "$JAR" | cut -d' ' -f1)" != "$SUM" ]; then
  echo "$JAR 의 sha256 이 TLA+ 1.7.4 릴리스와 다릅니다. 지우고 다시 받으세요." >&2
  exit 2
fi
if ! grep -q 'i.version = p_expected_version' "$SQL" || ! grep -q 'kb_reject:version_conflict' "$SQL"; then
  echo "core.update_item 에서 버전 조건이나 version_conflict 가 빠졌습니다. 모델과 코드가 어긋납니다." >&2
  exit 1
fi
CFG=ItemCas.cfg
if [ "${1:-}" = "broken" ]; then
  CFG=ItemCasBroken.cfg
fi
exec "$JAVA" -cp "$JAR" tlc2.TLC -workers 1 -config "$CFG" ItemCas.tla
