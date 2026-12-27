# Gói phát hành Linux x64: dist/flow-<phiên bản>-linux-x64.tar.gz (specs/toolchain.md §6.5).
#
#   sh tools/release/linux.sh
#
# `flow` dựng trong Alpine nên là file tĩnh (musl): chạy trên mọi bản Linux x64, không phụ thuộc glibc của
# máy người dùng. Chương trình do `flow build` tạo ra thì dùng bộ dịch glibc và `cc` của máy đó.

# Bản Linux để chạy thử gói; mặc định là Ubuntu cũ nhất còn được thử. Phải khai trước FROM đầu tiên.
ARG SMOKE_IMAGE=ubuntu:20.04

FROM rust:1.90.0-alpine AS flow
RUN apk add --no-cache git build-base pkgconf perl
WORKDIR /work
COPY . .
ENV CARGO_TARGET_DIR=/tmp/target
RUN cargo run -q -p flow-tools -- selfhost-cli --quick

FROM rust:1.90.0-bookworm AS package
WORKDIR /work
COPY . .
COPY --from=flow /work/target/selfhost-cli/flowc3 target/selfhost-cli/flowc3
ENV CARGO_TARGET_DIR=/tmp/target
# `package` chạy trọn `suite` bằng chính file tĩnh ở trên trước khi đóng gói.
RUN cargo run -q -p flow-tools -- package --skip-build
RUN set -e; mkdir /out; cd dist; name=$(ls -d flow-*); \
    tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -cf - "$name" | gzip -9n > "/out/$name-linux-x64.tar.gz"

# Máy người dùng: không có Rust, không phải root.
FROM ${SMOKE_IMAGE} AS smoke
RUN if command -v apt-get >/dev/null; then \
      apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gcc libc6-dev; \
    else \
      dnf install -y ca-certificates curl gcc tar gzip; \
    fi
RUN useradd -m user
COPY --from=package /out/ /out/
COPY tools/release/smoke.sh /smoke.sh
COPY tests/ws /tests-ws
USER user
WORKDIR /home/user
RUN sh /smoke.sh /out/flow-*-linux-x64.tar.gz /tests-ws

# Chỉ lấy ra gói đã chạy thử xong.
FROM scratch
COPY --from=smoke /out/ /
