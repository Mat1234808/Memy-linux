#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
# lib/mkiso.sh — função compartilhada pelo build-iso.sh e pelo memy-snapshot.
# Uso (depois de "source"):  memy_mkiso <arvore> <saida.iso> [volid]
#
# A árvore precisa conter: isolinux/isolinux.bin e memy/isohdpfx.bin.
# Se existir boot/grub/efi.img, a ISO também bota em UEFI (híbrida).

memy_mkiso() {
    local tree="$1" out="$2" vol="${3:-MEMY_LINUX}"
    [ -f "$tree/isolinux/isolinux.bin" ] || { echo "falta $tree/isolinux/isolinux.bin" >&2; return 1; }
    [ -f "$tree/memy/isohdpfx.bin" ]     || { echo "falta $tree/memy/isohdpfx.bin" >&2; return 1; }
    local args=(-as mkisofs -iso-level 3 -full-iso9660-filenames -volid "$vol"
                -isohybrid-mbr "$tree/memy/isohdpfx.bin"
                -c isolinux/boot.cat -b isolinux/isolinux.bin
                -no-emul-boot -boot-load-size 4 -boot-info-table)
    if [ -f "$tree/boot/grub/efi.img" ]; then
        args+=(-eltorito-alt-boot -e boot/grub/efi.img -no-emul-boot -isohybrid-gpt-basdat)
    fi
    xorriso "${args[@]}" -o "$out" "$tree"
}
