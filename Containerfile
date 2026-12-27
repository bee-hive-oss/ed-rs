FROM docker.io/library/rust:1.100.0-slim-trixie

# Build GNU ed 1.22.6 from its checksummed tarball. Debian trixie's ed
# package is GNU ed 1.21.1, which is not the 1.22.6 yardstick.
RUN apt-get update && apt-get install -y --no-install-recommends \
    python3 ca-certificates curl make gcc lzip \
    && rm -rf /var/lib/apt/lists/*

# Official slim image ships rustc/cargo only; clippy is required by ./check.sh.
RUN rustup component add clippy

ARG ED_VERSION=1.22.6
ARG ED_SHA256=3f33b22135219c39c3c695f7b7171c2567d3e2a17c798c0a90607320cbb268f2
RUN curl -fsSL -o /tmp/ed.tar.lz "https://ftpmirror.gnu.org/gnu/ed/ed-${ED_VERSION}.tar.lz" \
    && echo "${ED_SHA256}  /tmp/ed.tar.lz" | sha256sum -c \
    && mkdir /tmp/eb \
    && lzip -dc /tmp/ed.tar.lz | tar -xf - -C /tmp/eb \
    && cd /tmp/eb/ed-${ED_VERSION} \
    && ./configure --prefix=/usr \
    && make \
    && make install \
    && ed --version | head -n 1 \
    && cd / \
    && rm -rf /tmp/eb /tmp/ed.tar.lz

WORKDIR /work
