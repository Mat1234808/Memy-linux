# Memy Windows — Technical Design Document

**Versão:** 1.3

**Estado:** Etapas A–E e G implementadas; Etapa F inclui indicação heurística de UPX, com validação funcional pendente

**Escopo:** primeiro protótipo de PE Loader x86-64

## 1. Objetivo

Definir um primeiro componente pequeno e verificável para o Memy Windows: ler um arquivo PE
(Portable Executable), validar sua estrutura e preparar suas imagens em memória de teste. O
protótipo deve criar uma base técnica para um runtime próprio, sem afirmar que já executa
programas Windows em geral.

O loader será independente dos scripts, perfis, pacotes e boot do Memy Linux. A integração
futura, se houver, será feita por pacote depois que os componentes estiverem maduros.

## 2. Contexto de arquitetura

O Linux continua sendo o sistema operacional principal. O Memy Windows poderá evoluir para
componentes de user mode e, se casos concretos exigirem, um subsistema NT separado. Essa
arquitetura híbrida é uma direção de projeto; seus limites e interfaces ainda precisam ser
validados. KVM pode ser avaliado mais adiante para experimentos com esse subsistema, mas não é
dependência do PE Loader inicial.

O carregamento de uma imagem PE não equivale a fornecer o ambiente Windows. Um programa real
também pode depender de APIs, bibliotecas, convenções de chamada, processos, memória, threads,
dispositivos e serviços do sistema. O protótipo deve tornar esses limites explícitos.

## 3. Metas da versão 1.0

1. Ler e validar os cabeçalhos DOS e PE sem confiar em offsets fornecidos pelo arquivo.
2. Identificar arquivos PE x86-64 e rejeitar formatos ou arquiteturas fora do escopo.
3. Validar a tabela de seções e os intervalos descritos pelo arquivo.
4. Preparar cabeçalhos e seções em um buffer controlado, respeitando alinhamentos e tamanhos.
5. Aplicar relocations x86-64 suportadas, inicialmente `IMAGE_REL_BASED_DIR64`.
6. Enumerar imports e exports e produzir resultados estruturados, sem resolver APIs do Windows.
7. Evoluir até um executável de terminal de demonstração, isolado em um processo de teste.
8. Ter testes automatizados para entradas válidas, truncadas, inconsistentes e limites de tamanho.

## 4. Fora do escopo da versão 1.0

- Implementação geral de Win32, NT APIs, `ntdll`, `kernelbase` ou `kernel32`.
- Compatibilidade binária ampla ou execução de programas arbitrários.
- DirectX, DXGI, Vulkan, áudio, entrada e COM.
- Implementação de .NET nesta versão do protótipo; o suporte está planejado para etapas posteriores.
- Drivers Windows, WDM/KMDF, IRPs ou carregamento de drivers de kernel.
- Easy Anti-Cheat, BattlEye, Vanguard, FACEIT ou qualquer tentativa de contornar controles.
- Virtualização obrigatória ou execução de uma instalação Windows completa.
- Instalação automática nos três perfis Memy Linux.

## 5. Etapas de desenvolvimento

### Etapa A — leitura e validação

- Ler bytes de um arquivo sem mapear diretamente estruturas C/C++ sobre dados não confiáveis.
- Validar assinatura DOS (`MZ`), `e_lfanew`, assinatura PE (`PE\0\0`), COFF e Optional Header.
- Confirmar `Machine` x86-64 (`IMAGE_FILE_MACHINE_AMD64`) e formato PE32+.
- Validar contagens, tamanhos, alinhamentos e todos os limites contra o tamanho real do arquivo.
- Rejeitar overflow, truncamento e combinações inconsistentes com erro explícito.

**Pronto quando:** arquivos de fixture válidos são reconhecidos e arquivos malformados são
rejeitados sem leitura fora dos limites ou encerramento inesperado.

### Etapa B — seções e imagem em memória

- Criar uma imagem em `Vec<u8>` zerado com tamanho `SizeOfImage`, sem permissões executáveis.
- Limitar a alocação padrão a 256 MiB; permitir que o chamador escolha outro limite explícito.
- Copiar os cabeçalhos e os dados brutos de cada seção para o respectivo `VirtualAddress`,
  validando novamente os intervalos antes de copiar.
