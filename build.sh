#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
#
# build.sh — ponto de entrada único do Memy Linux. Chama o build-profile.sh e o build-iso.sh na ordem certa
# e, se o computador não for um Debian com as ferramentas, roda tudo dentro de um contêiner Debian 13.
#
# Uso:
#   ./build.sh                      os três perfis e a ISO (memy-linux-AAAAMMDD.iso)
#   ./build.sh amd64                só o perfil amd64 (também: i686, retro; pode listar mais de um)
#   ./build.sh iso                  só a ISO, com os rootfs que já existem em build/
#   ./build.sh iso minha.iso        só a ISO, com outro nome
#   ./build.sh amd64 iso            um perfil e depois a ISO
#   ./build.sh --container ...      força o contêiner      ./build.sh --direto ...   força rodar neste computador
#
# Variáveis (as mesmas dos scripts internos):
#   FAST=1                       compressão rápida (ISO maior; bom para testes)
#   FORCE=1 (padrão)             refaz um rootfs que já existe; FORCE=0 aborta
#   REBUILD_INSTALLER=1          refaz o ambiente de instalação da ISO
#   MEMY_VERSION, MEMY_ISO_EXTRA_APPEND, MEMY_USER, MEMY_PASS, MEMY_TZ, MEMY_LOCALE, MEMY_KBD, INSTALLER_*
#   BUILD_DIR=...                onde ficam os rootfs (padrão ./build.sh; só no modo direto)
#   USE_CONTAINER=auto|1|0       auto (padrão): contêiner só se este computador não servir
#   CONTAINER_ENGINE="podman docker"   quais motores procurar, em ordem
#   CONTAINER_IMAGE=memy-build:trixie  imagem do contêiner (a padrão é criada automaticamente)
#
# No modo contêiner o repositório é montado dentro dele e os arquivos saem na mesma pasta.
# (O nome é build.sh, e não build, porque build/ é a pasta dos rootfs.)

set -euo pipefail

HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
ORIG=("$@")
DEFAULT_IMAGE="memy-build:trixie"
IMAGE="${CONTAINER_IMAGE:-$DEFAULT_IMAGE}"

PKGS="debootstrap debian-archive-keyring ca-certificates squashfs-tools xorriso isolinux extlinux syslinux-common gcc binutils libc6-dev e2fsprogs gzip parted rsync grub-efi-amd64-bin mtools dosfstools util-linux kmod procps"

usage() { sed -n '5,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; }
die()   { echo "ERRO: $*" >&2; exit 1; }

# ---------------------------------------------------------------- argumentos
PROFILES=(); DO_ISO=0; OUT=""; MODE="${USE_CONTAINER:-auto}"
args=("$@")
[ "${#args[@]}" -gt 0 ] || args=(tudo)
i=0
while [ "$i" -lt "${#args[@]}" ]; do
    a="${args[$i]}"
    case "$a" in
        -h|--help|ajuda) usage; exit 0 ;;
        tudo|all)        PROFILES+=(amd64 i686 retro); DO_ISO=1 ;;
        amd64|i686|retro) PROFILES+=("$a") ;;
        iso)             DO_ISO=1
                         next="${args[$((i + 1))]:-}"
                         case "$next" in ""|amd64|i686|retro|tudo|all|iso|--*) ;; *) OUT="$next"; i=$((i + 1)) ;; esac ;;
        --container)     MODE=1 ;;
        --direto)        MODE=0 ;;
        *) die "argumento desconhecido: $a (veja ./build.sh --help)" ;;
    esac
    i=$((i + 1))
done
ORDERED=()
for p in amd64 i686 retro; do
    for q in "${PROFILES[@]:-}"; do [ "$p" = "$q" ] && { ORDERED+=("$p"); break; }; done
done
[ "${#ORDERED[@]}" -gt 0 ] || [ "$DO_ISO" = 1 ] || die "nada para construir (veja ./build.sh --help)"

# ---------------------------------------------------------------- este computador serve?
direct_ok() {
    [ -f /etc/debian_version ] || return 1
    local need=(debootstrap) c
    if [ "$DO_ISO" = 1 ]; then need+=(mksquashfs xorriso mke2fs extlinux gcc ld objcopy gzip); fi
    for c in "${need[@]}"; do command -v "$c" >/dev/null 2>&1 || return 1; done
    return 0
}
find_engine() {
    local e
    for e in ${CONTAINER_ENGINE:-podman docker}; do
        if command -v "$e" >/dev/null 2>&1; then echo "$e"; return 0; fi
    done
    return 1
}

if [ "${MEMY_IN_CONTAINER:-0}" = 1 ]; then MODE=0; fi
case "$MODE" in
    1) USE=container ;;
    0) USE=direct ;;
    auto) if direct_ok; then USE=direct; elif find_engine >/dev/null; then USE=container; else USE=none; fi ;;
    *) die "USE_CONTAINER inválido: $MODE (use auto, 1 ou 0)" ;;
esac

