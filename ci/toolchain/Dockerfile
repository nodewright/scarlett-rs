FROM docker.io/library/golang:1.27.4-trixie@sha256:0265811751813d84b20ece57dc7af6c2f9832595c5e8dc3d138f05aca9f9bf28
LABEL org.opencontainers.image.source="https://github.com/EpicBlackWolfZ/Scarlett-RS"

# The build command supplies only the allowlisted provisioning files.
COPY Dockerfile install.sh install-extractor.sh install-creusot.sh versions.env go-version rust-toolchain.toml lean-toolchain /opt/recipe/
RUN useradd --create-home --uid 1001 ci && chmod 0755 /home/ci && bash /opt/recipe/install.sh system

USER 1001:1001
ENV HOME=/home/ci \
    RUSTUP_HOME=/home/ci/.rustup \
    KANI_HOME=/home/ci/.kani \
    QUALITY_BIN=/home/ci/bin \
    GOTOOLCHAIN=local \
    PATH=/home/ci/bin:/home/ci/.cargo/bin:/home/ci/lean/bin:/usr/local/go/bin:/usr/local/bin:/usr/bin:/bin
WORKDIR /opt/recipe
RUN bash install.sh tools && bash install.sh image-creusot
ENV RUSTUP_AUTO_INSTALL=0
WORKDIR /workspace