- Manter zerada a parte virtual que não tem dados no arquivo e rejeitar seções virtuais sobrepostas.
- Tratar falhas de reserva de memória como erro, sem panic para entrada PE.
- Não atribuir permissões executáveis à memória nesta etapa.

**Pronto quando:** offsets, conteúdo e tamanhos esperados podem ser conferidos por testes sem
executar o código carregado. A implementação atual tem testes sintéticos de cópia dos cabeçalhos,
seções, preenchimento com zeros, limite de alocação e sobreposição.

### Etapa C — relocations

- Reter os diretórios PE validados e ler o diretório de relocations dentro da imagem mapeada.
- Receber uma base simulada alinhada a 64 KiB e calcular o delta relativo à base atual da imagem.
- Aplicar `IMAGE_REL_BASED_DIR64`; tratar `IMAGE_REL_BASED_ABSOLUTE` como padding e rejeitar
  tipos ainda não suportados.
- Detectar diretório ausente quando a base muda, blocos truncados ou desalinhados, tipos inválidos,
  destinos fora da imagem, duplicatas e overflow aritmético.
- Preparar os ajustes antes de alterar o buffer para que erros não deixem a imagem parcialmente
  relocada. Limitar a tabela a 1.000.000 entradas para controlar o uso de memória e CPU.
- Manter a base como metadado de teste: o buffer continua sendo um `Vec<u8>` comum, sem execução.

**Pronto quando:** fixtures com e sem relocations produzem valores esperados e fixtures
malformadas falham de forma controlada. A implementação atual tem fixtures sintéticas para deltas
positivo e negativo, padding, ausência de relocations, limites e tipos não suportados.

### Etapa D — imports e exports

- Interpretar os diretórios de importação e exportação e as tabelas associadas com limites validados.
- Para PE32+, listar DLLs e imports por nome/hint ou ordinal; não resolver nem carregar módulos.
- Listar exports por nome e ordinal, RVA ou string de encaminhamento (forwarder).
- Validar ponteiros RVA, strings ASCII terminadas em NUL, índices ordinais e sentinelas das tabelas.
- Limitar cada string a 4096 bytes e cada coleção de entradas a 100.000 itens.
- Reportar referências malformadas com erro explícito; não buscar símbolos do host implicitamente.

**Pronto quando:** nomes e ordinais dos fixtures são listados e referências malformadas são
rejeitadas. A implementação atual cobre imports por nome/ordinal, exports nomeados/sem nome,
forwarders, limites de diretório, strings truncadas e índices inválidos.

### Etapa E — demonstração de execução

**Implementação limitada:**

- Manter uma fixture PE de console x86-64 mínima criada no próprio projeto. Ela chama
  `kernel32.dll!GetStdHandle`, `WriteFile` e `ExitProcess`, imprime uma mensagem conhecida e
  termina com o código `42`.
- Executar o exemplo em um processo auxiliar Linux x86-64 iniciado pelo harness. O processo
  principal nunca mapeia memória executável nem transfere controle para o PE.
- No auxiliar, validar e mapear somente a fixture incluída no projeto. Resolver imports por DLL e
  nome, sem diferenciar maiúsculas/minúsculas, e preencher a IAT a partir dos descritores PE. O
  registro inicial contém `GetStdHandle`, `WriteFile` e `ExitProcess` em `kernel32.dll`; isso não
  implementa nem carrega `kernel32.dll`.
- Preparar as páginas como leitura/escrita, copiar e ajustar os dados, depois aplicar permissões
  sem páginas simultaneamente graváveis e executáveis: cabeçalhos somente para leitura, código
  somente para leitura/execução e dados sem execução. O runner constrói e mapeia apenas a fixture
  conhecida, com essas três páginas e permissões definidas.
- Antes de chamar o entry point no processo auxiliar, ativar `no_new_privs`, limites de CPU, memória
  virtual e core dump, mais um filtro seccomp que permita escrever somente em stdout/stderr e
  encerrar o processo. O pai aplica
  um timeout de parede e encerra o auxiliar se ele exceder o tempo. Limites implementados: CPU
  soft 1 s/hard 2 s, memória virtual 256 MiB e timeout geral 3 s (200 ms para o teste de timeout,
  10 s para o teste de limite de CPU, para tolerar host ocupado).
