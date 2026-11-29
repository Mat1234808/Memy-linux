# Memória de trabalho

Este arquivo registra o contexto e o progresso das tarefas neste repositório para facilitar a retomada entre conversas.

> **Nota de estado (29/11/2026):** os registros abaixo são cronológicos; entradas antigas descrevem
> o estado que existia naquele momento e podem ter sido superadas. O estado atual é: Memy Windows
> Etapas A–E implementadas; Etapa E é uma demonstração fixa, Linux x86-64, com feature opcional.
> Documentação técnica: [`../memy-windows/TDD.md`](../memy-windows/TDD.md). A memória contém
> histórico, não é especificação do produto.

## Como manter

- Ao concluir uma tarefa ou fazer uma mudança relevante, atualize este arquivo com o que foi feito, os arquivos afetados e o que falta.
- Registre também decisões e verificações executadas, sem guardar segredos, senhas ou dados pessoais.
- Preserve as anotações anteriores que ainda forem úteis; corrija informações que ficarem desatualizadas.
- No início de uma nova tarefa, consulte este arquivo e as instruções do repositório antes de continuar.

## Contexto do repositório

- O README descreve dois projetos independentes: Memy Linux e o componente experimental Memy Windows.
- O Memy Windows começa como protótipo de PE Loader x86-64 em Rust, com escopo e plano em `docs/memy-windows/TDD.md`.
- O estado verificado dos builds e do boot está no README principal; boot em hardware real ainda não foi comprovado.

## Registro de progresso

### 2026-11-29 — histórico cronológico

- Criado este arquivo por solicitação do usuário para manter memória de progresso entre tarefas.
- Antes da criação, `git status --short` já mostrava alterações em `README.md` e itens não rastreados em `components/` e `docs/`. Essas mudanças preexistentes não foram feitas nem inspecionadas em detalhe nesta tarefa.
- README lido novamente a pedido do usuário. O Memy Linux prevê um disco BIOS/MBR com três perfis Debian (`amd64`, `i686`, `retro`), `/boot` e dados compartilhados; o perfil retro é selecionado manualmente. O README lista limitações de testes, UEFI e diagnóstico.
- O Memy Windows é um projeto separado do build Linux: protótipo PE Loader x86-64 em Rust, com escopo no TDD e componente em `components/memy-windows/`.
- TDD e README do componente Memy Windows consultados para retomar o projeto. Antes da Etapa A, o TDD deixa três decisões em aberto: origem/licença das fixtures PE, edição do Rust e regras PE a implementar usando a especificação Microsoft como referência. As etapas A–D constroem parser, mapeamento de imagem, relocations e inspeção de imports/exports; execução de demonstração é Etapa E, separada.
- Opções para essas decisões foram apresentadas ao usuário: fixtures sintéticas próprias geradas nos testes (ou exemplos reais com licença/proveniência verificadas); Rust 2024 ou 2021; parser em subconjunto explícito e incremental ou cobertura mais ampla. Nenhuma opção foi escolhida ainda.
- O handoff histórico (agora arquivado como `HANDOFF-archive.md`) registra contexto mais amplo e sugeriu inspecionar o repositório antes de alterações. Seu plano de runtime/NT/virtualização não era implementação existente e não substitui o escopo incremental do TDD atual. A inspeção sugerida foi concluída naquela fase.
- Usuário aceitou a recomendação de começar com fixtures sintéticas geradas pelos testes. “Arquivos reais” foi esclarecido como executáveis PE completos (`.exe`/`.dll`) gerados por uma toolchain ou vindos de outro projeto, que adicionam casos mais variados e exigem origem/licença documentadas.
- Decisões confirmadas pelo usuário para o Memy Windows: usar a edição mais recente do Rust (Rust 2024) e avançar com escopo incremental; junto às fixtures sintéticas, as três escolhas prévias à Etapa A estão definidas.
- Inspeção read-only solicitada pelo HANDOFF: raiz do repositório e remoto Git foram conferidos; naquele momento, o projeto Cargo/loader ainda não existia. Esses dados descrevem o estado inicial e não o estado atual.
- Orientação inicial: ao trabalhar neste repositório, ler estas notas e acrescentar um resumo ao concluir cada tarefa relevante.
- Etapas A a D do Memy Windows: projeto Rust 2024, sem dependências externas. `parse_headers`, `map_image` e `apply_relocations` validam, mapeiam e relocam a imagem em buffers de dados. `inspect_imports_exports` lista módulos/imports por nome ou ordinal e exports por nome/ordinal/RVA ou forwarder, sem carregar DLLs nem resolver símbolos. Entradas PE são limitadas: imagem 256 MiB, relocations 1.000.000, coleções de inspeção 100.000 e strings 4096 bytes. A suíte tinha 29 testes sintéticos. `cargo fmt --check`, `cargo test --offline` e `cargo clippy --offline --all-targets -- -D warnings` passaram com Rust/Cargo 1.100.1. Naquele estágio, a execução PE ainda não existia e a Etapa E aguardava um harness isolado.
- Planejamento da Etapa E: a proposta usou uma fixture PE própria, stub local para `ExitProcess`, permissões W^X, seccomp/no_new_privs e limites de recursos. Esta proposta foi posteriormente aprovada, implementada e publicada (ver atualização abaixo).

### Estado atual — 29/11/2026

