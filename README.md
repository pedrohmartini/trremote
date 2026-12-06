# TrRemote

Controle remoto para servidores [Transmission](https://transmissionbt.com/): gerencie pela rede os
torrents de um `transmission-daemon` (ou do Transmission com o acesso remoto ligado), num aplicativo
nativo para o GNOME, feito em Rust com GTK 4 e libadwaita.

> **Projeto não oficial.** O TrRemote não tem ligação com o projeto Transmission nem com o
> transmission-remote-gtk. "Transmission" é usado aqui só para dizer com qual servidor ele conversa.

## Funções

- Lista de torrents com ordenação, busca e colunas configuráveis.
- Barra lateral com filtros por status, tracker e pasta.
- Detalhes do torrent: Geral, Arquivos (baixar/ignorar, prioridade, renomear), Peers, Trackers
  (adicionar, editar, remover) e gráfico de velocidade.
- Adicionar arquivos `.torrent` e links magnet, escolhendo pasta, arquivos e prioridade; abrir direto
  pelo sistema.
- Propriedades do torrent, mover dados, fila, verificar, reanunciar e copiar link magnet.
- Preferências completas do servidor, estatísticas e velocidade alternativa.
- Vários servidores (perfis), notificações e ícone na bandeja (opcional).
- Tema claro/escuro acompanhando o sistema.

Funciona com servidores Transmission 2.x a 4.x.

## Instalação

Baixe o `.deb` da página de [releases](https://github.com/pedrohmartini/trremote/releases) e instale:

```sh
sudo apt install ./trremote_*_amd64.deb
```

Testado no Ubuntu 24.04 e 26.04, Linux Mint 22 e Debian 13 e testing (64 bits).

Abra **TrRemote** no menu de aplicativos (ou rode `trr`), vá em **Menu → Preferências → Conexão**
(Ctrl+,) e informe o servidor, a porta (normalmente 9091), o usuário e a senha da RPC.

A configuração, com as senhas, fica em `~/.config/trremote/settings.json`, legível só pelo seu usuário.

### Abrir .torrent e links magnet

O TrRemote aparece em "Abrir com" para arquivos `.torrent` e links `magnet:`. Para torná-lo o padrão:

```sh
xdg-mime default io.github.pedrohmartini.TrRemote.desktop \
    application/x-bittorrent x-scheme-handler/magnet
```

### Bandeja do sistema

Opcional, em **Preferências → Geral**. Funciona no Ubuntu, no Mint e no KDE. No GNOME puro (Debian),
instale `gnome-shell-extension-appindicator` e ligue a extensão. Sem a bandeja, fechar a janela
encerra o programa.

## Compilar

Precisa de Rust estável e das bibliotecas de desenvolvimento do GTK 4 (4.14 ou mais novo) e da
libadwaita (1.5 ou mais novo):

```sh
sudo apt install build-essential libgtk-4-dev libadwaita-1-dev
cargo run           # roda o app
cargo test          # testes
./gerar-deb.sh      # gera o .deb e o testa nos sistemas suportados (precisa de Docker)
```

## Créditos

O TrRemote é uma implementação nova em Rust inspirada no
[transmission-remote-gtk](https://github.com/transmission-remote-gtk/transmission-remote-gtk), cujas
funções e organização da interface serviram de referência. Obrigado aos autores do original.

## Licença

[GPL-2.0-or-later](LICENSE), a mesma do transmission-remote-gtk.
