#!/bin/sh
# Chạy bộ kiểm Flow trên một môi trường POSIX (Git Bash, Ubuntu, Alpine).
#
# Dùng được cả `sh` của Alpine: không dùng bashism.
#   sh tools/matrix/run.sh [thư-mục-log]
#
# Biến môi trường tuỳ chọn:
#   FLOW_TARGET_DIR  (mặc định: <repo>/target/flow-shared)
#   SKIP_CARGO_TEST=1  bỏ bước cargo test (khi chỉ muốn kiểm CLI)

set -u

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
LOG_DIR=${1:-"$ROOT/target/matrix"}
ENV_NAME=${ENV_NAME:-posix}
mkdir -p "$LOG_DIR"

: "${FLOW_TARGET_DIR:=$ROOT/target/flow-shared}"
export FLOW_TARGET_DIR
export CARGO_TERM_COLOR=never

pass=0
fail=0

step() {
    name=$1
    shift
    log="$LOG_DIR/$ENV_NAME-$name.log"
    if "$@" >"$log" 2>&1; then
        echo "PASS $ENV_NAME/$name"
        pass=$((pass + 1))
    else
        echo "FAIL $ENV_NAME/$name (xem $log)"
        fail=$((fail + 1))
    fi
}

cd "$ROOT" || exit 1

# CLI và test của nó gọi `flowc` do Flow tự build; máy sạch chưa có.
step selfhost cargo run -q -p flow-tools -- selfhost-cli --quick
if [ "${SKIP_CARGO_TEST:-0}" != "1" ]; then
    step cargo-test cargo test -q --workspace
fi
step build-cli cargo build -q -p flow-cli
step flow-test cargo run -q -p flow-cli -- test
step build-hello sh -c 'cargo run -q -p flow-cli -- build examples/hello.flow --out "'"$LOG_DIR"'/hello-$ENV_NAME"'

echo "$ENV_NAME: $pass pass, $fail fail"
[ "$fail" -eq 0 ]