- Etapas A–D: parser PE x86-64, mapeamento em buffer, relocations `DIR64` e inspeção de imports/exports; 29 testes.
- Etapa E: runner opcional `demo-execution`, exclusivo de Linux x86-64; só executa fixture própria e fixa, em processo auxiliar. O import permitido é `kernel32.dll!ExitProcess`, ligado a um stub local que encerra o auxiliar com código 42. O runner aplica W^X, limites CPU/memória/core, `no_new_privs`, seccomp e timeout do processo pai. Não aceita PE externo e não é uma sandbox geral.
- Validação: `cargo test --offline` (29 testes), `cargo test --offline --features demo-execution` (29 testes do parser + 6 da demonstração), `cargo fmt --check` e `cargo clippy --offline --all-targets --all-features -- -D warnings` passaram com Rust/Cargo 1.100.1.
- Commit publicado: `99e8fe1` (`Add isolated PE execution demo`). Documentação técnica atualizada em `docs/memy-windows/TDD.md` e `components/memy-windows/README.md`.
- Organização: documentos de acompanhamento foram movidos para `docs/project-notes/`; não fazem parte do código ou da documentação de entrega do componente.

### Memy Linux — atualização após teste manual do usuário (29/11/2026)

- O usuário confirmou que os perfis amd64, i686 e retro iniciam no QEMU. No retro, a interface aparece, mas alguns assets visuais — incluindo o cursor — não aparecem. A causa ainda não está confirmada.
- Diagnóstico do rootfs retro: os cursores Adwaita estão presentes (`/usr/share/icons/Adwaita/cursors/left_ptr`) e os temas IceWM vêm em `icewm-common` (`win95`, `nice`, `motif` e outros); não é necessário o pacote separado `icewm-themes`, ausente do rootfs. Xsession mescla recursos de sistema em `/etc/X11/Xresources`, mas não havia configuração explícita para selecionar o cursor. Também não havia arquivo `/etc/X11/icewm/theme` para escolher o tema ativo.
- Correção preparada no overlay retro: definir `Xcursor.theme: Adwaita` em `/etc/X11/Xresources/90-memy-cursor`, selecionar `win95/default.theme` em `/etc/X11/icewm/theme` e remover `icewm-themes` da lista de pacotes. A seleção é baseada nos arquivos já instalados e no mecanismo de tema do IceWM. Ainda falta reconstruir o rootfs retro e iniciar o perfil para confirmar visualmente cursor e tema; o rootfs e a imagem existentes não foram alterados.
- As listas amd64 e i686 não têm navegador. `firefox-esr` existe nos pacotes Debian amd64/i386 ([Trixie](https://packages.debian.org/trixie/firefox-esr), [Bookworm](https://packages.debian.org/bookworm/firefox-esr)), mas não serve como recomendação automática para todo o parque: Firefox 32-bit exige SSE2, ausente em Pentium II, e o Trixie i386 só se destina a CPUs com SSE2 ([Mozilla: suporte Linux 32-bit](https://support.mozilla.org/en-US/kb/firefox-has-ended-support-32-bit-linux), [notas de versão do Trixie](https://www.debian.org/releases/trixie/release-notes.en.pdf)). Verificar o suporte e a segurança do pacote i386 mantido pelo Debian, além de RAM e tamanho, antes de adotar. A lista retro já contém Iceweasel/Netsurf/Dillo, mas Jessie encerrou LTS em 2020 e ELTS em 2025 ([ciclo de versões Debian](https://www.debian.org/releases/index.html)); navegadores de Jessie não devem ser recomendados para navegação geral segura.
- O usuário decidiu incluir uma suíte de escritório nos perfis amd64 e i686; `libreoffice` foi acrescentado a ambas as listas, que usam Trixie e Bookworm, respectivamente. O retro já inclui AbiWord e Gnumeric e permanece no conjunto leve antigo. A disponibilidade do pacote i386 Bookworm está confirmada, mas o espaço total das dependências e o desempenho ainda precisam ser avaliados num build; não foi reconstruído nenhum rootfs. A resposta do usuário sobre o mínimo de CPU do i686 ainda precisa esclarecer se quis dizer Pentium II (escopo documentado atual) ou Pentium original P5/586 (que não atende ao baseline i686/Bookworm).
- A meta nova do usuário é automatizar a escolha também para retro. Hoje `ifcpu64.c32` distingue long mode, PAE e fallback sem PAE; `ifcpu.c32` reconhece recursos como 64-bit, PAE, virtualização, múltiplos núcleos e hypervisor, mas não fornece uma escolha direta por família i586/i686 ([ifcpu64.c](https://kernel.googlesource.com/pub/scm/boot/syslinux/syslinux/+/refs/tags/syslinux-6.03/com32/modules/ifcpu64.c), [ifcpu.c](https://kernel.googlesource.com/pub/scm/boot/syslinux/syslinux/+/refs/tags/syslinux-6.03/com32/modules/ifcpu.c)). O manual documenta `SYSAPPEND 8` para acrescentar identificação de família/recursos (`CPU=...`) à linha de comando do kernel ([configuração Syslinux](https://kernel.googlesource.com/pub/scm/boot/syslinux/syslinux/+/refs/tags/syslinux-6.03/txt/syslinux.cfg.txt)); isso informa o kernel, mas não seleciona sozinho outro kernel antes do boot. Investigar detector próprio ou outro bootloader sem presumir compatibilidade com BIOS antiga.
- Próximos trabalhos: (1) reconstruir e conferir visualmente o cursor e o tema do retro; (2) definir uma lista de aplicativos por perfil, começando por navegador no amd64 e investigando uma opção compatível com os limites de CPU do i686; avaliar explicitamente o limite de segurança do Jessie; (3) projetar e testar o seletor de CPU para amd64, i686 PAE, i686 sem PAE e retro. Não gerar rootfs nem disco até decidir a lista e autorizar a reconstrução.
