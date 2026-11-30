# Memória de trabalho

Este arquivo registra o contexto e o progresso das tarefas neste repositório para facilitar a retomada entre conversas.

> **Nota de estado (29/11/2026):** os registros abaixo são cronológicos; entradas antigas descrevem
> o estado que existia naquele momento e podem ter sido superadas. O estado atual é: Memy Windows
> Etapas A–E e G implementadas; execução permanece limitada a fixtures de demonstração em Linux x86-64, com feature opcional.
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
- Etapa E/G: runner opcional `demo-execution`, exclusivo de Linux x86-64; só executa fixtures próprias e fixas, em processo auxiliar. Resolve `GetStdHandle`, `WriteFile` e `ExitProcess` para os RVAs de IAT indicados nos descritores PE. A segunda fixture importa APIs em ordem diferente e obtém essas funções via `LoadLibraryA`/`GetProcAddress` simulados. Ambas imprimem mensagem e retornam código 42. O runner aplica W^X, limites CPU/memória/core, `no_new_privs`, seccomp restrito a `write` em stdout/stderr e `exit_group`, e timeout do processo pai. Não aceita PE externo e não é uma sandbox geral.
- Validação mais recente: `cargo fmt --check`, `cargo test --offline --features demo-execution -- --test-threads=1` (29 testes do parser, 2 unitários do runner e 7 testes de integração da demonstração) e Clippy passam.
- Commit publicado: `99e8fe1` (`Add isolated PE execution demo`). Documentação técnica atualizada em `docs/memy-windows/TDD.md` e `components/memy-windows/README.md`.
- Organização: documentos de acompanhamento foram movidos para `docs/project-notes/`; não fazem parte do código ou da documentação de entrega do componente.

### Memy Linux — atualização após teste manual do usuário (29/11/2026)

