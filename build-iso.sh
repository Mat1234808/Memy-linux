#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
# build-iso.sh — monta a ISO instalável do Memy Linux (BIOS, e UEFI se houver as ferramentas).
#
# Normalmente você roda ./build.sh (o ponto de entrada); este script só monta a ISO.
#
# Uso:   sudo ./build-iso.sh [saida.iso]
# Antes: sudo ./build-profile.sh amd64 ; ... i686 ; ... retro   (gera build/rootfs-*)
#
# A ISO contém:
#   - o live (perfil amd64, memy/live/) com o instalador gráfico, e o instalador de texto (ambiente
#     Debian 13 amd64 mínimo + live-boot, memy/installer/);
#   - o instalador de 32 bits: o perfil retro iniciado em modo texto (memy/live32/);
#   - o perfil i686 em memy/i686.squashfs (xz, para o kernel 3.16 ler);
#   - boot.img.gz: a partição /boot já pronta (extlinux + kernels + seletor de CPU).
#
# Dependências (Debian 13):
#   apt install debootstrap squashfs-tools xorriso isolinux extlinux syslinux-common \
#       gcc binutils e2fsprogs gzip   (UEFI, opcional: grub-efi-amd64-bin mtools dosfstools)
#
# Variáveis:
#   BUILD_DIR            onde estão os rootfs (padrão ./build.sh)
#   FAST=1               compressão rápida (ISO maior; bom para testes)
#   REBUILD_INSTALLER=1  refaz o ambiente de instalação mesmo que já exista
#   MEMY_VERSION         texto da versão (padrão: data de hoje)
#   MEMY_ISO_EXTRA_APPEND  parâmetros extras do kernel do instalador (ex.: modo automático de teste)
#   INSTALLER_SUITE / INSTALLER_MIRROR / INSTALLER_COMPONENTS / INSTALLER_KERNEL_PKG
#                        distro do ambiente de instalação (padrão: trixie / deb.debian.org / main / linux-image-amd64)
#
# O tempo e a RAM dependem muito da compressão. Com FAST=1 é bem mais leve.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BUILD_DIR="${BUILD_DIR:-$HERE/build}"
OUT="${1:-$HERE/memy-linux-$(date +%Y%m%d).iso}"
VERSION="${MEMY_VERSION:-$(date +%Y.%m.%d)}"
EXTRA_APPEND="${MEMY_ISO_EXTRA_APPEND:-}"

INSTALLER_SUITE="${INSTALLER_SUITE:-trixie}"
INSTALLER_MIRROR="${INSTALLER_MIRROR:-http://deb.debian.org/debian/}"
INSTALLER_COMPONENTS="${INSTALLER_COMPONENTS:-main}"
INSTALLER_KERNEL_PKG="${INSTALLER_KERNEL_PKG:-linux-image-amd64}"

if [ "${FAST:-0}" = 1 ]; then
    SQUASH_COMP=(-comp zstd -Xcompression-level 3 -b 256K)
else
    SQUASH_COMP=(-comp zstd -Xcompression-level 19 -b 512K)
fi
# i686 e retro precisam ser lidos pelo kernel 3.16 do instalador de 32 bits, que não conhece zstd: xz (ou gzip no FAST)
if [ "${FAST:-0}" = 1 ]; then SQUASH_COMP32=(-comp gzip -b 256K); else SQUASH_COMP32=(-comp xz -Xbcj x86 -b 256K); fi

