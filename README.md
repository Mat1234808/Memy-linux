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
que instalar (os três perfis ou um só), o disco de destino, o nome do computador e a **senha do
usuário `user`** (sem tamanho mínimo, só não pode ser vazia; a senha padrão `memy` é trocada), apaga o disco escolhido
e instala. Disco mínimo: cerca de 22 GiB para os três perfis; para um perfil só, cerca de 12 GiB
(amd64), 8 GiB (i686) ou 6 GiB (retro).

- A ISO boota em BIOS e, se as ferramentas UEFI estiverem instaladas, em UEFI. O instalador roda em
  máquinas x86-64 (não em PCs de 32 bits).
- **Três perfis:** disco MBR, boot por BIOS/CSM (extlinux + seletor de CPU).
- **Só amd64:** GRUB com BIOS legacy e UEFI no mesmo disco, em GPT (padrão) ou MBR com partição EFI
  (para BIOS muito antiga). Layout GPT: bios_grub 1 MiB · EFI 512 MiB · `root-amd64` 10 GiB · `dados`.
  Secure Boot: o perfil traz shim e GRUB assinados pelo Debian e o kernel do backports é assinado
  (não verificado em hardware); se o instalador cair no GRUB sem assinatura, ele avisa e o Secure Boot
  precisa ficar desligado. Módulos DKMS (ex.: `broadcom-sta-dkms`) exigem cadastrar uma chave MOK. Esse modo não tem a partição
  `memy-boot`, então o `memy-snapshot` não funciona nele.
- **Só i686 ou só retro:** MBR/BIOS; todas as entradas do menu apontam para o perfil instalado.
- Parâmetros de teste novos: `memy.profiles=all|amd64|i686|retro` e `memy.table=gpt|mbr`.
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

## Licença

Código do Memy Linux: **GPL-2.0-ou-posterior** (`LICENSE`, `SPDX-License-Identifier` nos arquivos).

- `boot/com32-elf-i386.ld` é adaptado do Syslinux (© H. Peter Anvin, GPL-2.0-ou-posterior) e mantém o aviso original.
- O `memy-cpu.c32` é ligado ao `libcom32.c32` do Syslinux.
- As ISOs e os discos instalados levam pacotes do Debian (Linux, GRUB, Syslinux e outros), cada um com a sua licença; o código-fonte deles está nos repositórios do Debian. Pacotes non-free (firmware, Steam) têm termos próprios.

## Instalador: motor, instalar ao lado e retomada

- `installer/memy-engine` é o motor (etapas: partição, formatação, boot, perfis, dados). O `memy-install` só faz as perguntas.
- **Retomada:** a partir do momento em que a partição `dados` é formatada, o andamento fica gravado nela (`.memy-install/`). Se a instalação cair, o `memy-install` acha o disco, mostra o último registro e oferece continuar. O que já foi concluído é pulado; o perfil que estava sendo copiado continua pelo `rsync` (com `e2fsck` antes). Se a queda for antes disso (particionamento ou formatação da `dados`), não há o que retomar: é só rodar de novo.
- **Instalar ao lado de outro sistema** (só amd64, i686 e retro, não os três juntos): só adiciona partições em espaço livre; não apaga nem redimensiona nada. Antes de alterar, os 2 primeiros MiB do disco são salvos em `.memy-install/` na partição `dados` (restauração: `dd if=ptable-backup-first-2MiB.img of=/dev/sdX bs=1M`).
  - amd64 em disco GPT/UEFI: reaproveita a partição EFI existente, instala o GRUB em `EFI/memy` com entrada na NVRAM e o `os-prober` monta o menu (exige iniciar o instalador em UEFI).
  - amd64 em disco MBR/BIOS: GRUB no MBR (precisa de 2 entradas primárias livres e folga antes da 1ª partição).
  - i686 e retro (MBR/BIOS): o syslinux assume o MBR, a partição `memy-boot` fica ativa e o menu ganha uma entrada `chain.c32` para o outro sistema (precisa de 2 ou 3 entradas primárias livres).
  - Recusa discos com BitLocker. Desative a Inicialização Rápida do Windows antes.
- O motor usa `parted` e tenta compatibilidade com o Debian 8 (`mke2fs` com recursos opcionais, hash por `openssl`, `mkpasswd` ou `python3`), para rodar um dia no ambiente de 32 bits. **Nada disso foi testado em boot.**

## Live

- A ISO tem uma entrada "Experimentar o Memy Linux (live)": o perfil amd64 sobe pelo `live-boot` direto da ISO (`memy/live/filesystem.squashfs`, com kernel e initrd ao lado), com autologin e o ícone "Instalar o Memy Linux". O instalador de texto continua como segunda entrada.
- O `memy-live-setup.service` só roda no live (`/run/live/medium`): dá `sudo` sem senha ao `user` e cria o ícone. O launcher `memy-install-live` desliga a automontagem (udisks2) antes de abrir o instalador.
- O squashfs do amd64 existe uma vez só na ISO (no caminho do live); o motor e o `memy-snapshot` já usam esse caminho.
- **Nada disso foi testado em boot.** O amd64 precisa ser refeito (ganhou `live-boot`, `parted`, `earlyoom`).

## Instalar .deb e diagnóstico

