# Memy Windows

Componente experimental de compatibilidade Windows desenvolvido dentro do repositório Memy,
com ciclo independente do Memy Linux. Nada neste diretório é instalado nos perfis Linux nem
participa da compilação ou do boot da distribuição.

## Escopo inicial

O protótipo é um carregador de executáveis PE x86-64. O escopo, as etapas e os
critérios de aceitação estão em [`../../docs/memy-windows/TDD.md`](../../docs/memy-windows/TDD.md).

Esta pasta começa intencionalmente pequena. O protótipo usará Rust com Cargo e começará sem
dependências externas; a divisão em módulos será definida conforme o loader crescer. Os
diretórios para runtime, gráficos, dispositivos, subsistema NT e virtualização serão adicionados
quando houver componentes reais que os justifiquem.

## Estado do protótipo

As Etapas A a D estão implementadas em `src/lib.rs` e `src/inspect.rs`. `parse_headers` valida
cabeçalhos DOS, COFF, PE32+ x86-64, alinhamentos, intervalos e diretórios. `map_image` copia
cabeçalhos e seções para um `Vec<u8>` zerado; `apply_relocations` aplica `DIR64` em uma base
simulada; `inspect_imports_exports` lista imports e exports sem carregar DLLs ou resolver símbolos.
Nas etapas A–D, o código PE não é executado nem recebe permissões executáveis. A alocação de imagem
padrão é limitada a 256 MiB; `map_image_with_limit` permite ao chamador fornecer outro teto. Os
testes usam fixtures PE sintéticas geradas no próprio código de teste.

Etapa E adiciona um runner Linux x86-64 opcional (`demo-execution`) para uma fixture PE própria.
A etapa G amplia essa fixture com `GetStdHandle`, `WriteFile` e `ExitProcess`, resolvidos por DLL
e nome e ligados às posições da IAT descritas pelo PE. Também inclui `LoadLibraryA` e
`GetProcAddress` para a DLL simulada; outra fixture carrega as APIs em ordem diferente durante a
execução. A demonstração imprime uma mensagem em stdout. A
execução ocorre em processo auxiliar com permissões W^X, limites de recursos e seccomp. Não recebe
arquivos externos e não é uma sandbox para programas Windows arbitrários. Confira os detalhes e
limites no TDD.

Etapa F adiciona `memy-pe-inspect`, um utilitário de leitura estática para arquivos PE32+ x86-64.
Ele lista cabeçalhos, seções, imports e exports; limita a entrada a 256 MiB e não executa o arquivo.
Pistas comuns de UPX geram um aviso de identificação provável e de que os imports podem estar
incompletos; o inspetor não descompacta o arquivo. Para usar:
`cargo run --offline --bin memy-pe-inspect -- /caminho/arquivo.exe`.

O roadmap futuro inclui .NET 10, .NET Framework 4.x, WinForms, WPF e instaladores comuns, todos
ainda não implementados e sujeitos a validação por cenário.

Com Rust 2024 instalado, compile o inspetor a partir desta pasta com
`cargo run --offline --bin memy-pe-inspect -- /caminho/arquivo.exe`. Para rodar os testes do parser,
use `cargo test`.
Para incluir a demonstração Linux x86-64, use `cargo test --offline --features demo-execution -- --test-threads=1`.
Validação mais recente: 29 testes do parser, 2 testes unitários do registro de APIs e 7 testes da
demonstração passaram; `cargo fmt --check` e `cargo clippy --offline --all-targets --all-features -- -D warnings`
também passaram. Rode os testes da demonstração sequencialmente para evitar interferência nos
limites de CPU.

## Limites e segurança

- Não há promessa de compatibilidade universal nem de suporte oficial por desenvolvedores de jogos.
- Anticheats e mecanismos de integridade não serão adulterados, contornados ou enganados.
- Drivers Windows de kernel exigem interfaces compatíveis com NT; não são módulos Linux comuns.
- Recursos de virtualização são uma linha experimental separada, não requisito do primeiro protótipo.
