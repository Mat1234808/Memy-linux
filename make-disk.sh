#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
# make-disk.sh — cria o disco (imagem .img ou dispositivo) do Memy Linux:
# particiona, formata, copia os rootfs gerados pelo build-profile.sh e instala o extlinux.
#
# Uso:   sudo ./make-disk.sh <destino> [tamanho]
#   destino  arquivo .img (é criado, esparso) ou dispositivo de bloco (/dev/sdX: APAGA TUDO)
#   tamanho  só para arquivo; padrão 32G (precisa caber as partições abaixo + dados)
#
# Layout (tabela MS-DOS, sem GPT: BIOS antiga não lê GPT):
#   1  memy-boot    480 MiB  ext2   extlinux + kernels/initrds de TODOS os perfis
#   2  root-amd64    10 GiB  ext4   (recursos padrão)
#   3  root-i686      6 GiB  ext4   (compatível com kernels antigos)
#   4  estendida
#   5  root-retro     4 GiB  ext4   (compatível com kernels antigos)
#   6  dados          resto  ext4   (compatível; compartilhada entre os perfis)
#
# A partição 1 termina antes de 504 MiB de propósito (limite de BIOS antiga).
# Perfis cujo rootfs não existe em build/ são pulados (a partição fica vazia).
#
# Variáveis: FORCE=1 (sobrescreve .img existente), BUILD_DIR, MEMY_UID (padrão 1000)

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
TARGET="${1:-}"
SIZE="${2:-32G}"
BUILD_DIR="${BUILD_DIR:-$HERE/build}"
MEMY_UID="${MEMY_UID:-1000}"

