# Môi trường kiểm Flow trên Ubuntu (glibc).
FROM rust:1-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends git ca-certificates pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /work
ENV CARGO_TARGET_DIR=/tmp/target
ENV ENV_NAME=docker-ubuntu
CMD ["sh", "tools/matrix/run.sh", "/tmp/matrix"]