- Usar a mensagem impressa e o código de saída `42` como resultados conhecidos. Não passar caminhos nem arquivos fornecidos
  pelo usuário ao auxiliar; a demonstração executa apenas a fixture própria do projeto.
- Manter qualquer API Linux e código `unsafe` em um pacote/binário auxiliar restrito a Linux
  x86-64. Uma dependência pequena de FFI pode ser necessária ali; o parser e o mapeador continuam
  sem dependências e sem capacidade de execução.

O filtro seccomp depende do suporte do kernel e de `no_new_privs`; os limites de CPU e endereço
virtual são recursos Linux distintos. A implementação usa essas medidas como contenção de uma
fixture controlada, não como uma sandbox aprovada para executar executáveis PE arbitrários.

**Pronto quando:** a fixture imprime a mensagem esperada e termina com código 42 no processo auxiliar; um import diferente é
recusado antes da transferência de controle; uma falha ou timeout termina somente o auxiliar; e
os testes confirmam que o processo principal continua ativo. Compatibilidade com programas
Windows reais permanece fora do que esta demonstração prova.

O runner está em `components/memy-windows/` atrás da feature opcional `demo-execution`, e só
compila em Linux x86-64. A fixture assembly versionada está em `demo/exit42.S`; os bytes PE
sintéticos determinísticos são montados pelo runner para exercitar também falha, loop, syscall
bloqueada e import desconhecido. Para validar, use `cargo test --offline --features demo-execution -- --test-threads=1`.
Os dois testes unitários do registro, os sete testes da demonstração e os 29 testes do parser
passam com `--test-threads=1`. Sem a feature, o parser
continua sem código de execução e sem dependências externas.

### Etapa F — inspetor estático de arquivos PE

- Fornecer o binário `memy-pe-inspect <arquivo>` para analisar arquivos PE32+ x86-64 fora das
  fixtures, sem executar o conteúdo nem alterar o arquivo.
- Exibir base preferida, RVA do entry point, tamanho da imagem, seções, módulos/imports e exports.
- Limitar a entrada a 256 MiB, a imagem mapeada ao teto já existente de 256 MiB e a saída a 200
  módulos/imports e 200 exports. Recusar outros formatos por meio dos validadores já existentes.
- Se nomes de seção (`UPX0`/`UPX1`/`UPX2`), estrutura de seções ou a assinatura `UPX!` indicarem
  UPX, avisar que isso é heurístico e que os imports visíveis podem estar incompletos. Não afirmar
  que o arquivo é seguro ou malicioso.
- Manter o binário sem dependências externas e sem FFI, permissões executáveis, resolução de DLLs
  descompactação automática ou integração com o runner da Etapa E.

**Pronto quando:** a ferramenta produz um resumo legível para um PE suportado, retorna erro
controlado para formato malformado ou não suportado, limita arquivos grandes, identifica pistas
comuns de UPX sem tratá-las como prova e nunca executa código.
Esta etapa é um utilitário de inspeção, não amplia a compatibilidade de execução Windows.

### Etapa G — APIs genéricas de console

- Manter um registro de APIs consultado pelo par DLL/símbolo e resolver cada entrada nas posições
  reais da IAT indicadas pelos descritores de importação PE.
- Oferecer `GetStdHandle`, `WriteFile` e `ExitProcess`; validar os limites do buffer e restringir a
  escrita a stdout/stderr.
- Oferecer `LoadLibraryA` e `GetProcAddress` para `kernel32.dll` simulada e símbolos conhecidos,
  validando os nomes dentro da imagem. A fixture dinâmica importa as funções em ordem diferente e
  obtém as três APIs de console pelo nome em runtime.
- Rejeitar importações não suportadas antes de chamar o entry point. A fixture permanece interna;
  esta etapa não habilita a execução de PEs fornecidos pelo usuário.
- Manter processo auxiliar, limites, permissões W^X e filtro seccomp permitindo apenas escrita em
  stdout/stderr e `exit_group`.

**Pronto quando:** a fixture imprime exatamente a mensagem esperada, retorna código 42, imports
desconhecidos são rejeitados antes da execução e a resolução não depende de um RVA fixo da IAT.
Isso inicia uma camada reaproveitável de APIs, sem prometer compatibilidade geral.

### Etapas futuras — interface gráfica e .NET

