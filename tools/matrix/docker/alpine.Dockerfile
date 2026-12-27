# Môi trường kiểm Flow trên Alpine (musl) — phép thử cho build script C của ring/psm.
FROM rust:1-alpine

RUN apk add --no-cache git build-base pkgconf perl

WORKDIR /work
ENV CARGO_TARGET_DIR=/tmp/target
ENV ENV_NAME=docker-alpine
CMD ["sh", "tools/matrix/run.sh", "/tmp/matrix"]