FROM rust:1-bookworm AS build
WORKDIR /app
COPY . .
RUN cargo build --release -p saurom-web -p saurom-collector

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/saurom-web /app/target/release/saurom-collector /usr/local/bin/
ENV SAUROM_DB=/data/saurom.db \
    SAUROM_ADDR=0.0.0.0:8080 \
    SAUROM_COLLECT_EVERY_HOURS=24
RUN mkdir -p /data
EXPOSE 8080
CMD ["saurom-web"]
