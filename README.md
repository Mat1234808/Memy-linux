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
| `amd64` | Debian 13 trixie | `amd64` | 64 bits (Cinnamon ou XFCE, escolhido pelo `ethereum-hw-profile`; pode forçar com `ethereum.profile=cinnamon` ou `ethereum.profile=xfce`) |
| `i686`  | Debian 12 bookworm | `686-pae` e `686` | 32 bits i686 (PII em diante) |
| `retro` | Debian 8 jessie (arquivo) | `586` | Pentium, K5, K6 (precisa de TSC). **Não roda em 486.** |

## Dependências (no PC onde você constrói; Debian 13)

```
sudo apt install debootstrap fdisk e2fsprogs extlinux syslinux-common gcc binutils qemu-system-x86
```

## Uso

Execute os comandos a partir da raiz do clone:

```
sudo ./build-profile.sh amd64     # um de cada vez; pode demorar
sudo ./build-profile.sh i686
sudo ./build-profile.sh retro
sudo ./make-disk.sh memy.img 32G
```

O último comando cria um arquivo de imagem. Para gravar diretamente em um dispositivo, passe o
caminho dele, por exemplo `sudo ./make-disk.sh /dev/sdX`; isso apaga os dados do dispositivo.
Confirme cuidadosamente o destino antes de usar essa forma.

Os rootfs ficam em `build/`. Pacotes que não existem na release são pulados e listados em
`build/missing-<perfil>.txt`. **Leia esses arquivos.**

### Aplicativos

O perfil `amd64` inclui Firefox ESR, Thunderbird, LibreOffice, GIMP, calendário e calculadora,
editor de texto, leitor de PDF e EPUB, visualizadores de imagem e vídeo, digitalização, ferramentas
de disco, compartilhamento e compactação, além do cliente Steam. O Steam é exclusivo do amd64 e
precisa baixar o cliente e os jogos após a instalação; os jogos não fazem parte da imagem.
O perfil `i686` recebe os aplicativos compatíveis com seu alvo Pentium II, mas não Firefox ESR,
Thunderbird ou Steam. O perfil retro mantém uma seleção menor para CPUs Pentium e sistemas antigos.

O Memy usa pacotes Debian, não instala diretamente o conjunto do Linux Mint 27 ou Ubuntu 26.04.
Aplicativos próprios do Mint 27 beta não estão nos repositórios Trixie; onde possível, usamos
alternativas Debian, como GNOME Calendar, GNOME System Monitor, Foliate e File Roller.

O protótipo ainda configura uma senha previsível e login automático; isso precisa ser substituído
antes de distribuir uma ISO. A senha de root fica bloqueada.

## ISO instalável e snapshot

Fluxo: construa os três rootfs (seção Uso), depois a ISO.

```
sudo apt install debootstrap squashfs-tools xorriso isolinux extlinux syslinux-common gcc binutils
# UEFI na ISO (opcional): sudo apt install grub-efi-amd64-bin mtools dosfstools
sudo ./build-iso.sh memy-linux.iso        # FAST=1 para compressão rápida (ISO maior)
```

A ISO leva um ambiente de instalação (Debian 13 amd64 mínimo), os três perfis em squashfs e a
partição `/boot` pronta. Grave num pendrive (`dd`) ou DVD e bote por ela. O instalador pergunta o
disco de destino, o nome do computador e a **senha do usuário `user`** (a senha padrão `memy` é
trocada), apaga o disco escolhido e instala os três perfis. Disco mínimo: cerca de 22 GiB.

- A ISO boota em BIOS e, se as ferramentas UEFI estiverem instaladas, em UEFI. **O disco instalado
  boota só por BIOS/CSM**, e o instalador roda em máquinas x86-64 (não em PCs de 32 bits).
- Parâmetros de teste (modo automático, para QEMU): `MEMY_ISO_EXTRA_APPEND="memy.auto=1 memy.disk=/dev/vda memy.password=... memy.hostname=... memy.yes=1 memy.poweroff=1"`.
  Não use isso em ISO distribuída: a senha ficaria na própria ISO.

### Snapshot (gerar uma ISO do seu sistema instalado)

No disco instalado, rodando o perfil amd64 ou i686:

```
sudo memy-snapshot                 # modo geral: serve para compartilhar
sudo memy-snapshot --personal      # cópia sua, com seus /home e redes: NÃO distribua
```

O modo geral devolve os `/home` ao modelo, tranca as senhas, remove redes Wi-Fi salvas e chaves
SSH, e zera `machine-id` e logs. A saída padrão é `/dados/memy-snapshot-AAAAMMDD-HHMM.iso`. O
instalador guarda em `/dados/.memy/iso-skel` o esqueleto da ISO (ambiente de instalação), que o
snapshot reaproveita. Não apague essa pasta. O perfil retro não serve para rodar o snapshot (kernel
sem overlayfs).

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

## Estado de validação

### Confirmado em execução

- Os rootfs `amd64` (Trixie), `i686` (Bookworm) e `retro` (Jessie) foram construídos. Sem compressão,
  ocupam aproximadamente 3,0 GB, 2,8 GB e 1,2 GB, respectivamente.
