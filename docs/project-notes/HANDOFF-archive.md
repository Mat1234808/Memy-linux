# HANDOFF — MEMY LINUX + MEMY WINDOWS
**Data:** 29/11/2026
**Objetivo:** Transferir o desenvolvimento para o OpenAI Codex sem perder o contexto técnico e as decisões anteriores.

> **Arquivo histórico:** este handoff foi escrito antes da implementação do PE Loader e não deve
> ser usado como estado atual nem como plano aprovado. O estado vigente está em
> [`../memy-windows/TDD.md`](../memy-windows/TDD.md) e nos READMEs do repositório. Desde então,
> as Etapas A–E do protótipo foram implementadas; a Etapa E executa apenas uma fixture fixa em um
> auxiliar Linux x86-64. O material abaixo foi preservado como contexto histórico.

---

# 1. Visão geral

O trabalho envolve dois componentes relacionados:

- **Memy Linux:** distribuição Linux portátil, baseada em Debian, com diferentes perfis de hardware.
- **Memy Windows:** projeto de compatibilidade para executar programas e jogos Windows diretamente no ambiente Linux, com uma arquitetura híbrida e possibilidade de um subsistema NT separado.

A decisão atual é manter ambos dentro de **um único repositório GitHub**, evitando criar um segundo repositório nesta fase.

O Memy Windows será um componente modular do Memy Linux, mas seu desenvolvimento não deverá ficar acoplado à compilação ou à inicialização da distribuição.

# 2. Memy Linux

## 2.1 Objetivo

Desenvolver uma distribuição Linux portátil, instalada em um SSD ou HDD que possa ser conectado a diferentes computadores.

No processo de inicialização, o sistema deverá identificar o hardware disponível e selecionar o perfil mais apropriado.

O objetivo de longo prazo é oferecer uma ISO instalável para terceiros.

A compatibilidade ampla é uma meta de projeto, não uma garantia de funcionamento em qualquer computador.

## 2.2 Arquitetura atual

Existem três perfis:

| Perfil | Sistema-base | Arquitetura | Kernel |
|---|---|---|---|
| amd64 | Debian 13 Trixie | 64 bits | 6.12 |
| i686 | Debian 12 Bookworm | 32 bits | 6.1 |
| retro | Debian 8 Jessie | 32 bits | 3.16 |

O perfil retro começa em Pentium i586 com TSC. Não há suporte planejado para 386 ou 486.

A escolha de Jessie ocorreu porque o Debian renomeou o antigo flavour 486 para 586.

## 2.3 Particionamento

O esquema atual utiliza MBR/MS-DOS para compatibilidade com BIOS antigas:

1. `memy-boot`: 480 MiB, ext2.
2. `root-amd64`: 10 GiB, ext4.
3. `root-i686`: 6 GiB, ext4.
4. Partição estendida.
5. `root-retro`: 4 GiB, ext4.
6. `dados`: espaço restante, ext4.

O ext4 precisa ser criado com opções compatíveis com kernels antigos:

`-O ^metadata_csum,^64bit,^orphan_file`

A partição compartilhada `/dados` contém documentos, imagens, músicas, vídeos e downloads.

Cada perfil possui seu próprio sistema e home, com os diretórios compartilhados montados por bind mounts.

## 2.4 Inicialização e detecção

- Extlinux é utilizado no boot.
- `ifcpu64.c32` seleciona amd64 quando disponível e recorre ao i686.
- O perfil retro precisa ser selecionado manualmente.
- Existe um mecanismo de detecção de hardware que escolhe Cinnamon ou XFCE.
- O XFCE é utilizado em máquinas mais limitadas.
- zram é configurado com compressão zstd e limite de 50%.

Ainda existem questões não resolvidas sobre a detecção de i586 versus i686, o custo de zram em CPUs lentas e a RAM mínima de cada perfil.

## 2.5 Estado dos testes

- Os três perfis foram compilados.
- O perfil amd64 inicializou no QEMU.
- Os perfis i686 e retro ainda precisam de testes.
- O disco de 32 GiB foi criado.
- O funcionamento em BIOS antiga real ainda não foi comprovado.
- Algumas medições anteriores de desempenho foram inválidas por possível ausência de KVM.