[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
for c in debootstrap mksquashfs xorriso mke2fs extlinux gcc ld objcopy gzip truncate mount umount; do
    command -v "$c" >/dev/null || { echo "falta o comando: $c (veja as dependências no cabeçalho)" >&2; exit 1; }
done

SYSMOD=""
for d in /usr/lib/syslinux/modules/bios /usr/share/syslinux /usr/lib/syslinux; do
    [ -f "$d/ifcpu64.c32" ] && { SYSMOD="$d"; break; }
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
ISOLINUX_BIN=""; ISOHDPFX=""
for d in /usr/lib/ISOLINUX /usr/lib/syslinux; do
    [ -f "$d/isolinux.bin" ] && ISOLINUX_BIN="$d/isolinux.bin"
    [ -f "$d/isohdpfx.bin" ] && ISOHDPFX="$d/isohdpfx.bin"
done
[ -n "$ISOLINUX_BIN" ] && [ -n "$ISOHDPFX" ] || { echo "não achei isolinux.bin/isohdpfx.bin (apt install isolinux)" >&2; exit 1; }

# shellcheck source=lib/mkiso.sh
. "$HERE/lib/mkiso.sh"

PROFILES_PRESENT=()
for p in amd64 i686 retro; do
    if [ -d "$BUILD_DIR/rootfs-$p" ]; then PROFILES_PRESENT+=("$p"); else echo "!!! sem $BUILD_DIR/rootfs-$p: a ISO não terá o perfil $p"; fi
done
[ "${#PROFILES_PRESENT[@]}" -gt 0 ] || { echo "nenhum rootfs em $BUILD_DIR (rode o build-profile.sh)" >&2; exit 1; }

TREE="$BUILD_DIR/iso-tree"
IROOT="$BUILD_DIR/rootfs-installer"
mounted=0
cleanup() {
    set +e
    if [ "$mounted" = 1 ]; then for m in dev/pts dev sys proc; do umount -l "$IROOT/$m" 2>/dev/null; done; fi
    mountpoint -q "$BUILD_DIR/boot-mnt" && umount "$BUILD_DIR/boot-mnt"
    rm -f "$BUILD_DIR/memy-cpu.c32"
}
trap cleanup EXIT

rm -rf "$TREE"
mkdir -p "$TREE"/{isolinux,boot/grub,memy/installer}

# ---------------------------------------------------------------- 1. ambiente de instalação
sh_in() { chroot "$IROOT" /usr/bin/env -i HOME=/root LC_ALL=C DEBIAN_FRONTEND=noninteractive \
          PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin "$@"; }

if [ -d "$IROOT" ] && [ "${REBUILD_INSTALLER:-0}" != 1 ]; then
    echo ">>> ambiente de instalação já existe ($IROOT); reaproveitando (REBUILD_INSTALLER=1 para refazer)"
else
    echo ">>> construindo o ambiente de instalação ($INSTALLER_SUITE)"
    rm -rf "$IROOT"
    debootstrap --variant=minbase --components="$INSTALLER_COMPONENTS" --include=initramfs-tools \
        "$INSTALLER_SUITE" "$IROOT" "$INSTALLER_MIRROR"
    if [ -n "${INSTALLER_SOURCES:-}" ]; then
        printf '%s\n' "$INSTALLER_SOURCES" > "$IROOT/etc/apt/sources.list"
    else
        printf 'deb %s %s %s\n' "$INSTALLER_MIRROR" "$INSTALLER_SUITE" "${INSTALLER_COMPONENTS//,/ }" > "$IROOT/etc/apt/sources.list"
    fi
    rm -f "$IROOT"/etc/apt/sources.list.d/*.sources 2>/dev/null || true
    mount -t proc proc "$IROOT/proc"; mount -t sysfs sys "$IROOT/sys"
    mount --bind /dev "$IROOT/dev"; mount -t devpts devpts "$IROOT/dev/pts"
    mounted=1
    printf '#!/bin/sh\nexit 101\n' > "$IROOT/usr/sbin/policy-rc.d"; chmod +x "$IROOT/usr/sbin/policy-rc.d"
    mkdir -p "$IROOT/etc/initramfs-tools/conf.d"
    printf 'MODULES=most\n' > "$IROOT/etc/initramfs-tools/conf.d/memy-modules"
    sh_in apt-get update
    # shellcheck disable=SC2086
    sh_in apt-get install -y --no-install-recommends $INSTALLER_KERNEL_PKG live-boot systemd-sysv udev dbus kmod \
        util-linux e2fsprogs fdisk parted dosfstools rsync openssl kbd gzip nano less pciutils
    # login automático do root no tty1; o .bash_profile abre o instalador
    mkdir -p "$IROOT/etc/systemd/system/getty@tty1.service.d"
    cat > "$IROOT/etc/systemd/system/getty@tty1.service.d/memy-autologin.conf" <<'EOF'
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin root --noclear %I $TERM
EOF
    cat > "$IROOT/root/.bash_profile" <<'EOF'
if [ "$(tty)" = "/dev/tty1" ] && ! grep -q 'memy\.auto' /proc/cmdline; then
    /usr/local/sbin/memy-install
    echo
    echo "Para rodar o instalador de novo, digite: memy-install"
fi
EOF
    cat > "$IROOT/etc/systemd/system/memy-install-auto.service" <<'EOF'
[Unit]
Description=Memy Linux - instalacao automatica (somente testes)
ConditionKernelCommandLine=memy.auto

[Service]
Type=oneshot
ExecStart=/usr/local/sbin/memy-install --auto
StandardOutput=journal+console
StandardError=journal+console

[Install]
WantedBy=multi-user.target
EOF
    mkdir -p "$IROOT/etc/systemd/system/multi-user.target.wants"
    ln -sf /etc/systemd/system/memy-install-auto.service "$IROOT/etc/systemd/system/multi-user.target.wants/memy-install-auto.service"
    echo "memy-installer" > "$IROOT/etc/hostname"
    sh_in passwd -d root >/dev/null
    sh_in apt-get clean
    rm -f "$IROOT/usr/sbin/policy-rc.d"
    for m in dev/pts dev sys proc; do umount -l "$IROOT/$m" 2>/dev/null || true; done
    mounted=0
fi
install -m 0755 "$HERE/installer/memy-install" "$IROOT/usr/local/sbin/memy-install"
install -m 0755 "$HERE/installer/memy-engine"  "$IROOT/usr/local/sbin/memy-engine"

IK="$(find "$IROOT/boot" -maxdepth 1 -name 'vmlinuz-*' | sort -V | tail -1)"
[ -n "$IK" ] || { echo "o ambiente de instalação não tem kernel em $IROOT/boot" >&2; exit 1; }
IV="${IK##*/vmlinuz-}"
[ -f "$IROOT/boot/initrd.img-$IV" ] || { echo "falta initrd.img-$IV no ambiente de instalação" >&2; exit 1; }
cp "$IK" "$TREE/memy/installer/vmlinuz"
cp "$IROOT/boot/initrd.img-$IV" "$TREE/memy/installer/initrd.img"
echo ">>> kernel do instalador: $IV"

