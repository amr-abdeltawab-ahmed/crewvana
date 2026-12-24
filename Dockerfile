# syntax=docker/dockerfile:1
FROM node:26.15.1-trixie-slim AS web
WORKDIR /src
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --ignore-scripts
COPY frontend .
RUN npm run build

# The browser flow. The tag is the version of @playwright/test in package.json.
FROM mcr.microsoft.com/playwright:v1.66.1-noble AS e2e
WORKDIR /src
COPY --from=web /src .
USER pwuser
CMD ["node_modules/.bin/playwright", "test", "--output=/tmp/test-results"]

FROM rust:1.100.1-alpine3.25 AS build
WORKDIR /src
# Lower it on a machine with little memory.
ARG CARGO_BUILD_JOBS=default
# Dependencies first, so that a change to our own code does not rebuild them.
COPY backend/Cargo.toml backend/Cargo.lock backend/build.rs ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs && cargo build --release --locked && rm -r src
COPY backend/src src
COPY backend/migrations migrations
COPY backend/locales locales
COPY backend/assets assets
RUN touch src/lib.rs src/main.rs && cargo build --release --locked

FROM rust:1.100.1-alpine3.25 AS test
WORKDIR /src
ARG CARGO_BUILD_JOBS=default
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
COPY backend .
CMD ["cargo", "test", "--locked"]

FROM gcr.io/distroless/static-debian13:nonroot
COPY --from=build /src/target/release/crewvana /crewvana
COPY --from=web /src/dist /static
EXPOSE 8080
ENTRYPOINT ["/crewvana"]
CMD ["serve"]
