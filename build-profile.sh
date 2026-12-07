#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
# build-profile.sh — monta o sistema de arquivos (rootfs) de UM perfil com debootstrap.
#
# Normalmente você roda ./build.sh (o ponto de entrada); este script constrói UM perfil.
#
# Uso:   sudo ./build-profile.sh <amd64|i686|retro>
# Saída: build/rootfs-<perfil>/
#
# Variáveis opcionais:
#   FORCE=1 (padrão)  apaga e refaz um rootfs que já existe
#   FORCE=0           aborta se o rootfs já existir
#   MEMY_USER=user   nome do usuário de fábrica (o instalador pode renomear: /etc/memy/user guarda o nome)
#   MEMY_PASS=memy   senha de fábrica (o instalador da ISO a troca; em make-disk.sh ela continua valendo)
#   MEMY_TZ=America/Sao_Paulo   MEMY_LOCALE=pt_BR.UTF-8   MEMY_KBD=br
#   BUILD_DIR=...    onde guardar os rootfs (padrão: ./build.sh)
#
# Pacotes que não existirem na release são pulados e listados em
# build/missing-<perfil>.txt (as listas não foram validadas contra os repositórios).

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PROFILE="${1:-}"
case "$PROFILE" in amd64|i686|retro) ;; *) echo "uso: $0 <amd64|i686|retro>" >&2; exit 2 ;; esac
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
command -v debootstrap >/dev/null || { echo "instale o debootstrap" >&2; exit 1; }

# shellcheck source=/dev/null
. "$HERE/profiles/$PROFILE.conf"

MEMY_USER="${MEMY_USER:-user}"
MEMY_PASS="${MEMY_PASS:-memy}"
MEMY_TZ="${MEMY_TZ:-America/Sao_Paulo}"
MEMY_LOCALE="${MEMY_LOCALE:-pt_BR.UTF-8}"
MEMY_KBD="${MEMY_KBD:-br}"
BUILD_DIR="${BUILD_DIR:-$HERE/build}"
ROOT="$BUILD_DIR/rootfs-$PROFILE"
MISSING="$BUILD_DIR/missing-$PROFILE.txt"

mkdir -p "$BUILD_DIR"
if [ -e "$ROOT" ]; then
    [ "${FORCE:-1}" = 1 ] || { echo "$ROOT já existe (FORCE diferente de 1 impede a substituição)" >&2; exit 1; }
    rm -rf "$ROOT"
fi
: > "$MISSING"

sh_in() { chroot "$ROOT" /usr/bin/env -i HOME=/root LC_ALL=C DEBIAN_FRONTEND=noninteractive \
          PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin "$@"; }

mounted=0
cleanup() {
    if [ "$mounted" = 1 ]; then
        for m in dev/pts dev sys proc; do umount -l "$ROOT/$m" 2>/dev/null || true; done
    fi
    rm -f "$ROOT/usr/sbin/policy-rc.d" 2>/dev/null || true
}
trap cleanup EXIT

# ---------------------------------------------------------------- 1. debootstrap
SCRIPT_ARG=""
if [ ! -e "/usr/share/debootstrap/scripts/$SUITE" ]; then
    echo ">>> debootstrap não tem script para '$SUITE'; usando o script 'sid'"
    SCRIPT_ARG="/usr/share/debootstrap/scripts/sid"
fi

echo ">>> [$PROFILE] debootstrap $SUITE ($ARCH)"
# shellcheck disable=SC2086
debootstrap --arch="$ARCH" --variant=minbase --components="${COMPONENTS// /,}" \
    --include=initramfs-tools $DEBOOTSTRAP_OPTS \
    "$SUITE" "$ROOT" "$MIRROR" $SCRIPT_ARG

