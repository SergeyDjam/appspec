# appspec-mcp — multi-stage build.
# Собирать из корня workspace:
#   docker build -f mcp/Dockerfile -t appspec-mcp .
# ВАЖНО: runtime-образ содержит только MCP-сервер. Для реальных сборок
# в контейнер нужно смонтировать/установить `appspec`, buildah/podman/docker
# и apptainer, а также каталоги спеков/репозитория.

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY templates ./templates
COPY mcp/Cargo.toml ./mcp/Cargo.toml
COPY mcp/src ./mcp/src
RUN cargo build --release --locked -p appspec-mcp

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*

COPY --from=build /src/target/release/appspec-mcp /usr/local/bin/appspec-mcp

RUN useradd --system --home /var/lib/appspec-mcp \
      --shell /usr/sbin/nologin appspec-mcp \
 && install -d -o appspec-mcp -g appspec-mcp /var/lib/appspec-mcp

USER appspec-mcp
EXPOSE 8300
ENV APPSPEC_MCP_CONFIG=/etc/appspec/mcp.toml
ENTRYPOINT ["appspec-mcp"]
