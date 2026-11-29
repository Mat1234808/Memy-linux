# Memy Linux

Este repositório reúne dois projetos relacionados, mas com desenvolvimento independente:

- **Memy Linux:** distribuição portátil baseada em Debian, descrita abaixo.
- **Memy Windows:** componente experimental de compatibilidade Windows. Seu escopo inicial
  e plano técnico estão em [`docs/memy-windows/TDD.md`](docs/memy-windows/TDD.md).

O Memy Windows não faz parte dos scripts de compilação, perfis ou inicialização do Memy Linux.
Criar o componente neste repositório não o instala na distribuição.

## Memy Linux — build instalado (sem live-build)

Um disco com **3 sistemas** (um por base Debian) + `/boot` compartilhado + dados compartilhados.
O extlinux detecta a CPU e escolhe o perfil.

| Perfil | Base | Kernel | Hardware |
|---|---|---|---|
| `amd64` | Debian 13 trixie | `amd64` | 64 bits (Cinnamon ou XFCE, escolhido pelo `ethereum-hw-profile`) |
| `i686`  | Debian 12 bookworm | `686-pae` e `686` | 32 bits i686 (PII em diante) |
| `retro` | Debian 8 jessie (arquivo) | `586` | Pentium, K5, K6 (precisa de TSC). **Não roda em 486.** |

## Dependências (no PC onde você constrói; Debian 13)

```
sudo apt install debootstrap fdisk e2fsprogs extlinux syslinux-common qemu-system-x86
```

## Uso

```
sudo ./memy-build/build-profile.sh amd64     # um de cada vez; pode demorar
sudo ./memy-build/build-profile.sh i686
sudo ./memy-build/build-profile.sh retro
sudo ./memy-build/make-disk.sh memy.img 32G  # ou um dispositivo: sudo ./make-disk.sh /dev/sdX
```

Os rootfs ficam em `build/`. Pacotes que não existem na release são pulados e listados em
`build/missing-<perfil>.txt`. **Leia esses arquivos.**

Usuário padrão: `user` / senha `memy` (troque: `MEMY_PASS=... ./build-profile.sh ...`). Root fica bloqueado.

## Testar sem hardware (QEMU)

```
qemu-system-x86_64 -m 1024 -drive file=memy.img,format=raw,if=ide
qemu-system-i386 -cpu pentium2 -m 128 -drive file=memy.img,format=raw,if=ide
qemu-system-i386 -cpu pentium  -m 64  -drive file=memy.img,format=raw,if=ide   # escolha "Retro" no menu
```

O QEMU mostra se a lógica de boot funciona. Ele **não** prova que uma placa-mãe real vai bootar.

## Layout do disco (MBR/MS-DOS)

`memy-boot` 480 MiB ext2 · `root-amd64` 10 GiB · `root-i686` 6 GiB · estendida · `root-retro` 4 GiB · `dados` (resto).

- A partição `/boot` termina antes de 504 MiB de propósito (limite de BIOS antiga).
- `root-i686`, `root-retro` e `dados` são ext4 **sem** `metadata_csum`/`64bit`/`orphan_file`, para kernels 3.x montarem.
  **Nunca** ligue esses recursos depois (`tune2fs`).
- `/dados` é compartilhado: `Documentos`, `Imagens`, `Musica`, `Videos`, `Downloads` entram no `/home/user`
  de cada perfil por `bind mount` (fstab). O resto do `/home` é separado por perfil, de propósito.
- Cada perfil monta a `/boot` compartilhada em `/boot/memy`; o hook `zz-memy-boot` copia ali os kernels novos.

## O que NÃO foi testado (importante)

- `debootstrap` dos três perfis (a máquina onde isto foi escrito não alcança os espelhos do Debian).
- Instalação do extlinux e boot real. Só foram testados: sintaxe (`shellcheck`), a tabela de partições
  (`sfdisk`), o formato ext4 compatível e a lógica de cópia dos kernels.
- Se as listas de pacotes existem em cada release (por isso o fallback pacote por pacote).
- Se o userland do jessie e os kernels aceitam as CPUs que você quer. O jessie usa systemd por padrão (mais pesado).

## Lacunas conhecidas

- O syslinux não distingue i586 de i686: o perfil **retro é só manual** pelo menu. Um Pentium I escolhendo
  "Automatico" cai no kernel i686 e para com erro.
- Sem UEFI (só BIOS). PCs só-UEFI não vão bootar este disco ainda.
- Sem modo diagnóstico que grave logs; fica para a próxima etapa.
- O repositório antigo (`auto/`, `config/`, `build-all-in-one.sh`) não é mais usado aqui.

## Memy Windows

O componente tem um protótipo de **PE Loader x86-64** com validação de cabeçalhos, mapeamento,
relocations e inspeção de imports/exports. Também inclui uma demonstração de execução limitada a
uma fixture própria, em processo auxiliar Linux x86-64. Isso não oferece compatibilidade geral
com programas Windows nem implementa Win32 completo, DirectX ou drivers Windows. Consulte o
[TDD v1.0](docs/memy-windows/TDD.md) para escopo, etapas e limitações.

O componente fica em [`components/memy-windows/`](components/memy-windows/README.md) e é compilado
e testado de forma independente, usando Rust e Cargo.
Dependências só serão adicionadas aos perfis Linux após uma decisão futura de integração por
pacotes. Compatibilidade técnica com um jogo também não significa suporte oficial de seu desenvolvedor.

Registros históricos e de acompanhamento ficam em [`docs/project-notes/`](docs/project-notes/README.md);
eles não fazem parte do produto nem substituem o TDD vigente.