# ---------------------------------------------------------------- 2. apt e montagens
printf '%s\n' "$SOURCES_LIST" > "$ROOT/etc/apt/sources.list"
rm -f "$ROOT"/etc/apt/sources.list.d/*.sources 2>/dev/null || true

mount -t proc proc "$ROOT/proc"
mount -t sysfs sys "$ROOT/sys"
mount --bind /dev "$ROOT/dev"
mount -t devpts devpts "$ROOT/dev/pts"
mounted=1

# Steam no amd64 precisa das bibliotecas i386 para executar jogos e partes do cliente.
# Habilitamos multiarch apenas neste perfil; o perfil i686 já é nativamente 32-bit.
if [ "$PROFILE" = amd64 ]; then
    sh_in dpkg --add-architecture i386
fi

printf '#!/bin/sh\nexit 101\n' > "$ROOT/usr/sbin/policy-rc.d"
chmod +x "$ROOT/usr/sbin/policy-rc.d"

# initramfs genérico (a mesma imagem precisa bootar em hardwares diferentes)
mkdir -p "$ROOT/etc/initramfs-tools/conf.d"
printf 'MODULES=most\n' > "$ROOT/etc/initramfs-tools/conf.d/memy-modules"
printf 'RESUME=none\n'  > "$ROOT/etc/initramfs-tools/conf.d/memy-resume"

echo "$PROFILE" > "$ROOT/etc/memy-profile"

# ---------------------------------------------------------------- 3. pacotes
# shellcheck disable=SC2206  # APT_OPTS precisa ser separada em palavras
APT_INSTALL=(apt-get install -y --no-install-recommends $APT_OPTS -o Dpkg::Options::=--force-confold)

echo ">>> [$PROFILE] apt update"
# shellcheck disable=SC2086
sh_in apt-get update $APT_OPTS

echo ">>> [$PROFILE] kernel: $KERNEL_PKGS"
# shellcheck disable=SC2086
sh_in "${APT_INSTALL[@]}" ${KERNEL_TARGET:+-t "$KERNEL_TARGET"} $KERNEL_PKGS

# base obrigatória do sistema instalado (além das listas do projeto)
BASE_EXTRA="systemd-sysv udev dbus kmod console-setup keyboard-configuration"

PKGS="$(grep -vE '^\s*(#|$)' "$HERE/profiles/$PROFILE.pkgs" | sort -u | tr '\n' ' ')"
echo ">>> [$PROFILE] pacotes (lista inteira de uma vez)"
# shellcheck disable=SC2086
if ! sh_in "${APT_INSTALL[@]}" $BASE_EXTRA $PKGS; then
    echo ">>> [$PROFILE] falhou em bloco; tentando pacote por pacote (faltantes vão para $MISSING)"
    for p in $BASE_EXTRA $PKGS; do
        if ! sh_in "${APT_INSTALL[@]}" "$p" >/dev/null 2>&1; then
            echo "$p" >> "$MISSING"
            echo "    faltando: $p"
        fi
    done
fi

# ---------------------------------------------------------------- 4. overlays
echo ">>> [$PROFILE] overlays"
cp -a "$HERE/overlay/common/." "$ROOT/"
cp -a "$HERE/overlay/$PROFILE/." "$ROOT/"

# serviço de detecção de hardware e alvo gráfico
mkdir -p "$ROOT/etc/systemd/system/graphical.target.wants"
ln -sf /etc/systemd/system/ethereum-hw-profile.service \
       "$ROOT/etc/systemd/system/graphical.target.wants/ethereum-hw-profile.service"
ln -sf /lib/systemd/system/graphical.target "$ROOT/etc/systemd/system/default.target"

# ---------------------------------------------------------------- 5. sistema
echo "memy" > "$ROOT/etc/hostname"
printf '127.0.0.1\tlocalhost\n127.0.1.1\tmemy\n' > "$ROOT/etc/hosts"

if [ -f "$ROOT/etc/locale.gen" ]; then
    sed -i "s/^# *\(${MEMY_LOCALE} \)/\1/" "$ROOT/etc/locale.gen"
    grep -q "^${MEMY_LOCALE} " "$ROOT/etc/locale.gen" || echo "${MEMY_LOCALE} UTF-8" >> "$ROOT/etc/locale.gen"
    sh_in locale-gen >/dev/null 2>&1 || echo "    aviso: locale-gen falhou"
    printf 'LANG=%s\n' "$MEMY_LOCALE" > "$ROOT/etc/default/locale"
fi

ln -sf "/usr/share/zoneinfo/$MEMY_TZ" "$ROOT/etc/localtime"
echo "$MEMY_TZ" > "$ROOT/etc/timezone"
printf 'XKBMODEL="pc105"\nXKBLAYOUT="%s"\nXKBVARIANT=""\nXKBOPTIONS=""\nBACKSPACE="guess"\n' "$MEMY_KBD" \
    > "$ROOT/etc/default/keyboard"

# usuário (UID 1000 igual em todos os perfis, para os donos dos arquivos baterem)
GROUPS_WANTED="sudo audio video plugdev netdev cdrom dip"
GROUPS_OK=""
for g in $GROUPS_WANTED; do
    grep -q "^$g:" "$ROOT/etc/group" && GROUPS_OK="${GROUPS_OK:+$GROUPS_OK,}$g"
done
sh_in useradd -m -u 1000 -s /bin/bash ${GROUPS_OK:+-G "$GROUPS_OK"} "$MEMY_USER"
echo "$MEMY_USER:$MEMY_PASS" | sh_in chpasswd
sh_in passwd -l root >/dev/null
mkdir -p "$ROOT/etc/memy" && printf '%s\n' "$MEMY_USER" > "$ROOT/etc/memy/user" && : > "$ROOT/etc/memy/autologin"   # o memy-install remove, salvo se a pessoa pedir autologin
if [ "$PROFILE" = retro ]; then   # o retro é também o instalador de 32 bits (modo texto)
    install -m 0755 "$HERE/installer/memy-install" "$ROOT/usr/local/sbin/memy-install"
    install -m 0755 "$HERE/installer/memy-engine"  "$ROOT/usr/local/sbin/memy-engine"
    sh_in systemctl enable memy-installer.service >/dev/null 2>&1 || echo "!!! não consegui habilitar o memy-installer.service" >&2
fi
if [ "$PROFILE" = amd64 ]; then   # o amd64 é também o live: leva o instalador e o serviço que prepara a sessão live
    install -m 0755 "$HERE/installer/memy-install" "$ROOT/usr/local/sbin/memy-install"
    install -m 0755 "$HERE/installer/memy-engine"  "$ROOT/usr/local/sbin/memy-engine"
    install -m 0755 "$HERE/installer/memy-install-gui" "$ROOT/usr/local/sbin/memy-install-gui"
    sh_in systemctl enable memy-live-setup.service >/dev/null 2>&1 || echo "!!! não consegui habilitar o memy-live-setup.service" >&2
fi

# pastas de usuário; serão pontos de montagem (bind) da partição /dados
for d in Documentos Imagens "Música" "Vídeos" Downloads; do
    mkdir -p "$ROOT/home/$MEMY_USER/$d"
done
sh_in chown -R 1000:1000 "/home/$MEMY_USER"

# fstab (por LABEL; os rótulos são criados pelo make-disk.sh)
mkdir -p "$ROOT/boot/memy" "$ROOT/dados"
[ "$PROFILE" = amd64 ] && mkdir -p "$ROOT/boot/grub"
H="/home/$MEMY_USER"
cat > "$ROOT/etc/fstab" <<EOF
# <fs>                 <ponto>          <tipo> <opções>                          <dump> <pass>
LABEL=root-$PROFILE    /                ext4   defaults,noatime,errors=remount-ro 0      1
LABEL=memy-boot        /boot/memy       ext2   defaults,noatime                   0      2
LABEL=dados            /dados           ext4   defaults,noatime,nofail            0      2
/dados/Documentos      $H/Documentos    none   bind,nofail                        0      0
/dados/Imagens         $H/Imagens       none   bind,nofail                        0      0
/dados/Musica          $H/Música        none   bind,nofail                        0      0
/dados/Videos          $H/Vídeos        none   bind,nofail                        0      0
/dados/Downloads       $H/Downloads     none   bind,nofail                        0      0
EOF

# ---------------------------------------------------------------- 6. limpeza
sh_in apt-get clean || true
rm -f "$ROOT/usr/sbin/policy-rc.d" "$ROOT/etc/machine-id" "$ROOT/etc/resolv.conf"
: > "$ROOT/etc/machine-id"
find "$ROOT/var/log" -type f -exec truncate -s 0 {} + 2>/dev/null || true

echo
echo ">>> [$PROFILE] pronto: $ROOT"
if [ -s "$MISSING" ]; then
    echo ">>> pacotes que NÃO foram instalados (veja $MISSING):"
    sed 's/^/      /' "$MISSING"
fi
echo ">>> usuário: $MEMY_USER   senha: $MEMY_PASS   (troque a senha)"