# ---------------------------------------------------------------- 2. squashfs
SQ_EXCL=(-wildcards -e 'var/cache/apt/archives/*.deb' 'var/lib/apt/lists/*' 'tmp/*' 'var/tmp/*' 'var/log/journal/*')
echo ">>> squashfs do instalador"
mksquashfs "$IROOT" "$TREE/memy/installer/filesystem.squashfs" -noappend -no-progress "${SQUASH_COMP[@]}" \
    "${SQ_EXCL[@]}" 'boot/vmlinuz*' 'boot/initrd.img*' >/dev/null
for p in "${PROFILES_PRESENT[@]}"; do
    echo ">>> squashfs do perfil $p"
    # o amd64 também é o live: o live-boot exige o nome filesystem.squashfs numa pasta própria (live-media-path)
    CC=("${SQUASH_COMP[@]}")
    case "$p" in
        amd64) mkdir -p "$TREE/memy/live";   OUTSQ="$TREE/memy/live/filesystem.squashfs" ;;
        retro) mkdir -p "$TREE/memy/live32"; OUTSQ="$TREE/memy/live32/filesystem.squashfs"; CC=("${SQUASH_COMP32[@]}") ;;   # o retro é também o instalador de 32 bits
        *)     OUTSQ="$TREE/memy/$p.squashfs"; CC=("${SQUASH_COMP32[@]}") ;;
    esac
    mksquashfs "$BUILD_DIR/rootfs-$p" "$OUTSQ" -noappend -no-progress "${CC[@]}" "${SQ_EXCL[@]}" >/dev/null
done

# ---------------------------------------------------------------- 3. partição /boot pronta (boot.img.gz)
echo ">>> imagem da partição /boot"
BOOT_IMG="$BUILD_DIR/boot.img"
rm -f "$BOOT_IMG"
truncate -s 480M "$BOOT_IMG"
mke2fs -q -F -t ext2 -L memy-boot "$BOOT_IMG"
mkdir -p "$BUILD_DIR/boot-mnt"
mount -o loop "$BOOT_IMG" "$BUILD_DIR/boot-mnt"
BM="$BUILD_DIR/boot-mnt"