- No rootfs retro, `epdfview` e `icewm-themes` não foram instalados; os demais pacotes disponíveis
  foram tratados pelo fallback pacote a pacote.
- `make-disk.sh` criou `memy.img` com 32 GiB. O perfil amd64 iniciou no QEMU: menu de boot, seleção
  automática e sessão XFCE.
- Em teste manual posterior, o usuário confirmou que amd64, i686 e retro iniciam no QEMU. No retro,
  a interface inicia, mas faltam alguns assets visuais, incluindo o cursor; a causa ainda não foi
  confirmada.
- O host tem KVM acessível. Isso ainda não valida medições de desempenho.
- No guest, a porta `/dev/virtio-ports/com.redhat.spice.0` existe. `spice-vdagentd` falhou durante
  o boot e subiu após reinício manual; a transferência de texto ainda não foi confirmada.

### Conferido na revisão da sandbox, sem executar debootstrap

- Sintaxe dos scripts com `shellcheck`, tabela de partições com `sfdisk`, recursos ext4 compatíveis
  com kernels antigos e lógica de cópia de kernels do `make-disk.sh`.

### Ainda não verificado

- Funcionamento em hardware real ou BIOS antiga. O aviso de geometria do extlinux ao usar loop device
  não foi investigado e não deve ser considerado inofensivo.
- Desempenho: medições anteriores são inválidas, pois o QEMU provavelmente rodou sem KVM e o host
  estava usando swap. Ainda não há medição válida nem RAM mínima conhecida para os perfis.
- Se o userland Jessie e o kernel 586 funcionam nos Pentium/K5/K6 previstos.
- A causa dos assets ausentes na interface retro. A imagem de rootfs examinada contém cursores em
  `/usr/share/icons/Adwaita/cursors`, mas não contém `/usr/share/icons/default/index.theme`; isso é
  uma pista para investigar a seleção do tema, não uma causa confirmada.
- A causa da falha inicial do `spice-vdagentd`; a hipótese de que ele inicia antes da porta virtio
  estar disponível ainda precisa de teste. Não inclua `spice-vdagent` nas listas distribuídas só
  para esse experimento.

## Lacunas conhecidas

- O boot automático atual (`ifcpu64.c32`) escolhe entre amd64, i686 com PAE e i686 sem PAE; o retro
  continua manual. `ifcpu.c32` testa recursos como PAE e long mode, mas não oferece condição por
  família i586/i686. `SYSAPPEND 8` pode acrescentar `CPU=<família><recursos>` à linha de comando do
  Linux, mas isso acontece depois da escolha e do carregamento do kernel. `boot/memy-cpu.c` agora
  lê CPUID antes do Linux: long mode seleciona amd64; CPUs família 6+ vão ao i686 com ou sem PAE;
  família 5 com TSC vai ao retro. O menu de perfis fica oculto no boot normal; pressionar uma tecla
  durante a contagem regressiva abre as opções manuais. `make-disk.sh` compila o módulo COM32
  usando o `libcom32` do Syslinux instalado. O módulo foi compilado, mas ainda não foi validado
  iniciando a imagem em QEMU ou em BIOS/hardware real. Se uma CPU não couber nas classes aceitas,
  o seletor exibe uma mensagem e retorna; o retorno à tela manual ainda precisa de teste.
- As listas foram ampliadas com aplicativos de uso comum e Steam no amd64. A nova seleção ainda
  precisa ser reconstruída e medida; tamanho, dependências i386 do Steam e desempenho não foram
  verificados nesta configuração.
- Sem UEFI (só BIOS). PCs só-UEFI não vão bootar este disco ainda.
- Sem modo diagnóstico que grave logs; fica para a próxima etapa.
- A ISO não deve ser distribuída enquanto usar senha previsível e login automático. O tamanho final
  da ISO ainda precisa ser medido com `mksquashfs`, e as licenças de pacotes `contrib`/`non-free`
  precisam ser revisadas.
- O repositório antigo (`auto/`, `config/`, `build-all-in-one.sh`) não é mais usado aqui.

## Memy Windows

O componente tem um protótipo de **PE Loader x86-64** com validação de cabeçalhos, mapeamento,
relocations e inspeção de imports/exports. Também inclui uma demonstração de execução limitada a
uma fixture própria, em processo auxiliar Linux x86-64. Isso não oferece compatibilidade geral
com programas Windows nem implementa Win32 completo, DirectX ou drivers Windows. O utilitário
`memy-pe-inspect` permite inspecionar estaticamente arquivos PE sem executá-los. Consulte o
[TDD v1.2](docs/memy-windows/TDD.md) para escopo, etapas e limitações.

O componente fica em [`components/memy-windows/`](components/memy-windows/README.md) e é compilado
e testado de forma independente, usando Rust e Cargo.
Dependências só serão adicionadas aos perfis Linux após uma decisão futura de integração por
pacotes. Compatibilidade técnica com um jogo também não significa suporte oficial de seu desenvolvedor.

Registros históricos e de acompanhamento ficam em [`docs/project-notes/`](docs/project-notes/README.md);
eles não fazem parte do produto nem substituem o TDD vigente.
