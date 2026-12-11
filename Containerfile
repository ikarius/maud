# Environnement de build de Maud : Rust et les en-têtes système de GPUI.
# Le binaire produit tourne sur l'hôte Fedora, qui a les bibliothèques d'exécution.
FROM registry.fedoraproject.org/fedora:45

RUN dnf install -y --setopt=install_weak_deps=False \
        rust cargo clippy rustfmt gcc pkgconf-pkg-config \
        fontconfig-devel freetype-devel \
        libxkbcommon-devel libxkbcommon-x11-devel \
    && dnf clean all

WORKDIR /src
