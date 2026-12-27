#!/bin/sh
# Dùng gói Linux như người mới: giải nén, tạo project, chạy, build, WebSocket, build web.
#
#   sh smoke.sh <flow-…-linux-x64.tar.gz> <thư mục tests/ws>
set -eu

fail() {
    echo "FAIL: $1" >&2
    exit 1
}
expect() {
    [ "$2" = "$3" ] || fail "$1: cần '$3', thấy '$2'"
    echo "OK: $1"
}

work=$(mktemp -d)
tar -xzf "$1" -C "$work"
home=$(echo "$work"/flow-*)
# Người dùng hay đặt lối tắt trong PATH thay vì thêm cả thư mục.
mkdir "$work/bin"
ln -s "$home/flow" "$work/bin/flow"
PATH="$work/bin:$PATH"
export PATH
cd "$work"

version=$(basename "$home" | sed 's/^flow-//')
expect "flow --version" "$(flow --version)" "flow $version (self-hosted · Flow)"

mkdir demo
cd demo
flow init --name demo
flow check
flow run >run.txt || fail "flow run"
[ -s run.txt ] || fail "flow run không in gì"
echo "OK: flow init + flow run ($(head -n 1 run.txt))"
rm run.txt
mkdir tests
cat >tests/kep.flow <<'EOF'
fn kep(x: int) -> int
    ensures result >= 0 && result <= 9
{
    return max(0, min(x, 9))
}
print(kep(12))
EOF
echo 9 >tests/kep.out
flow test
echo "OK: flow test"
flow build --release --out demo-app
./demo-app >/dev/null
echo "OK: flow build --release"

cp -r "$2" "$work/ws"
cd "$work/ws"
flow build server.flow --release --out server
flow build bot.flow --release --out bot
./server 2>server.log &
server=$!
sleep 1
./bot >bot.txt || { cat server.log; fail "client WebSocket"; }
kill "$server"
expect "server + ws.connect" "$(grep -c '^KQ' bot.txt)" "5"
expect "ws.connect: tin" "$(grep '^KQ 500 tin' bot.txt)" "KQ 500 tin=đủ"

flow build "$home/demos/web-chat-client/main.flow" --target web --out "$work/web"
[ -s "$work/web/index.html" ] || fail "build web"
echo "OK: flow build --target web"
rm -rf "$work"
echo "PASS: gói Linux"