[ -n "$TARGET" ] || { sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
for c in sfdisk mke2fs losetup mount umount extlinux dd cp; do
    command -v "$c" >/dev/null || { echo "falta o comando: $c (apt install fdisk e2fsprogs extlinux syslinux-common)" >&2; exit 1; }
done

SYSMOD=""
for d in /usr/lib/syslinux/modules/bios /usr/share/syslinux /usr/lib/syslinux; do
    [ -f "$d/libcom32.c32" ] && { SYSMOD="$d"; break; }
done
[ -n "$SYSMOD" ] || { echo "não achei os módulos do syslinux (apt install syslinux-common)" >&2; exit 1; }
for m in ldlinux.c32 libcom32.c32 libutil.c32 menu.c32; do
    [ -f "$SYSMOD/$m" ] || { echo "não achei $SYSMOD/$m" >&2; exit 1; }
done
MBR=""
for f in /usr/lib/syslinux/mbr/mbr.bin /usr/lib/EXTLINUX/mbr.bin /usr/share/syslinux/mbr.bin; do
    [ -f "$f" ] && { MBR="$f"; break; }
done
[ -n "$MBR" ] || { echo "não achei o mbr.bin do syslinux" >&2; exit 1; }

# Compile the selector before creating or truncating the requested disk image.
CPU_MOD=$(mktemp /tmp/memy-cpu.XXXXXX.c32)
trap 'rm -f "$CPU_MOD"' EXIT
"$HERE/boot/build-memy-cpu.sh" "$SYSMOD" "$CPU_MOD"

# Recursos do ext4 que kernels antigos (3.x) não leem: ficam desligados nas partições "compatíveis".
COMPAT_FEATURES="^metadata_csum,^64bit,^orphan_file"

# ---------------------------------------------------------------- tamanhos (em setores de 512 B)
MIB=2048
GIB=$((1024 * MIB))
BOOT_S=$((480 * MIB))
AMD64_S=$((10 * GIB))
I686_S=$((6 * GIB))
RETRO_S=$((4 * GIB))
MIN_DATA_S=$((1 * GIB))
NEEDED_S=$((MIB + BOOT_S + AMD64_S + I686_S + RETRO_S + MIN_DATA_S + 4 * MIB))

# ---------------------------------------------------------------- destino
ATTACHED=0
if [ -b "$TARGET" ]; then
    echo "!!! $TARGET será COMPLETAMENTE APAGADO:"
    lsblk -o NAME,SIZE,MODEL,MOUNTPOINT "$TARGET" || true
    read -r -p "Digite APAGAR para continuar: " ans
    [ "$ans" = "APAGAR" ] || { echo "cancelado"; exit 1; }
    if grep -q "^$TARGET" /proc/mounts; then echo "$TARGET tem partições montadas" >&2; exit 1; fi
    DEV="$TARGET"
else
    if [ -e "$TARGET" ] && [ "${FORCE:-0}" != 1 ]; then
        echo "$TARGET já existe (use FORCE=1 para sobrescrever)" >&2; exit 1
    fi
    rm -f "$TARGET"
    truncate -s "$SIZE" "$TARGET"
    DEV="$(losetup -fP --show "$TARGET")"
    ATTACHED=1
fi

WORK="$(mktemp -d /tmp/memy-disk.XXXXXX)"
cleanup() {
    set +e
    sync
    for d in boot amd64 i686 retro dados; do mountpoint -q "$WORK/$d" && umount "$WORK/$d"; done
    [ "$ATTACHED" = 1 ] && losetup -d "$DEV"
    rmdir "$WORK"/* "$WORK" 2>/dev/null
    rm -f "$CPU_MOD"
}
trap cleanup EXIT

DEV_S="$(blockdev --getsz "$DEV")"
if [ "$DEV_S" -lt "$NEEDED_S" ]; then
    echo "destino pequeno: $((DEV_S / GIB)) GiB; preciso de pelo menos $((NEEDED_S / GIB + 1)) GiB" >&2
    exit 1
fi

# ---------------------------------------------------------------- particionamento
echo ">>> particionando $DEV"
wipefs -a "$DEV" >/dev/null
sfdisk --wipe always "$DEV" >/dev/null <<EOF
label: dos
unit: sectors
$MIB,$BOOT_S,83,*
,$AMD64_S,83
,$I686_S,83
,,5
,$RETRO_S,83
,,83
EOF

udevadm settle 2>/dev/null || true
part() { if [[ "$DEV" =~ [0-9]$ ]]; then echo "${DEV}p$1"; else echo "${DEV}$1"; fi; }
for n in 1 2 3 5 6; do
    for _ in $(seq 1 20); do [ -b "$(part "$n")" ] && break; sleep 0.5; partx -u "$DEV" 2>/dev/null || true; done
    [ -b "$(part "$n")" ] || { echo "partição $n não apareceu em $(part "$n")" >&2; exit 1; }
done

# ---------------------------------------------------------------- formatação
echo ">>> formatando"
mke2fs -q -F -t ext2 -L memy-boot "$(part 1)"
mke2fs -q -F -t ext4 -L root-amd64 "$(part 2)"
mke2fs -q -F -t ext4 -O "$COMPAT_FEATURES" -L root-i686  "$(part 3)"
mke2fs -q -F -t ext4 -O "$COMPAT_FEATURES" -L root-retro "$(part 5)"
mke2fs -q -F -t ext4 -O "$COMPAT_FEATURES" -L dados      "$(part 6)"

mkdir -p "$WORK"/{boot,amd64,i686,retro,dados}
mount "$(part 1)" "$WORK/boot"
mount "$(part 2)" "$WORK/amd64"
mount "$(part 3)" "$WORK/i686"
mount "$(part 5)" "$WORK/retro"
mount "$(part 6)" "$WORK/dados"

# ---------------------------------------------------------------- rootfs
for p in amd64 i686 retro; do
    src="$BUILD_DIR/rootfs-$p"
    if [ -d "$src" ]; then
        echo ">>> copiando rootfs-$p"
        cp -a "$src/." "$WORK/$p/"
    else
        echo "!!! $src não existe; partição root-$p fica vazia (rode ./build-profile.sh $p)"
    fi
done

# ---------------------------------------------------------------- dados compartilhados
for d in Documentos Imagens Musica Videos Downloads; do mkdir -p "$WORK/dados/$d"; done
chown -R "$MEMY_UID:$MEMY_UID" "$WORK/dados"/*

# ---------------------------------------------------------------- /boot compartilhada
# As regras de nome abaixo são as mesmas de overlay/common/etc/kernel/postinst.d/zz-memy-boot
copy_kernels() {
    local prof="$1" src="$BUILD_DIR/rootfs-$1/boot" f ver K I
    [ -d "$src" ] || return 0
    mkdir -p "$WORK/boot/$prof"
    # sort -V: a versão mais nova de cada flavour sobrescreve as anteriores
    while read -r f; do
        ver="${f##*/vmlinuz-}"
        case "$prof:$ver" in
            i686:*-686-pae) K=vmlinuz-pae;   I=initrd-pae.img ;;
            i686:*-686)     K=vmlinuz-nopae; I=initrd-nopae.img ;;
            *)              K=vmlinuz;       I=initrd.img ;;
        esac
        cp "$f" "$WORK/boot/$prof/$K"
        if [ -f "$src/initrd.img-$ver" ]; then
            cp "$src/initrd.img-$ver" "$WORK/boot/$prof/$I"
        else
            echo "!!! $prof: falta initrd.img-$ver" >&2
        fi
        echo "    $prof: $ver -> $K"
    done < <(find "$src" -maxdepth 1 -name 'vmlinuz-*' | sort -V)
}
echo ">>> kernels"
for p in amd64 i686 retro; do copy_kernels "$p"; done

# ---------------------------------------------------------------- extlinux
echo ">>> extlinux"
mkdir -p "$WORK/boot/extlinux"
for m in ldlinux.c32 libcom32.c32 libutil.c32 menu.c32; do
    cp "$SYSMOD/$m" "$WORK/boot/extlinux/"
done
cp "$CPU_MOD" "$WORK/boot/extlinux/memy-cpu.c32"
cp "$HERE/boot/extlinux.conf" "$WORK/boot/extlinux/extlinux.conf"
extlinux --install "$WORK/boot/extlinux"
dd if="$MBR" of="$DEV" bs=440 count=1 conv=notrunc status=none

df -h "$WORK/boot" | tail -1
echo
echo ">>> pronto: $TARGET"
echo "    teste 64 bits : qemu-system-x86_64 -m 1024 -drive file=$TARGET,format=raw,if=ide"
echo "    teste 32 bits : qemu-system-i386 -cpu pentium2 -m 128 -drive file=$TARGET,format=raw,if=ide"
echo "    teste retrô   : qemu-system-i386 -cpu pentium -m 64 -drive file=$TARGET,format=raw,if=ide   (escolha 'Retro' no menu)"
