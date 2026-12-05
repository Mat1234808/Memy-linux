#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (C) 2026 Memy Linux contributors
set -eu

if [ "$#" -ne 2 ]; then
    echo "uso: $0 <diretorio-dos-modulos-syslinux> <saida.c32>" >&2
    exit 2
fi

SYSMOD=$1
OUTPUT=$2
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

for tool in gcc ld objcopy; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "falta a ferramenta: $tool" >&2
        exit 1
    }
done
[ -f "$SYSMOD/libcom32.c32" ] || {
    echo "nao achei $SYSMOD/libcom32.c32" >&2
    exit 1
}

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT HUP INT TERM

gcc -m32 -march=i386 -mpreferred-stack-boundary=2 -mregparm=3 \
    -Os -Wall -Wextra -Werror -fPIC -ffreestanding -fno-stack-protector -fno-asynchronous-unwind-tables \
    -fno-unwind-tables -nostdinc -D__COM32__ -c "$HERE/memy-cpu.c" \
    -o "$WORK/memy-cpu.o"

ld -m elf_i386 -shared --hash-style=gnu --as-needed \
    -T "$HERE/com32-elf-i386.ld" \
    -L "$SYSMOD" -o "$WORK/memy-cpu.elf" "$WORK/memy-cpu.o" \
    -l:libcom32.c32

mkdir -p "$(dirname -- "$OUTPUT")"
objcopy --strip-debug --strip-unneeded "$WORK/memy-cpu.elf" "$OUTPUT"