- Validar um aplicativo de console em .NET 10 LTS, reutilizando um runtime compatível e encaminhando
  P/Invoke às APIs implementadas pelo Memy.
- Criar uma ponte gráfica e testar WinForms; avaliar WPF depois.
- Avaliar .NET Framework 4.x com runtime existente compatível e registrar limitações de APIs e UI;
  não presumir compatibilidade completa.
- Por último, testar instaladores EXE comuns e MSI em ambiente isolado. Instaladores de drivers
  ficam fora do escopo.

Cada etapa só será considerada suportada nos cenários efetivamente validados. .NET e interfaces
gráficas fazem parte do escopo futuro, não da implementação atual.

## 6. Interface implementada

As operações públicas do componente são:

1. `parse`: bytes PE para metadados validados.
2. `map_image`: metadados e bytes para uma imagem em buffer.
3. `apply_relocations`: imagem e endereço-base para imagem relocada.
4. `inspect_imports_exports`: diretórios para dados estruturados.
5. `execute_demo`: responsabilidade exclusiva do harness da etapa E.

O binário `memy-pe-inspect` usa as quatro primeiras operações de forma somente leitura; não é uma
API de execução. O runner da Etapa E permanece separado, opcional e restrito à fixture do projeto.

Erros devem ser retornados como resultados explícitos com contexto (por exemplo, campo inválido
ou intervalo fora do arquivo), sem depender de panic, assert para entrada externa ou término do
processo.

## 7. Testes e fixtures

Cada etapa deve ter fixtures pequenas, determinísticas e versionadas junto aos testes. Casos
negativos devem incluir, no mínimo: arquivo truncado; assinaturas incorretas; `e_lfanew` fora do
arquivo; arquitetura não AMD64; Optional Header incompatível; tabela de seções além do arquivo;
alinhamento inválido; overflow de tamanho; diretórios fora da imagem; relocation desconhecida; e
imports/exports truncados.

Os testes devem executar sem rede, sem KVM, sem jogos e sem grandes máquinas virtuais. O comando
exato será documentado junto ao projeto Cargo. Não usar binários de terceiros sem registrar
origem e licença.

## 8. Escolhas ainda abertas

As decisões abaixo já estão tomadas para o protótipo:

- **Linguagem:** Rust.
- **Build e testes:** Cargo.
- **Dependências externas:** nenhuma no início; usar a biblioteca padrão até surgir uma necessidade justificada.

Rust foi escolhido porque suas verificações de segurança de memória ajudam a evitar erros comuns
ao processar bytes e offsets fornecidos por arquivos não confiáveis. Isso não valida o formato PE
automaticamente: cada campo e intervalo ainda precisa ser conferido pelo loader. Cargo foi escolhido
por integrar compilação e testes em um fluxo independente dos scripts Linux do repositório.

As escolhas iniciais para a Etapa A foram confirmadas: usar fixtures PE sintéticas geradas nos
testes, Rust 2024 e um subconjunto do formato implementado incrementalmente, conferindo regras
contra a [especificação PE da Microsoft](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format).
O parser e os testes sintéticos estão em `components/memy-windows/`. A validação cobre cabeçalhos,
mapeamento, relocations e inspeção de imports/exports. Ainda não se afirma
compatibilidade com toda variação de PE; novos casos reais poderão motivar expansão do subconjunto.

O escopo implementado cobre somente a fixture fixa e os limites acima; o runner não aceita arquivos
PE externos nem aplicações Windows arbitrárias.

## 9. Restrições de segurança e suporte

- Não desenvolver cheats nem alterar executáveis, anticheats ou verificações de integridade para
  ocultar o runtime ou contornar controles.
- Não falsificar atestados de segurança nem esconder deliberadamente ambientes virtualizados.
- Compatibilidade técnica não implica autorização ou suporte oficial do fornecedor do jogo.
- Não prometer funcionamento universal.
- Tratar arquivos PE como entrada não confiável: validar tamanhos e offsets antes de acessá-los.
- Não carregar código de kernel Windows como se fosse módulo Linux.

## 10. Critério de conclusão do protótipo

O protótipo inicial estará concluído quando as etapas A–D tiverem implementação e testes
automatizados reproduzíveis, com documentação de limitações, e a demonstração restrita da Etapa E
passar em Linux x86-64. Concluir este protótipo não significa que exista um runtime Windows
utilizável.