if [ "$USE" = none ]; then
    cat >&2 <<'EOF'
Este computador não tem o que o build precisa. Escolha um caminho:

  1) Debian 13 (ou derivado):
       sudo apt install debootstrap squashfs-tools xorriso isolinux extlinux syslinux-common \
            gcc binutils e2fsprogs gzip parted rsync grub-efi-amd64-bin mtools dosfstools
  2) Qualquer outra distribuição (Arch, Fedora...): instale o Podman ou o Docker e rode
     ./build.sh de novo; ele monta um Debian 13 em contêiner e constrói lá dentro.
EOF
    exit 1
fi

# ---------------------------------------------------------------- modo contêiner
if [ "$USE" = container ]; then
    ENGINE="$(find_engine)" || die "não achei o Podman nem o Docker (CONTAINER_ENGINE=\"${CONTAINER_ENGINE:-podman docker}\")"
    ENG=("$ENGINE")
    if [ "$(id -u)" -ne 0 ]; then
        # Podman sem root não consegue montar nem rodar o debootstrap: usa sudo; o Docker só se o usuário não alcança o daemon
        if [ "$ENGINE" = podman ] || ! "$ENGINE" info >/dev/null 2>&1; then ENG=(sudo "$ENGINE"); fi
    fi
    echo ">>> contêiner: ${ENG[*]} (imagem $IMAGE)"
    if ! "${ENG[@]}" image inspect "$IMAGE" >/dev/null 2>&1; then
        [ "$IMAGE" = "$DEFAULT_IMAGE" ] || die "a imagem $IMAGE não existe"
        echo ">>> criando a imagem $IMAGE (só na primeira vez; baixa o Debian 13 e as ferramentas)"
        CTX="$(mktemp -d)"
        "${ENG[@]}" build -t "$IMAGE" -f - "$CTX" <<DOCKERFILE
FROM debian:trixie
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends $PKGS && rm -rf /var/lib/apt/lists/*
DOCKERFILE
        rm -rf "$CTX"
    fi
    INNER=(${ORDERED[@]+"${ORDERED[@]}"})
    if [ "$DO_ISO" = 1 ]; then
        INNER+=(iso)
        if [ -n "$OUT" ]; then
            case "$OUT" in
                /*) case "$OUT" in "$HERE"/*) OUT_IN="/work/${OUT#"$HERE"/}" ;; *) die "no contêiner, a ISO precisa ficar dentro do repositório ($HERE)" ;; esac ;;
                *)  OUT_IN="/work/$OUT" ;;
            esac
            INNER+=("$OUT_IN")
        fi
    fi
    RUN=(run --rm --privileged --security-opt label=disable -v "$HERE:/work" -w /work
         -e MEMY_IN_CONTAINER=1 -e "HOST_UID=${SUDO_UID:-$(id -u)}" -e "HOST_GID=${SUDO_GID:-$(id -g)}")
    for v in FAST FORCE REBUILD_INSTALLER MEMY_VERSION MEMY_ISO_EXTRA_APPEND MEMY_USER MEMY_PASS MEMY_TZ MEMY_LOCALE MEMY_KBD \
             INSTALLER_SUITE INSTALLER_MIRROR INSTALLER_COMPONENTS INSTALLER_KERNEL_PKG; do
        if [ -n "${!v:-}" ]; then RUN+=(-e "$v=${!v}"); fi
    done
    [ -z "${BUILD_DIR:-}" ] || echo "(BUILD_DIR é ignorado no modo contêiner: os rootfs ficam em ./build.sh)" >&2
    exec "${ENG[@]}" "${RUN[@]}" "$IMAGE" /work/build.sh "${INNER[@]}"
fi

# ---------------------------------------------------------------- modo direto (precisa de root)
if [ "$(id -u)" -ne 0 ]; then
    command -v sudo >/dev/null 2>&1 || die "rode como root (ou instale o sudo)"
    exec sudo -E env USE_CONTAINER=0 "$0" ${ORIG[@]+"${ORIG[@]}"}
fi

FORCE="${FORCE:-1}"; export FORCE
for p in ${ORDERED[@]+"${ORDERED[@]}"}; do
    echo
    echo "################ perfil $p ################"
    "$HERE/build-profile.sh" "$p"
done
if [ "$DO_ISO" = 1 ]; then
    echo
    echo "################ ISO ################"
    if [ -n "$OUT" ]; then "$HERE/build-iso.sh" "$OUT"; else "$HERE/build-iso.sh"; fi
    ISO="${OUT:-$(ls -t "$HERE"/memy-linux-*.iso 2>/dev/null | head -1)}"
    if [ -n "${HOST_UID:-}" ] && [ -n "$ISO" ] && [ -f "$ISO" ]; then chown "$HOST_UID:${HOST_GID:-$HOST_UID}" "$ISO"; fi
    [ -z "$ISO" ] || echo ">>> ISO pronta: $ISO"
fi
echo
echo ">>> build concluído. Leia build/missing-*.txt: são os pacotes que não existiam na release."
