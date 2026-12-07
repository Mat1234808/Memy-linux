# Memy Linux

Este repositório reúne dois projetos relacionados, mas com desenvolvimento independente:

- **Memy Linux:** distribuição portátil baseada em Debian, descrita abaixo.
- **Memy Windows:** componente experimental de compatibilidade Windows. Seu escopo inicial
  e plano técnico estão em [`docs/memy-windows/TDD.md`](docs/memy-windows/TDD.md).

O Memy Windows não faz parte dos scripts de compilação, perfis ou inicialização do Memy Linux.
Criar o componente neste repositório não o instala na distribuição.

> **Aviso de maturidade.** Boa parte do que está descrito aqui foi escrita sem poder testar em boot
> ou em hardware real. A seção [Estado de validação](#estado-de-validação) separa o que foi
> executado do que ainda é só código.

## O que é

Um disco que viaja de um computador para outro. Ele pode levar **três sistemas** (um por base
Debian), com `/boot` e dados compartilhados, ou **só um perfil**. No disco de três perfis, o extlinux
detecta a CPU e escolhe qual sistema iniciar.

| Perfil | Base | Kernel | Hardware |
|---|---|---|---|
| `amd64` | Debian 13 trixie | `amd64` (do `trixie-backports`) | 64 bits. Cinnamon ou XFCE, escolhido pelo `ethereum-hw-profile`; dá para forçar com `ethereum.profile=cinnamon` ou `ethereum.profile=xfce` |
| `i686`  | Debian 12 bookworm | `686-pae` e `686` | 32 bits i686 (Pentium II em diante) |
| `retro` | Debian 8 jessie (arquivo) | `586` | Pentium, K5, K6 (precisa de TSC). **Não roda em 486.** Sem suporte de segurança |

## Construir

O ponto de entrada é o `./build.sh` (com `.sh` de propósito: `build/` é a pasta dos rootfs). Ele chama o `build-profile.sh` e o `build-iso.sh` na ordem certa.

```
./build.sh                  # os três perfis e a ISO
./build.sh amd64            # só um perfil (também: i686, retro; pode listar mais de um)
./build.sh iso              # só a ISO, com os rootfs que já existem em build/
./build.sh iso minha.iso    # só a ISO, com outro nome
./build.sh --help
```

Onde ele roda:

- **Debian 13 (ou derivado) com as ferramentas:** roda direto, pedindo `sudo` quando precisa.
- **Qualquer outra distribuição (Arch, Fedora...) ou Debian sem as ferramentas:** se houver Podman ou
  Docker, ele cria sozinho uma imagem `memy-build:trixie` (Debian 13 com as dependências, só na primeira
  vez) e roda tudo dentro de um contêiner privilegiado. O repositório é montado dentro dele e os arquivos
  saem na mesma pasta. Use `--container` ou `--direto` (ou `USE_CONTAINER=1|0`) para forçar um dos modos.
- **Sem nenhuma das duas coisas:** ele para e diz o que instalar.

Dependências para rodar direto, no Debian 13:

```
sudo apt install debootstrap squashfs-tools xorriso isolinux extlinux syslinux-common \
     gcc binutils e2fsprogs gzip parted rsync grub-efi-amd64-bin mtools dosfstools
```

Variáveis: `FAST=1` (compressão rápida, ISO maior; bom para testes), `FORCE=1` (padrão: refaz um
rootfs que já existe; `FORCE=0` aborta), `REBUILD_INSTALLER=1` (refaz o ambiente de instalação de 64 bits),
`MEMY_VERSION`, `MEMY_ISO_EXTRA_APPEND`, `MEMY_USER`, `MEMY_PASS`, `MEMY_TZ`, `MEMY_LOCALE`, `MEMY_KBD`,
`BUILD_DIR` (só no modo direto) e `CONTAINER_ENGINE`, `CONTAINER_IMAGE`.

Os rootfs ficam em `build/`. Pacotes que não existem na release são pulados e listados em
`build/missing-<perfil>.txt`. **Leia esses arquivos.**

O contêiner não foi testado: o build precisa de `mount`, `chroot` e dispositivos de loop, e isso depende
do host. O Podman sem root não serve (o `./build.sh` usa `sudo podman`); no Fedora com SELinux e no Arch,
confira o primeiro build com cuidado.

### Disco de desenvolvimento (QEMU)

Para testar sem ISO, o `make-disk.sh` monta uma imagem de disco com os três perfis (MBR/BIOS):

```
sudo ./make-disk.sh memy.img 32G
```

Para gravar direto num dispositivo, passe o caminho dele (`sudo ./make-disk.sh /dev/sdX`); isso apaga o
disco. Confirme o destino. Esse caminho mantém a senha de fábrica (`memy`) e o login automático.

### Aplicativos

O perfil `amd64` inclui Firefox ESR, Thunderbird, LibreOffice, GIMP, calendário e calculadora, editor de
texto, leitor de PDF e EPUB, visualizadores de imagem e vídeo, digitalização, ferramentas de disco,
compartilhamento e compactação, além do cliente Steam (só no amd64; baixa o cliente e os jogos depois
de instalado). O `i686` recebe os aplicativos compatíveis com Pentium II, sem Firefox ESR, Thunderbird
ou Steam. O `retro` mantém uma seleção menor (o leitor de PDF é o `mupdf`, porque o `epdfview` não existe
no Debian 8).

O Memy usa pacotes Debian, não o conjunto do Linux Mint ou do Ubuntu. Aplicativos próprios do Mint não
estão nos repositórios do Debian; onde possível, usamos alternativas (GNOME Calendar, GNOME System
Monitor, Foliate, File Roller).

## A ISO

A ISO é híbrida (BIOS por isolinux; UEFI por GRUB se as ferramentas estiverem instaladas) e leva:

- **O live:** o perfil amd64 iniciado pelo `live-boot` (`memy/live/`), com autologin e o ícone
  "Instalar o Memy Linux" (instalador gráfico).
- **O instalador de texto:** um Debian 13 amd64 mínimo com `live-boot` (`memy/installer/`), como reserva.
- **O instalador de 32 bits:** o perfil retro (Debian 8, kernel 586) iniciado em modo texto
  (`memy/live32/`).
- Os perfis em squashfs, e a partição `/boot` pronta (`boot.img.gz`) para os discos de extlinux.
  O amd64 usa zstd; o i686 e o retro usam xz (gzip no `FAST`), porque o kernel 3.16 não lê zstd.

Menu (BIOS): a entrada "Iniciar" escolhe pelo processador (64 bits abre o live, 32 bits abre o instalador de
32 bits). Há também o live em modo seguro, o live sem os drivers Wi-Fi Broadcom (para testar um
congelamento), o instalador de texto e o de 32 bits, cada um com variante segura. O menu de UEFI não tem as
entradas de 32 bits.

A sessão live: o usuário de fábrica entra sozinho, tem `sudo` sem senha (só no live, pelo
`memy-live-setup.service`) e a automontagem de discos é desligada ao abrir o instalador.

### Gravar

Grave a ISO num pendrive (`dd`) ou DVD. Ela passa de 4 GB.

## Instalação

Pelo ícone do live (gráfico) ou pelo instalador de texto. Os dois usam o **motor**
(`installer/memy-engine`), que faz a partição, a formatação, o boot, a cópia dos perfis e os ajustes.

O instalador pergunta: o que instalar (os três perfis ou um só), onde (disco inteiro ou ao lado de outro
sistema), o disco, **teclado** (layout e variante) e **fuso horário** (só no gráfico), o **nome de usuário**, o
nome do computador, a **senha** (sem tamanho mínimo, só não pode ser vazia) e se quer login automático (o
padrão é a tela de login gráfica).

Disco mínimo: cerca de 22 GiB para os três perfis; para um só, cerca de 12 GiB (amd64), 8 GiB (i686) ou
6 GiB (retro).

### Modos

- **Três perfis:** disco MBR, boot por BIOS/CSM (extlinux + seletor de CPU).
- **Só amd64:** GRUB com BIOS legacy e UEFI no mesmo disco, em GPT (padrão) ou MBR com partição EFI (para
  BIOS muito antiga). Layout GPT: `bios_grub` 1 MiB · EFI 512 MiB · `root-amd64` 10 GiB · `dados`.
  Secure Boot: o perfil traz shim e GRUB assinados pelo Debian e o kernel do backports é assinado; se o
  instalador cair no GRUB sem assinatura, ele avisa e o Secure Boot precisa ficar desligado. Módulos DKMS
  (ex.: `broadcom-sta-dkms`) exigem cadastrar uma chave MOK. Esse modo não tem a partição `memy-boot`, então o
  `memy-snapshot` não funciona nele.
- **Só i686 ou só retro:** MBR/BIOS; todas as entradas do menu apontam para o perfil instalado.

### Instalar ao lado de outro sistema

Só amd64, i686 e retro (não os três juntos). Só adiciona partições em espaço livre: não apaga nem
redimensiona nada. Antes de alterar, os 2 primeiros MiB do disco são salvos em `.memy-install/` na
partição `dados` (restauração: `dd if=ptable-backup-first-2MiB.img of=/dev/sdX bs=1M`).

- amd64 em disco GPT/UEFI: reaproveita a partição EFI existente, instala o GRUB em `EFI/memy` com entrada na
  NVRAM e o `os-prober` monta o menu (exige iniciar o instalador em UEFI).
- amd64 em disco MBR/BIOS: GRUB no MBR (precisa de 2 entradas primárias livres e folga antes da 1ª partição).
- i686 e retro (MBR/BIOS): o syslinux assume o MBR, a partição `memy-boot` fica ativa e o menu ganha uma
  entrada `chain.c32` para o outro sistema (precisa de 2 ou 3 entradas primárias livres).
- Recusa discos com BitLocker. Desative a Inicialização Rápida do Windows antes.

### Retomada de instalação interrompida

A partir do momento em que a partição `dados` é formatada, o andamento fica gravado nela
(`.memy-install/`). Se a instalação cair, o instalador acha o disco, mostra o último registro e oferece
continuar. O que já foi concluído é pulado; o perfil que estava sendo copiado continua pelo `rsync` (com
`e2fsck` antes). Se a queda for antes disso (particionamento ou formatação da `dados`), não há o que
retomar: é só rodar de novo.

### Nome de usuário

O nome é escolhido na instalação (padrão `user`). `/etc/memy/user` é a fonte única do nome no perfil: os
três `ethereum-hw-profile` (autologin do LightDM) e o `memy-live-setup` leem dele. O motor renomeia só
editando arquivos (`passwd`, `shadow`, `group`, `gshadow`, o home, os bind mounts do `fstab`, o
AccountsService e caminhos `/home/<antigo>` em arquivos de texto da `.config`), sem executar nada do perfil.
O UID 1000 não muda. Recusa nomes inválidos e reservados.

### Parâmetros de teste automático

Para QEMU: `MEMY_ISO_EXTRA_APPEND="memy.auto=1 memy.disk=/dev/vda memy.password=... memy.hostname=... memy.user=... memy.yes=1 memy.poweroff=1"`.
Outros: `memy.profiles=all|amd64|i686|retro`, `memy.table=gpt|mbr`, `memy.placement=wipe|free`, `memy.chain=N`,
`memy.free_start=MIB`, `memy.autologin=1`, `memy.resume=1`, `memy.keymap=...`. **Não use isso em ISO
distribuída:** a senha ficaria na própria ISO.

## Sistema instalado

- **Login:** tela de login gráfica por padrão; o autologin só se a pessoa pedir. Os builds de
  desenvolvimento (`make-disk.sh`) mantêm o autologin e a senha `memy`.
- **`/dados`:** compartilhado entre os perfis. `Documentos`, `Imagens`, `Musica`, `Videos` e `Downloads`
  entram no home de cada perfil por bind mount (fstab). O resto do home é separado por perfil, de propósito.
- **Instalar `.deb`:** o duplo clique abre o `memy-deb-install` (`apt-get update`, depois `apt-get install` do
  arquivo, com dependências; em apt antigo usa `dpkg -i` e `apt-get -f install`). As listas do apt são
  removidas do squashfs: num sistema recém-instalado, rode `sudo apt update` antes de instalar qualquer
  coisa pelo terminal.
- **Diagnóstico:** o journal é persistente (`/var/log/journal`; veja `journalctl -b -1` depois de um
  travamento). O `earlyoom` está no amd64 e no i686.
- **Rede Broadcom:** o `options b43 allhwsupport=1` foi removido (forçar o `b43` junto do `brcmsmac` é suspeito
  do congelamento em MacBooks).
- **Cofre:** veja abaixo.

### Cofre (criptografia sob demanda)

`memy-cofre` (menu "Cofre (abrir/fechar)"; também `memy-cofre criar|abrir|fechar|estado`) cria e abre um
cofre cifrado: um arquivo **LUKS1** em `/dados/Cofre/cofre.img`, com `ext4` dentro. A senha é pedida só ao abrir;
fechar desmonta e tranca. É LUKS1 de propósito, para abrir nos três perfis (kernel 3.16 e cryptsetup do
Debian 8 não leem LUKS2).

- Abre sem root pelo `udisksctl`; se o udisks recusar, usa `sudo -A` com pedido de senha em janela. Criar
  sempre usa `sudo`.
- Ao criar: escolhe o tamanho (limitado pelo espaço livre de `/dados`) e, se quiser, uma **chave de
  recuperação** (segundo slot do LUKS), mostrada uma vez. Esquecer a senha sem ela perde o cofre.
- Só protege o que está dentro do cofre: não cifra o sistema, o home nem `/dados` fora dele. Programas podem
  deixar cópias temporárias fora. Em CPU sem AES-NI a cifra é lenta. Sem redimensionamento nem trancamento
  por inatividade. Só funciona no sistema instalado (`/dados`), não no live.

### Snapshot (gerar uma ISO do seu sistema instalado)

No disco instalado, rodando o perfil amd64 ou i686:

```
sudo memy-snapshot                 # modo geral: serve para compartilhar
sudo memy-snapshot --personal      # cópia sua, com seus /home e redes: NÃO distribua
```

O modo geral devolve os `/home` ao modelo, tranca as senhas, remove redes Wi-Fi salvas e chaves SSH, e zera
`machine-id` e logs. A saída padrão é `/dados/memy-snapshot-AAAAMMDD-HHMM.iso`. O instalador guarda em
`/dados/.memy/iso-skel` o esqueleto da ISO, que o snapshot reaproveita; não apague essa pasta. O perfil retro
não serve para rodar o snapshot (kernel sem overlayfs). O i686 sai em xz; o retro não entra na ISO do snapshot,
então ela não tem o instalador de 32 bits.

## Layout do disco (três perfis, MBR/MS-DOS)

`memy-boot` 480 MiB ext2 · `root-amd64` 10 GiB · `root-i686` 6 GiB · estendida · `root-retro` 4 GiB · `dados` (resto).

- A partição `/boot` termina antes de 504 MiB de propósito (limite de BIOS antiga).
- `root-i686`, `root-retro` e `dados` são ext4 **sem** `metadata_csum`/`64bit`/`orphan_file`, para kernels 3.x
  montarem. **Nunca** ligue esses recursos depois (`tune2fs`).
- Cada perfil monta a `/boot` compartilhada em `/boot/memy`; o hook `zz-memy-boot` copia ali os kernels
  novos. (No amd64 instalado sozinho, o GRUB cuida disso e esse hook é removido.)
- **Seletor de CPU:** `boot/memy-cpu.c` (módulo COM32) lê o CPUID antes do Linux: long mode seleciona o amd64;
  família 6+ vai ao i686 com ou sem PAE; família 5 com TSC vai ao retro. O menu fica oculto no boot normal.
  Problemas conhecidos: a mensagem "pressione uma tecla para abrir o menu manual" cai num prompt `boot:`
  sem menu; o rótulo "sem PAE" cita Pentium II/III, que no QEMU têm PAE; família 6+ é tratada como i686 sem
  checar CMOV (VIA C3, Geode e Transmeta podem passar e falhar).

## Testar sem hardware (QEMU)

```
qemu-system-x86_64 -m 1024 -drive file=memy.img,format=raw,if=ide
qemu-system-i386 -cpu pentium2 -m 128 -drive file=memy.img,format=raw,if=ide
qemu-system-i386 -cpu pentium  -m 64  -drive file=memy.img,format=raw,if=ide   # escolha "Retro" no menu
```

O QEMU mostra se a lógica de boot funciona. Ele **não** prova que uma placa-mãe real vai bootar.

## Estado de validação

### Confirmado em execução (sessões anteriores)

- Os rootfs `amd64` (Trixie), `i686` (Bookworm) e `retro` (Jessie) foram construídos. Tamanho em disco
  informado (`du`, sem compressão): cerca de 4,8 GB, 3,8 GB e 1,2 GB.
- O `make-disk.sh` criou uma imagem de 32 GiB e os três perfis iniciaram no QEMU (menu, seleção automática,
  sessão XFCE no amd64). No retro a interface inicia, mas faltavam assets visuais, incluindo o cursor
  (causa não confirmada: a imagem tem cursores em `/usr/share/icons/Adwaita/cursors`, mas não tem
  `/usr/share/icons/default/index.theme`).
- Em QEMU, com rootfs falsos em Ubuntu: o seletor `memy-cpu.c32`, o ciclo build da ISO, instalação
  automática, boot, login e `memy-snapshot`.
- No MacBook Air (amd64 instalado): o sistema bootou até a tela de login de texto, com mensagens do driver
  `b43`. O congelamento em MacBooks, que o usuário relaciona ao driver de rede, ainda não tem causa confirmada.
- A ISO nova abriu no instalador de texto (o live e o instalador gráfico vieram depois).

### Escrito sem teste de boot

Tudo o que veio depois, verificado só com `bash -n` e `py_compile`: o motor do instalador, a retomada, a
instalação ao lado de outro sistema, o GRUB híbrido BIOS+UEFI e o Secure Boot, o live, o instalador gráfico
(GTK), o nome de usuário, o instalador de 32 bits, o cofre, o instalador de `.deb`, o journal persistente, o
`earlyoom`, o kernel do backports e o `./build.sh` com contêiner. O amd64, o i686 e o retro precisam ser refeitos
(`./build.sh`) antes de qualquer teste.

### Ainda não verificado

- Hardware real e BIOS antiga; o aviso de geometria do extlinux ao usar loop device não foi investigado.
- Desempenho e RAM mínima de qualquer perfil, inclusive do ambiente de 32 bits. Medições antigas são
  inválidas (QEMU sem KVM, com swap).
- Se o userland Jessie e o kernel 586 funcionam nos Pentium, K5 e K6 previstos.
- O boot UEFI da ISO, e o Debian real nos rootfs i686 e retro dentro da ISO.
- A causa do congelamento no MacBook e a versão do kernel do `trixie-backports` hoje (o mais novo do kernel.org
  é outro).

## Lacunas conhecidas

- Ainda não há escolha de idioma (o sistema é pt-BR), criptografia de disco inteiro, nem tradução do instalador.
- Squashfs perde ACLs POSIX. Rótulos de partição repetidos: dois discos Memy ligados juntos conflitam. O
  instalador gráfico e o de texto de 64 bits rodam só em x86-64.
- Dual boot em disco com muitas partições primárias (MBR) pode não caber; redimensionar partições não é feito.
- A ISO não deve ser distribuída antes de revisar as licenças de pacotes `contrib`/`non-free` (firmware e Steam
  têm termos próprios) e de decidir como oferecer o código-fonte. O retro roda um Debian 8 sem suporte.
- O repositório antigo (`auto/`, `config/`, `build-all-in-one.sh`) não é mais usado aqui.

## Memy Windows

O componente tem um protótipo de **PE Loader x86-64** com validação de cabeçalhos, mapeamento,
relocations e inspeção de imports/exports. Também inclui uma demonstração de execução limitada a
uma fixture própria, em processo auxiliar Linux x86-64. Isso não oferece compatibilidade geral
com programas Windows nem implementa Win32 completo, DirectX ou drivers Windows. O utilitário
`memy-pe-inspect` permite inspecionar estaticamente arquivos PE sem executá-los. Consulte o
[TDD v1.2](docs/memy-windows/TDD.md) para escopo, etapas e limitações.

O componente fica em [`components/memy-windows/`](components/memy-windows/README.md) e é compilado
e testado de forma independente, usando Rust e Cargo. Dependências só serão adicionadas aos perfis Linux
após uma decisão futura de integração por pacotes. Compatibilidade técnica com um jogo também não
significa suporte oficial de seu desenvolvedor.

Registros históricos e de acompanhamento ficam em [`docs/project-notes/`](docs/project-notes/README.md);
eles não fazem parte do produto nem substituem o TDD vigente.

## Licença

Código do Memy Linux: **GPL-2.0-ou-posterior** (`LICENSE`, `SPDX-License-Identifier` nos arquivos).

- `boot/com32-elf-i386.ld` é adaptado do Syslinux (© H. Peter Anvin, GPL-2.0-ou-posterior) e mantém o aviso original.
- O `memy-cpu.c32` é ligado ao `libcom32.c32` do Syslinux.
- As ISOs e os discos instalados levam pacotes do Debian (Linux, GRUB, Syslinux e outros), cada um com a sua
  licença; o código-fonte deles está nos repositórios do Debian. Pacotes non-free (firmware, Steam) têm
  termos próprios.
