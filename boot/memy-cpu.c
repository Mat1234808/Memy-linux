/* SPDX-License-Identifier: GPL-2.0-or-later */
/* Copyright (C) 2026 Memy Linux contributors */
/*
 * Memy automatic CPU profile selector for Syslinux COM32.
 * The module is compiled as 32-bit i386 code and runs before any Linux kernel.
 */

typedef unsigned int u32;

extern int printf(const char *format, ...);
extern int syslinux_run_command(const char *command);

static int cpuid_available(void)
{
    u32 original;
    u32 changed;
    u32 observed;

    __asm__ volatile ("pushfl; popl %0" : "=r" (original) : : "cc");
    changed = original ^ (1U << 21);
    __asm__ volatile ("pushl %0; popfl" : : "r" (changed) : "cc", "memory");
    __asm__ volatile ("pushfl; popl %0" : "=r" (observed) : : "cc");
    __asm__ volatile ("pushl %0; popfl" : : "r" (original) : "cc", "memory");

    return ((original ^ observed) & (1U << 21)) != 0;
}

static void cpuid(u32 leaf, u32 *eax, u32 *ebx, u32 *ecx, u32 *edx)
{
    __asm__ volatile ("cpuid"
                      : "=a" (*eax), "=b" (*ebx), "=c" (*ecx), "=d" (*edx)
                      : "a" (leaf), "c" (0));
}

static int select_profile(void)
{
    u32 eax, ebx, ecx, edx;
    u32 max_basic;
    u32 max_extended;
    u32 family;
    int has_pae;
    int has_tsc;
    int has_long_mode = 0;

    if (!cpuid_available()) {
        printf("Memy: CPUID indisponivel; pressione uma tecla para abrir o menu manual.\n");
        return -1;
    }

    cpuid(0, &max_basic, &ebx, &ecx, &edx);
    if (max_basic < 1) {
        printf("Memy: CPU sem informacoes de identificacao; selecione o perfil manualmente.\n");
        return -1;
    }

    cpuid(1, &eax, &ebx, &ecx, &edx);
    family = (eax >> 8) & 0x0f;
    if (family == 0x0f)
        family += (eax >> 20) & 0xff;

    has_tsc = (edx & (1U << 4)) != 0;
    has_pae = (edx & (1U << 6)) != 0;

    cpuid(0x80000000U, &max_extended, &ebx, &ecx, &edx);
    if (max_extended >= 0x80000001U) {
        cpuid(0x80000001U, &eax, &ebx, &ecx, &edx);
        has_long_mode = (edx & (1U << 29)) != 0;
    }

    if (has_long_mode) {
        printf("Memy: CPU 64-bit detectada; iniciando amd64.\n");
        return syslinux_run_command("amd64");
    }

    if (family >= 6) {
        if (has_pae) {
            printf("Memy: CPU i686 com PAE; iniciando o perfil 32-bit PAE.\n");
            return syslinux_run_command("i686-pae");
        }

        printf("Memy: CPU i686 sem PAE; iniciando o perfil 32-bit sem PAE.\n");
        return syslinux_run_command("i686");
    }

    if (family == 5 && has_tsc) {
        printf("Memy: CPU Pentium-class com TSC; iniciando o perfil retro.\n");
        return syslinux_run_command("retro");
    }

    printf("Memy: CPU nao compativel com deteccao automatica; pressione uma tecla para abrir o menu manual.\n");
    return -1;
}

int main(void)
{
    return select_profile();
}