- Duplo clique num `.deb` abre o `memy-deb-install` (terminal; `apt-get update` e depois `apt-get install` do arquivo, resolvendo dependências; em apt antigo usa `dpkg -i` + `apt-get -f install`). A associação está em `/etc/xdg/mimeapps.list`.
- As listas do apt são removidas do squashfs: num sistema recém-instalado, `sudo apt update` é o primeiro passo antes de instalar qualquer coisa pelo terminal.
- O journal agora é persistente (`/var/log/journal`), para que um travamento deixe evidência (`journalctl -b -1`). O `earlyoom` entrou no amd64 e no i686.

## Instalador gráfico

- `installer/memy-install-gui` (Python 3 + GTK 3) é o instalador do live: telas de o que instalar (três perfis, só um, disco inteiro ou ao lado de outro sistema), disco, teclado (layout e variante, aplicados já na sessão para o teste e na senha) e fuso horário, nome do computador e senha, resumo com o plano e progresso. Ele só grava uma configuração e chama o `memy-engine` por `sudo`; se achar uma instalação interrompida, oferece continuar.
- O ícone "Instalar o Memy Linux" abre o gráfico; "Instalar o Memy Linux (modo texto)" abre o de sempre. O motor grava o teclado em `/etc/default/keyboard` e o fuso em `/etc/timezone` e `/etc/localtime`.
- Ainda não tem: escolha de idioma e de nome de usuário (o usuário continua `user`, que está fixo em scripts do perfil), e criptografia.
- Driver de rede: o `options b43 allhwsupport=1` foi removido (forçar o `b43` junto do `brcmsmac` é suspeito do congelamento no MacBook). A ISO ganhou a entrada "Experimentar - sem os drivers Wi-Fi Broadcom" para testar o congelamento.
- **Nada disso foi testado.** O GTK precisa do amd64 refeito (`python3-gi`, `gir1.2-gtk-3.0`, `x11-xkb-utils`, `xkb-data`, `tzdata`).

## Nome de usuário

- O nome do usuário é escolhido na instalação (texto: `Nome de usuário`; gráfico: primeira caixa da tela do computador; automático: `memy.user=`). O padrão continua `user`.
- `/etc/memy/user` é a fonte única do nome no perfil: os três `ethereum-hw-profile` (autologin do LightDM) e o `memy-live-setup` leem dele.
- O motor renomeia **só editando arquivos** (`passwd`, `shadow`, `group`, `gshadow`, o diretório do home, os bind mounts do `fstab`, o AccountsService e caminhos `/home/<antigo>` em arquivos de texto da `.config`), sem executar nada do perfil. O UID 1000 não muda. Recusa nomes inválidos e reservados do sistema.
- Não verificado: arquivos do home de fábrica com o caminho embutido fora dos lugares acima.

## Instalador de 32 bits

- O ambiente é o **próprio perfil retro** (Debian 8, kernel 586) iniciado pelo `live-boot` em modo texto (`systemd.unit=multi-user.target memy.installer=1`); o `memy-installer.service` abre o `memy-install` no tty1. O retro fica uma vez só na ISO, em `memy/live32/filesystem.squashfs`, e o motor lê de lá.
- Menu da ISO (BIOS): a entrada "Iniciar" usa o `ifcpu64.c32` (64 bits abre o live, 32 bits abre o instalador); há também "Instalar em PC de 32 bits" e a variante segura. UEFI não tem essa entrada.
- Os squashfs do i686 e do retro agora usam **xz** (gzip no FAST), porque o kernel 3.16 não lê zstd. O amd64 continua em zstd.
- O `memy-install` e o motor procuram a mídia em `/run/live/medium` ou `/lib/live/mount/medium` (jessie). O retro ganhou `live-boot`, `parted`, `rsync`, `whois` (para o `mkpasswd`) e `kbd`.
- **Nada disso foi testado em boot.** O retro e o i686 precisam ser refeitos, e a ISO também. Não sei a RAM mínima desse ambiente.

## Cofre (criptografia sob demanda)

- `memy-cofre` (menu "Cofre (abrir/fechar)"; também `memy-cofre criar|abrir|fechar|estado`) cria e abre um cofre cifrado: um arquivo **LUKS1** em `/dados/Cofre/cofre.img`, com `ext4` dentro. A senha é pedida só ao abrir; fechar desmonta e tranca. LUKS1 de propósito, para abrir nos três perfis (kernel 3.16 e cryptsetup do Debian 8 não leem LUKS2).
- Abre sem root pelo `udisksctl`; se o udisks recusar, usa `sudo -A` com pedido de senha em janela (`memy-askpass`, zenity). Criar sempre usa `sudo`.
- Ao criar: escolhe o tamanho (preenchido de uma vez, limitado pelo espaço livre de `/dados`) e, se quiser, gera uma **chave de recuperação** (segundo slot do LUKS), mostrada uma vez. Esquecer a senha sem essa chave perde o cofre.
- Só protege o que está dentro do cofre. Não cifra o sistema, o home nem `/dados` fora dele; programas podem deixar cópias temporárias fora. Em CPU sem AES-NI a cifra é lenta. Sem redimensionamento nem trancamento automático por inatividade.
- Só funciona no sistema instalado (`/dados`); no live não há essa pasta.
- Pacotes: `cryptsetup`, `udisks2`, `zenity` nos três perfis. **Nada disso foi testado.**