- O usuário confirmou que os perfis amd64, i686 e retro iniciam no QEMU. No retro, a interface aparece, mas alguns assets visuais — incluindo o cursor — não aparecem. A causa ainda não está confirmada.
- Diagnóstico do rootfs retro: os cursores Adwaita estão presentes (`/usr/share/icons/Adwaita/cursors/left_ptr`) e os temas IceWM vêm em `icewm-common` (`win95`, `nice`, `motif` e outros); não é necessário o pacote separado `icewm-themes`, ausente do rootfs. Xsession mescla recursos de sistema em `/etc/X11/Xresources`, mas não havia configuração explícita para selecionar o cursor. Também não havia arquivo `/etc/X11/icewm/theme` para escolher o tema ativo.
- Correção preparada no overlay retro: definir `Xcursor.theme: Adwaita` em `/etc/X11/Xresources/90-memy-cursor`, selecionar `win95/default.theme` em `/etc/X11/icewm/theme` e remover `icewm-themes` da lista de pacotes. A seleção é baseada nos arquivos já instalados e no mecanismo de tema do IceWM. Ainda falta reconstruir o rootfs retro e iniciar o perfil para confirmar visualmente cursor e tema; o rootfs e a imagem existentes não foram alterados.
- As listas amd64 e i686 não têm navegador. `firefox-esr` existe nos pacotes Debian amd64/i386 ([Trixie](https://packages.debian.org/trixie/firefox-esr), [Bookworm](https://packages.debian.org/bookworm/firefox-esr)), mas não serve como recomendação automática para todo o parque: Firefox 32-bit exige SSE2, ausente em Pentium II, e o Trixie i386 só se destina a CPUs com SSE2 ([Mozilla: suporte Linux 32-bit](https://support.mozilla.org/en-US/kb/firefox-has-ended-support-32-bit-linux), [notas de versão do Trixie](https://www.debian.org/releases/trixie/release-notes.en.pdf)). Verificar o suporte e a segurança do pacote i386 mantido pelo Debian, além de RAM e tamanho, antes de adotar. A lista retro já contém Iceweasel/Netsurf/Dillo, mas Jessie encerrou LTS em 2020 e ELTS em 2025 ([ciclo de versões Debian](https://www.debian.org/releases/index.html)); navegadores de Jessie não devem ser recomendados para navegação geral segura.
- O usuário decidiu incluir uma suíte de escritório nos perfis amd64 e i686; `libreoffice` foi acrescentado a ambas as listas, que usam Trixie e Bookworm, respectivamente. O retro já inclui AbiWord e Gnumeric e permanece no conjunto leve antigo. A disponibilidade do pacote i386 Bookworm está confirmada, mas o espaço total das dependências e o desempenho ainda precisam ser avaliados num build; não foi reconstruído nenhum rootfs. A resposta do usuário sobre o mínimo de CPU do i686 ainda precisa esclarecer se quis dizer Pentium II (escopo documentado atual) ou Pentium original P5/586 (que não atende ao baseline i686/Bookworm).
- Automação do perfil retro: `boot/extlinux.conf` usa `ifcpu64.c32` para ramificar entre long mode, PAE e sem PAE. O código de `ifcpu.c32` confirma que suas condições são recursos (64-bit, PAE, virtualização e multiprocessamento), sem condição por família de CPU ([fonte Syslinux](https://android.googlesource.com/platform/external/syslinux/+/refs/heads/oreo-r3-release/com32/modules/ifcpu.c), [fonte de `ifcpu64.c32`](https://android.googlesource.com/platform/external/syslinux/+/refs/heads/oreo-r3-release/com32/modules/ifcpu64.c)). `SYSAPPEND 8` fornece ao kernel `CPU=<família><recursos>` — família 3 a 6 (6 ou superior aparece como 6), com PAE e long mode entre as flags — mas apenas como argumento do kernel; não escolhe o kernel antes de carregá-lo ([manual Syslinux](https://kernel.googlesource.com/pub/scm/boot/syslinux/syslinux/+/refs/tags/syslinux-6.03-pre20/txt/syslinux.cfg.txt), [código da identificação](https://kernel.googlesource.com/pub/scm/boot/syslinux/syslinux/+/refs/heads/elflink/core/dmi.c)). A lista de flags de `SYSAPPEND` não inclui TSC, requisito declarado do kernel retro.
- Implementação do boot automático: `boot/memy-cpu.c` é um módulo COM32 que verifica CPUID antes do kernel e seleciona long mode -> amd64; família 6+ -> i686 PAE ou sem PAE; família 5 com TSC -> retro. CPU sem CPUID ou combinação não reconhecida recebe uma mensagem e encerra o seletor; o retorno à tela manual ainda precisa ser confirmado. `boot/extlinux.conf` usa `MENU HIDDEN` com contagem regressiva de 3 segundos; uma tecla durante a contagem mostra os rótulos manuais. `make-disk.sh` agora compila o módulo com GCC/LD/objcopy, usando `libcom32.c32` da mesma instalação Syslinux que fornece os módulos de boot. Compilação do `.c32` concluída. O comportamento de retorno ao menu e a seleção real ainda não foram verificados em QEMU; modelos disponíveis incluem `pentium`, `pentium2` e `pentium3` ([QEMU](https://www.qemu.org/docs/master/system/i386/cpu.html)).
- A nova imagem não foi gerada. O `memy.img` existente permanece intacto; os rootfs existentes também não incluem LibreOffice nem as mudanças recentes do overlay retro. O executor desta tarefa bloqueia elevação de privilégios (`sudo` falha porque o processo inicia com `no_new_privileges`), necessária para os mounts, formatação e criação da imagem. Próximos trabalhos: obter um ambiente de build com privilégios de montagem, reconstruir os perfis amd64/i686 para incluir LibreOffice e o retro para incluir cursor/tema, gerar a imagem com outro nome para preservar a atual e testar os quatro caminhos de CPU em QEMU antes de considerar o boot validado.

### Base de aplicativos ampliada após build do usuário (29/11/2026)

- O usuário informou que a imagem AMD64 recém-construída tinha poucos aplicativos visíveis. O rootfs AMD64 continha outros lançadores (Thunar, Atril, Ristretto, Celluloid, File Roller, terminais e ferramentas), mas ainda não tinha navegador nem um conjunto amplo de programas de uso comum.
- Após pedido do usuário, consultada a versão Linux Mint 27 “Adrien”: em 29/11/2026 ela está em beta, baseada no Ubuntu 26.04. O Ubuntu 26.04 destaca Papers, Loupe, Ptyxis e Resources como aplicativos padrão novos; Mint 27 beta introduz Clockenstein, Velocitty, Superlight, Unfold e Xepub ([novidades oficiais do Mint 27](https://www.linuxmint.com/rel_adrien_whatsnew.php), [anúncio beta](https://blog.linuxmint.com/), [Ubuntu 26.04](https://ubuntu.com/blog/upgrade-your-desktop-ubuntu-26-04-lts)). Como Memy usa Debian Trixie/Bookworm, não misturar diretamente pacotes Mint/Ubuntu; usar equivalentes Debian.
- Ampliada a lista AMD64 com Firefox ESR, Thunderbird, GIMP, GNOME Calculator/Calendar/Text Editor, Loupe, Simple Scan, Shotwell, Transmission GTK, GParted, GNOME Disks, GNOME Software e Foliate, além de `steam-installer` e `steam-devices`. Steam requer dependências i386; `build-profile.sh` ativa multiarch apenas no perfil amd64 antes do `apt update`. O Steam é instalado como cliente inicializador e baixa seus próprios componentes depois; jogos não são empacotados.
- A lista i686 recebe GNOME Calculator/Calendar/Text Editor, GIMP, Simple Scan, Transmission GTK, GParted, GNOME Disks e Foliate. Firefox ESR/Thunderbird não foram incluídos porque o suporte moderno 32-bit requer SSE2, ausente no Pentium II que é a meta i686; Steam fica apenas no amd64. Os aplicativos próprios recém-criados para Mint 27 (Clockenstein, Velocitty, Superlight, Unfold e Xepub) não foram importados para as bases Debian; equivalentes já presentes ou acrescentados cobrem as categorias de calendário, terminal, monitor, arquivos e EPUB.
- Mudanças de configuração ainda precisam de nova reconstrução dos perfis e imagem pelo usuário. Não foi executado build nem teste nesta atualização. O tamanho, as dependências de Steam/i386 e o desempenho dos aplicativos ampliados ainda precisam ser medidos.

### Memy Windows — Etapa F (29/11/2026)

- O usuário pediu para avançar no componente Memy Windows depois da etapa de aplicativos Linux. As etapas A–E do TDD já estavam concluídas; a Etapa E executa somente uma fixture fixa e isolada.
- Adicionado o CLI `memy-pe-inspect` para análise estática de PE32+ x86-64: cabeçalhos principais, seções, imports e exports. Lê arquivos sem execução e sem modificar, limita a entrada e a imagem mapeada a 256 MiB e limita a saída a 200 imports e exports. Erros de parsing e diretórios são exibidos sem executar o conteúdo.
- Atualizados `components/memy-windows/Cargo.toml`, o README do componente, `docs/memy-windows/TDD.md` (versão 1.1), o README raiz e este progresso. A demonstração da Etapa E e o parser não foram alterados.
- `cargo fmt` e `cargo check --offline --all-features` passaram para o novo binário. Não foram executados testes funcionais nesta atualização.

### Memy Windows — inspeção do Rufus Portable (29/11/2026)

- O usuário pediu para analisar `$HOME/Downloads/rufus-4.16p.exe` com `memy-pe-inspect`. A ferramenta leu o arquivo no host, sem executá-lo. Tamanho em disco: 1.985.016 bytes; formato PE32+ x86-64; tamanho de imagem 5.967.872 bytes; base preferida `0x140000000`; entry point RVA `0x005a49d0`.
- O arquivo tem três seções: `UPX0` (sem dados raw), `UPX1` (1.931.264 bytes raw) e `.rsrc`. O inspetor listou imports de `KERNEL32.DLL` (`LoadLibraryA`, `ExitProcess`, `GetProcAddress`, `VirtualProtect`), `ntdll.dll` (`NtClose`) e `USER32.dll` (`GetDC`); nenhum export. O padrão `UPX0`/`UPX1` com `UPX0` virtual é uma indicação forte de compactação UPX, não prova criptográfica nem veredito sobre segurança. O próprio projeto UPX cita os nomes de seção `UPX0`/`UPX1` e a string `UPX!` como pistas para reconhecer PE compactado ([referência do projeto UPX](https://github.com/upx/upx/issues/856), [geração das seções no código UPX](https://github.com/upx/upx/blob/devel/src/pefile.cpp)).
- Próxima melhoria proposta naquele momento: o inspetor reconhecer esse caso com indicadores estáticos e explicar que a lista de imports pode estar incompleta. O aviso não deve avaliar a segurança do arquivo.

### Memy Windows — aviso heurístico de UPX (29/11/2026)

- Implementado no `memy-pe-inspect`: combina nomes de seção `UPX0`/`UPX1` com a forma virtual-only típica de `UPX0`, e também procura a assinatura textual `UPX!`. Um indicador isolado gera aviso inconclusivo; combinações geram aviso de sinais compatíveis com UPX.
- O aviso explica que imports observados podem estar incompletos se código/API for carregado durante a descompactação. A ferramenta permanece estática: não descompacta, não executa e não conclui se o arquivo é seguro ou malicioso. Os indicadores foram baseados em referências do projeto UPX já registradas acima.
- Atualizados o TDD para v1.2 e os READMEs. Validação funcional com o Rufus pendente; não foram executados testes.

### Memy Windows — APIs de console e roadmap .NET (29/11/2026)

- O escopo foi atualizado após decisão do usuário: avaliar .NET 10 primeiro e .NET Framework 4.x depois, reutilizando runtimes compatíveis; WinForms antes de WPF; MSI e instaladores EXE comuns numa etapa posterior. Instaladores de drivers continuam fora do escopo. Isso é roadmap, sem alegação de suporte atual.
- A fixture interna do runner chama `GetStdHandle`, `WriteFile` e `ExitProcess`. O registro inicial procura DLL e símbolo sem diferenciar maiúsculas/minúsculas; o binder percorre descritores PE e escreve os stubs nos RVAs da IAT encontrados, sem endereço IAT fixo.
- Adicionadas `LoadLibraryA` e `GetProcAddress` limitadas à DLL simulada `kernel32.dll` e às APIs registradas. Uma fixture adicional importa essas funções em ordem diferente e resolve as funções de console durante a execução.
- O stub `WriteFile` só aceita o buffer dentro da imagem mapeada, até 4096 bytes, handle de saída padrão e escrita em stdout/stderr. Seccomp permite somente `write` para fd 1 ou 2 e `exit_group`. Import não suportado é rejeitado antes do entry point. A execução segue limitada à fixture do projeto, não a arquivos PE arbitrários.
- A demonstração valida a mensagem exata e o código de saída 42 nas fixtures estática e dinâmica; testes de registro cobrem correspondência sem distinção de caixa e rejeição de módulo/símbolo desconhecido.
- Atualizados `docs/memy-windows/TDD.md` para v1.3 e o README do componente. `cargo fmt --check`, `cargo test --offline --features demo-execution -- --test-threads=1` (29 testes do parser, 2 unitários do runner e 7 testes da demonstração) e Clippy passaram. Ainda não há janelas ou runtime .NET.