# As regras de nome são as mesmas do make-disk.sh e do hook zz-memy-boot.
copy_kernels() {
    local prof="$1" src="$BUILD_DIR/rootfs-$1/boot" f ver K I
    [ -d "$src" ] || return 0
    mkdir -p "$BM/$prof"
    while read -r f; do
        ver="${f##*/vmlinuz-}"
        case "$prof:$ver" in
            i686:*-686-pae) K=vmlinuz-pae;   I=initrd-pae.img ;;
            i686:*-686)     K=vmlinuz-nopae; I=initrd-nopae.img ;;
            *)              K=vmlinuz;       I=initrd.img ;;
        esac
        cp "$f" "$BM/$prof/$K"
        if [ -f "$src/initrd.img-$ver" ]; then cp "$src/initrd.img-$ver" "$BM/$prof/$I"; else echo "!!! $prof: falta initrd.img-$ver" >&2; fi
        echo "    $prof: $ver -> $K"
    done < <(find "$src" -maxdepth 1 -name 'vmlinuz-*' | sort -V)
}
for p in amd64 i686 retro; do copy_kernels "$p"; done

# kernel e initrd do live (os do perfil amd64, que precisa ter o live-boot no initramfs)
LIVE_OK=0
if [ -f "$TREE/memy/live/filesystem.squashfs" ]; then
    LK="$(find "$BUILD_DIR/rootfs-amd64/boot" -maxdepth 1 -name 'vmlinuz-*' | sort -V | tail -1)"
    LV="${LK##*/vmlinuz-}"
    if [ -n "$LK" ] && [ -f "$BUILD_DIR/rootfs-amd64/boot/initrd.img-$LV" ]; then
        cp "$LK" "$TREE/memy/live/vmlinuz"
        cp "$BUILD_DIR/rootfs-amd64/boot/initrd.img-$LV" "$TREE/memy/live/initrd.img"
        LIVE_OK=1
        [ -d "$BUILD_DIR/rootfs-amd64/lib/live/boot" ] || echo "!!! o perfil amd64 não tem o live-boot: o live não vai montar o sistema (refaça o amd64 com o amd64.pkgs novo)" >&2
    else
        echo "!!! falta kernel/initrd no rootfs do amd64: a ISO sai sem o live" >&2
    fi
fi
# kernel e initrd do instalador de 32 bits (o perfil retro, kernel 586, iniciado em modo texto pelo live-boot)
LIVE32_OK=0
if [ -f "$TREE/memy/live32/filesystem.squashfs" ]; then
    RK="$(find "$BUILD_DIR/rootfs-retro/boot" -maxdepth 1 -name 'vmlinuz-*' | sort -V | tail -1)"
    RV="${RK##*/vmlinuz-}"
    if [ -n "$RK" ] && [ -f "$BUILD_DIR/rootfs-retro/boot/initrd.img-$RV" ]; then
        cp "$RK" "$TREE/memy/live32/vmlinuz"
        cp "$BUILD_DIR/rootfs-retro/boot/initrd.img-$RV" "$TREE/memy/live32/initrd.img"
        LIVE32_OK=1
        [ -d "$BUILD_DIR/rootfs-retro/lib/live/boot" ] || echo "!!! o perfil retro não tem o live-boot: o instalador de 32 bits não vai montar o sistema (refaça o retro com o retro.pkgs novo)" >&2
    else
        echo "!!! falta kernel/initrd no rootfs do retro: a ISO sai sem o instalador de 32 bits" >&2
    fi
fi
live_cfg() {   # live_cfg <arquivo>: preenche a entrada automática e remove os blocos de live que não existirem
    sed -i -e "s|@AUTO64@|$([ "$LIVE_OK" = 1 ] && echo live || echo install)|" \
           -e "s|@AUTO32@|$([ "$LIVE32_OK" = 1 ] && echo install32 || echo install)|" "$1"
    [ "$LIVE_OK" = 1 ]   || sed -i '/^#LIVE-BEGIN/,/^#LIVE-END/d' "$1"
    [ "$LIVE32_OK" = 1 ] || sed -i '/^#LIVE32-BEGIN/,/^#LIVE32-END/d' "$1"
}

