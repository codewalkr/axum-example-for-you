# ---- Build stage: compile the application ----
FROM docker.io/library/rust:1.100-trixie AS build

WORKDIR /src
COPY . .

# Cache mounts keep downloaded crates and compiled dependencies between builds,
# so a code change doesn't rebuild everything. They aren't part of the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
    && mkdir /out \
    && cp target/release/example-for-you target/release/seed target/release/create_user /out/

# ---- Runtime stage: just the programs, templates and static files ----
# Debian 13 (trixie), the same as the build stage: the programs need its C library
FROM docker.io/library/debian:trixie-slim

# CA certificates, to check the certificates of Stripe and the mail server
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=build /out/ /usr/local/bin/
COPY templates templates
COPY static static

# OpenShift runs containers as a random user id in group 0 (root group),
# so give group 0 the same permissions as the owner
RUN mkdir mnt && chgrp -R 0 /app && chmod -R g=u /app
USER 1001

# Listen on 8080, and log to the console only: the platform collects it
ENV CONF_MAIN_APP_PORT=8080 \
    CONF_LOG_DIR=""
EXPOSE 8080

CMD ["example-for-you"]
