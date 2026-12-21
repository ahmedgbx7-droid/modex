FROM python:3.12-slim
RUN apt-get update && apt-get install -y --no-install-recommends build-essential clang cmake ninja-build pkg-config git curl ca-certificates perl protobuf-compiler unzip && rm -rf /var/lib/apt/lists/*
ENV CARGO_HOME=/opt/cargo RUSTUP_HOME=/opt/rustup PATH=/opt/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.100.0 --target armv7-linux-androideabi
WORKDIR /work