mkdir -p "$BM/extlinux"
for m in ldlinux.c32 libcom32.c32 libutil.c32 menu.c32 ifcpu64.c32 chain.c32; do cp "$SYSMOD/$m" "$BM/extlinux/"; done
"$HERE/boot/build-memy-cpu.sh" "$SYSMOD" "$BUILD_DIR/memy-cpu.c32"
cp "$BUILD_DIR/memy-cpu.c32" "$BM/extlinux/memy-cpu.c32"
cp "$HERE/boot/extlinux.conf" "$BM/extlinux/extlinux.conf"
extlinux --install "$BM/extlinux"
sync
df -h "$BM" | tail -1
umount "$BM"
e2fsck -fn "$BOOT_IMG" >/dev/null
gzip -6 -c "$BOOT_IMG" > "$TREE/memy/boot.img.gz"
rm -f "$BOOT_IMG"
cp "$MBR" "$TREE/memy/mbr.bin"

# ---------------------------------------------------------------- 4. isolinux (BIOS)
cp "$ISOLINUX_BIN" "$TREE/isolinux/isolinux.bin"
for m in ldlinux.c32 libcom32.c32 libutil.c32 menu.c32 ifcpu64.c32; do cp "$SYSMOD/$m" "$TREE/isolinux/"; done
sed "s|@EXTRA@|$EXTRA_APPEND|g" "$HERE/boot/isolinux.cfg" > "$TREE/isolinux/isolinux.cfg"
live_cfg "$TREE/isolinux/isolinux.cfg"
cp "$ISOHDPFX" "$TREE/memy/isohdpfx.bin"
cp "$HERE/lib/mkiso.sh" "$TREE/memy/lib-mkiso.sh"
echo "$VERSION" > "$TREE/memy/VERSION"

# ---------------------------------------------------------------- 5. UEFI (opcional)
if command -v grub-mkstandalone >/dev/null && command -v mcopy >/dev/null && command -v mkfs.vfat >/dev/null; then
    echo ">>> UEFI (grub)"
    sed "s|@EXTRA@|$EXTRA_APPEND|g" "$HERE/boot/grub-iso.cfg" > "$TREE/boot/grub/grub.cfg"
    live_cfg "$TREE/boot/grub/grub.cfg"
    EMB="$BUILD_DIR/grub-embed.cfg"
    cat > "$EMB" <<'EOF'
search --no-floppy --file --set=root /memy/VERSION
configfile ($root)/boot/grub/grub.cfg
EOF
    grub-mkstandalone --format=x86_64-efi --output="$BUILD_DIR/bootx64.efi" --locales="" --fonts="" \
        --modules="part_gpt part_msdos fat iso9660 normal linux search search_fs_file configfile all_video" \
        "boot/grub/grub.cfg=$EMB"
    truncate -s 8M "$TREE/boot/grub/efi.img"
    mkfs.vfat -n MEMYEFI "$TREE/boot/grub/efi.img" >/dev/null
    mmd -i "$TREE/boot/grub/efi.img" ::EFI ::EFI/BOOT
    mcopy -i "$TREE/boot/grub/efi.img" "$BUILD_DIR/bootx64.efi" ::EFI/BOOT/BOOTX64.EFI
    rm -f "$BUILD_DIR/bootx64.efi" "$EMB"
else
    echo "!!! sem grub-mkstandalone/mtools/dosfstools: a ISO só vai bootar em BIOS/CSM"
fi

# ---------------------------------------------------------------- 6. ISO
cat > "$TREE/memy/LEIA-ME.txt" <<EOF
Memy Linux $VERSION
Grave esta ISO num pendrive (dd ou ferramenta de gravação) ou use um DVD e bote por ela. A primeira opção do menu abre o Memy Linux (amd64) ao vivo, com o ícone "Instalar o Memy Linux"; a segunda é o instalador de texto.
O disco de destino será apagado por inteiro. O instalador oferece os três perfis (amd64, i686, retro, boot por BIOS/CSM)
ou um perfil só; o amd64 sozinho boota em BIOS legacy e em UEFI (com o Secure Boot desligado).
EOF
echo ">>> montando a ISO: $OUT"
memy_mkiso "$TREE" "$OUT" "MEMY_LINUX"
( cd "$(dirname "$OUT")" && sha256sum "$(basename "$OUT")" > "$OUT.sha256" )
ls -lh "$OUT"
echo ">>> pronto. Perfis na ISO: ${PROFILES_PRESENT[*]}"