O ambiente de desenvolvimento descrito naquele momento tinha recursos limitados. Manter builds e
testes leves continua sendo uma orientação útil; detalhes específicos da máquina foram omitidos
nesta cópia pública.

## 2.6 Pendências

1. Verificar o estado do Git e a conexão com o GitHub.
2. Confirmar o funcionamento do clipboard no QEMU.
3. Repetir testes do amd64 com KVM.
4. Testar os perfis i686 e retro.
5. Definir melhor as variantes de ambiente gráfico.
6. Investigar os requisitos mínimos de RAM e CPU.
7. Desenvolver futuramente a ISO instalável.

# 3. Memy Windows

## 3.1 Objetivo

Criar uma camada de compatibilidade capaz de executar programas e jogos Windows no Memy Linux.

A ambição inicial era alcançar compatibilidade com aplicações complexas e jogos que utilizam sistemas anticheat. Isso não é uma promessa nem amplia o escopo aprovado no TDD atual.

O projeto não pretende depender obrigatoriamente do Wine ou do Proton.

Isso não significa que bibliotecas e projetos de código aberto existentes estejam proibidos. Reutilização poderá ser avaliada individualmente, respeitando licenças e compatibilidade arquitetural.

## 3.2 Anticheats e segurança

Um objetivo importante é investigar a possibilidade de executar jogos com sistemas como:

- Easy Anti-Cheat.
- BattlEye.
- Riot Vanguard.
- FACEIT Anti-Cheat.

O projeto deve preservar os executáveis e mecanismos originais de segurança.

Restrições explícitas:

- Não desenvolver cheats.
- Não adulterar anticheats.
- Não falsificar atestados de segurança.
- Não ocultar deliberadamente ambientes virtualizados.
- Não contornar mecanismos de integridade.
- Não prometer compatibilidade universal.

É necessário distinguir compatibilidade técnica de suporte oficial dos desenvolvedores.

Um jogo poderá funcionar tecnicamente e ainda assim ser bloqueado por sua política de suporte.

## 3.3 Arquitetura escolhida

Foi escolhida uma arquitetura híbrida, com possibilidade de um subsistema NT separado.

Conceito:

- Linux permanece como sistema operacional principal.
- O projeto implementa componentes de compatibilidade Windows.
- Aplicações Windows são executadas por meio de um runtime próprio.
- Componentes que dependam de comportamentos mais específicos do NT poderão utilizar um subsistema separado.
- KVM poderá ser utilizado experimentalmente para testar esse subsistema.

A arquitetura ainda não está detalhada o suficiente para começar a implementar todos os componentes.

## 3.4 Componentes previstos

**Windows User Runtime**
- PE Loader.
- Win32.
- NT APIs.
- Processos.
- Memória.
- Threads.
- COM.
- .NET, futuramente.

**Windows Game Runtime**
- DirectX 9.
- DirectX 11.
- DirectX 12.
- DXGI.
- Vulkan.
- XInput.
- DirectInput.
- WASAPI.

**NT Compatibility Subsystem**
- Object Manager.
- Process Manager.
- Memory Manager.
- I/O Manager.
- Security.
- Driver Model.

**Virtualização**
- Integração com KVM.
- Comunicação entre Linux e o subsistema NT.
- Compartilhamento controlado de recursos.

Drivers Windows de kernel não devem ser tratados como módulos Linux comuns. A compatibilidade exige reproduzir interfaces e comportamentos específicos do NT, além de considerar WDM, KMDF, IRPs, objetos, memória e sincronização.

# 4. Organização do repositório

Foi decidido que os dois projetos permanecerão no mesmo repositório GitHub.

A estrutura proposta é:

```text
memy-linux/
├── boot/
├── build/
├── profiles/
├── overlay/
├── scripts/
│
├── components/
│   └── memy-windows/
│       ├── loader/
│       │   ├── pe32/
│       │   ├── pe64/
│       │   └── imports/
│       ├── runtime/
│       │   ├── win32/
│       │   ├── ntdll/
│       │   ├── kernelbase/
│       │   ├── process/
│       │   ├── memory/
│       │   └── synchronization/
│       ├── graphics/
│       │   ├── dxgi/
│       │   ├── d3d9/
│       │   ├── d3d11/
│       │   ├── d3d12/
│       │   └── vulkan/
│       ├── devices/
│       │   ├── input/
│       │   ├── audio/
│       │   └── storage/
│       ├── nt-subsystem/
│       ├── virtualization/
│       ├── tests/
│       └── README.md
│
├── docs/
│   ├── memy-linux/
│   └── memy-windows/
│       └── TDD.md
│
├── build-profile.sh
├── make-disk.sh
└── README.md
```

