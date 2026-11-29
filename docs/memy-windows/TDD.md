# Memy Windows — Technical Design Document

**Versão:** 1.0

**Estado:** Etapas A, B, C e D implementadas; testes sintéticos passando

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
- DirectX, DXGI, Vulkan, áudio, entrada, COM ou .NET.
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

- Usar um executável de terminal x86-64 deliberadamente mínimo e de autoria do projeto.
- Executá-lo apenas por meio de um harness de teste isolado, com limites claros de processo e
  memória; nunca saltar para o entry point dentro do processo principal do loader.
- Documentar quais chamadas e imports o exemplo exige e quais serviços o protótipo fornece.
- Se a execução depender de componentes ainda inexistentes, manter esta etapa bloqueada e
  ampliar primeiro o escopo técnico por revisão do documento.

**Pronto quando:** o exemplo termina com resultado conhecido no ambiente de teste, e falhas
continuam confinadas ao processo de teste.

## 6. Interface conceitual

A API pública ainda será definida durante a implementação. Conceitualmente, o componente deve
separar estas operações:

1. `parse`: bytes PE para metadados validados.
2. `map_image`: metadados e bytes para uma imagem em buffer.
3. `apply_relocations`: imagem e endereço-base para imagem relocada.
4. `inspect_imports_exports`: diretórios para dados estruturados.
5. `execute_demo`: responsabilidade exclusiva do harness da etapa E.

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
O parser e 11 testes sintéticos estão em `components/memy-windows/`. A validação cobre limites de
cabeçalho, alinhamentos, contagens, entry point e intervalos de seção. Ainda não se afirma
compatibilidade com toda variação de PE; novos casos reais poderão motivar expansão do subconjunto.

O harness da demonstração (Etapa E) também exige uma decisão própria sobre isolamento e limites
de segurança; essa escolha não bloqueia o parser das Etapas A–D.

Não presumir uma decisão para esses pontos só porque a estrutura de diretórios foi proposta.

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
automatizados reproduzíveis, com documentação de limitações. A etapa E é um marco separado e
só será considerada concluída quando houver um método de execução isolado, revisado e demonstrado.
Concluir este protótipo não significa que exista um runtime Windows utilizável.
