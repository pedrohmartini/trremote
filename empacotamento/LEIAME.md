# TrRemote

Controle remoto para um servidor Transmission (o `transmission-daemon` ou o próprio
Transmission com a interface web ligada).

## Primeiro uso

1. Abra **TrRemote** no menu de aplicativos (ou rode `trr`).
2. Abra **Menu → Preferências → Conexão** (Ctrl+,) e preencha o servidor, a porta
   (normalmente 9091), o usuário e a senha da RPC do Transmission.
3. Feche a janela de preferências: o programa conecta ao perfil em uso.

Dá para cadastrar vários servidores (perfis) e trocar em **Menu → Servidor**.
A configuração, com as senhas, fica em `~/.config/trremote/settings.json`,
legível só pelo seu usuário.

## Abrir .torrent e links magnet

O programa aparece em "Abrir com" para arquivos `.torrent` e links `magnet:`. Para que
seja o padrão:

    xdg-mime default io.github.pedrohmartini.TrRemote.desktop \
        application/x-bittorrent x-scheme-handler/magnet

## Bandeja do sistema

Opcional, em **Preferências → Geral**. Aparece no Ubuntu (a extensão AppIndicator já vem
ligada), no Mint e no KDE. No GNOME puro (Debian) instale
`gnome-shell-extension-appindicator` **e ligue-a**:
`gnome-extensions enable ubuntu-appindicators@ubuntu.com`. Sem a bandeja, fechar a janela
encerra o programa.