Essa é uma estrutura proposta, não uma estrutura já criada.

O Codex deve primeiro inspecionar o repositório real e adaptar a organização àquilo que já existe.

# 5. Primeiro objetivo técnico do Memy Windows

O primeiro componente a ser desenvolvido será um **PE Loader x86-64**.

O PE (Portable Executable) é o formato utilizado por executáveis e bibliotecas do Windows.

O protótipo deverá evoluir gradualmente:

1. Ler e validar cabeçalhos PE.
2. Identificar arquitetura e características do executável.
3. Interpretar seções.
4. Mapear seções na memória de um processo de teste.
5. Tratar relocations.
6. Identificar imports e exports.
7. Preparar a execução de um executável de terminal extremamente simples.
8. Desenvolver testes automatizados para cada etapa.

Não começar implementando DirectX, anticheats ou drivers.

O primeiro objetivo é demonstrar que o projeto consegue interpretar e carregar corretamente um executável PE x86-64 simples.

# 6. Organização do desenvolvimento

O Memy Windows deve ter desenvolvimento independente dentro do repositório.

Isso significa:

- Não adicionar suas dependências automaticamente aos três perfis Linux.
- Não alterar o boot do Memy Linux para acomodar o componente.
- Não misturar bibliotecas Windows com os scripts centrais da distribuição.
- Manter testes próprios.
- Manter documentação própria.
- Permitir compilação e testes independentes.
- Planejar integração por pacotes somente quando houver componentes suficientemente maduros.

A presença do código no mesmo repositório não significa que ele precise estar instalado na distribuição.

# 7. Ambiente de desenvolvimento

O ambiente de desenvolvimento descrito naquele momento tinha recursos limitados. Manter builds e
testes leves continua sendo uma orientação útil; detalhes específicos da máquina foram omitidos
nesta cópia pública.

# 8. Próximas ações

## Prioridade imediata

Antes de qualquer alteração:

1. Abrir o repositório existente.
2. Executar `pwd`.
3. Executar `git status`.
4. Executar `git remote -v`.
5. Inspecionar a estrutura de diretórios.
6. Identificar arquivos não commitados e alterações anteriores.
7. Confirmar que o repositório corresponde ao Memy Linux atual.

Não executar `git reset`, `git clean`, `git checkout`, `git restore` ou comandos destrutivos sem autorização explícita.

## Depois da inspeção

1. Apresentar uma proposta de estrutura adaptada ao repositório real.
2. Criar `components/memy-windows/`.
3. Criar `docs/memy-windows/`.
4. Escrever o TDD v1.0.
5. Revisar a arquitetura antes de começar a implementação.
6. Desenvolver o primeiro protótipo PE Loader x86-64.

# 9. Instruções para o Codex

Atue como engenheiro de software e arquiteto de sistemas Linux/Windows.

Não presuma que decisões ainda não tomadas já foram definidas.

Não invente arquivos, diretórios, funcionalidades ou testes existentes.

Antes de modificar o repositório:

- Inspecione o estado atual.
- Explique o que pretende alterar.
- Identifique riscos.
- Aguarde autorização para alterações estruturais relevantes.

Ao modificar código:

- Preserve funcionalidades existentes.
- Evite alterações desnecessárias.
- Prefira implementações modulares.
- Escreva testes.
- Explique as decisões técnicas.
- Considere o hardware limitado.

O usuário é iniciante em programação e precisa de instruções claras, progressivas e tecnicamente justificadas.

Não simplifique a arquitetura a ponto de esconder limitações reais.

O objetivo é construir um projeto tecnicamente sério, mesmo que seu desenvolvimento seja gradual.

**Primeira tarefa originalmente solicitada:** inspecionar o repositório e apresentar um relatório
sem alterar arquivos. Essa etapa histórica já foi concluída.
