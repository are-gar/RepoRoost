# RepoRoost server image. Build from the repository root (the server needs core/):
#   docker build -f server/Dockerfile -t reporoost-server:<version> .
# Runs as UID 1000; data in /data; password and token as secret files (see server/README.md).

FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p reporoost-server

FROM debian:trixie-20261123-slim
# tzdata: local times follow TZ. The HTTPS client brings its own root certificates (webpki-roots).
RUN apt-get update \
 && apt-get install -y --no-install-recommends tzdata \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/reporoost-server /usr/local/bin/reporoost-server
ENV REPOROOST_DATA=/data \
    REPOROOST_LISTEN=0.0.0.0:8080 \
    REPOROOST_PASSWORD_FILE=/run/secrets/reporoost_password \
    REPOROOST_TOKEN_FILE=/run/secrets/github_token
USER 1000:1000
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=10s --start-period=20s CMD ["/usr/local/bin/reporoost-server", "--health"]
ENTRYPOINT ["/usr/local/bin/reporoost-server"]
