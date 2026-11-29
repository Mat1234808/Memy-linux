/*
 * Instrução de entrada da fixture PE de demonstração.
 * .text começa no RVA 0x1000; o IAT de ExitProcess fica no RVA 0x2070.
 * O displacement RIP-relative é 0x2070 - (0x1000 + 11) = 0x1065.
 */
.intel_syntax noprefix
.text
.global demo_entry
demo_entry:
    mov ecx, 42
    jmp qword ptr [rip + 0x1065]
