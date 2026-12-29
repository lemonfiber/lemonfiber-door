# The guarded door's image: built from this repository, distroless, non-root, with no
# shell and no package manager.

FROM rust:1.100.1-alpine3.22@sha256:f7a4adc938a20534620b9dc4f109444e28f0f2e23e2ceb913411eeeb94f3e732 AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked --bin door \
    && cp target/release/door /door

FROM gcr.io/distroless/static-debian12:nonroot@sha256:afa5c872c891853ca7fcf1f12c3edb23f7eeef36189728842dd51042ff57f7ab
COPY --from=build /door /door
USER nonroot:nonroot
EXPOSE 8096 8920 8081
ENTRYPOINT ["/door"]
