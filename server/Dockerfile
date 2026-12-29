FROM rust:1-bookworm AS build
WORKDIR /app
COPY . .
RUN cargo build --release --locked

FROM debian:bookworm-slim
COPY --from=build /app/target/release/hmis-server /usr/local/bin/
USER nobody
CMD ["hmis-server"]
