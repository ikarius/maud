# Maud's build environment: Rust and GPUI's system headers.
# The resulting binary runs on the Fedora host, which has the runtime libraries.
FROM registry.fedoraproject.org/fedora:45

RUN dnf install -y --setopt=install_weak_deps=False \
        rust cargo clippy rustfmt gcc pkgconf-pkg-config \
        fontconfig-devel freetype-devel \
        libxkbcommon-devel libxkbcommon-x11-devel \
    && dnf clean all

WORKDIR /src
