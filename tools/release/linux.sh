#!/bin/sh
# Dựng gói phát hành Linux x64 vào dist/ (cần Docker). Mã lấy từ một commit, không lấy cây đang sửa.
#
#   sh tools/release/linux.sh [commit]        mặc định HEAD
#   SMOKE_IMAGE=almalinux:8 sh tools/release/linux.sh   chạy thử gói trên bản Linux khác
set -eu

cd "$(dirname -- "$0")/../.."
ref=${1:-HEAD}
set -- --output "type=local,dest=dist"
if [ -n "${SMOKE_IMAGE:-}" ]; then
    set -- "$@" --build-arg "SMOKE_IMAGE=$SMOKE_IMAGE"
fi
# Git trên Windows đổi xuống dòng khi xuất: ép LF để script trong container chạy được.
git -c core.autocrlf=false -c core.eol=lf archive --format=tar "$ref" |
    docker build --progress=plain -f tools/release/linux.Dockerfile "$@" -
ls -l dist/*-linux-x64.tar.gz
