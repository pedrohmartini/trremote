# TrRemote (trremote)

Controle remoto para servidores Transmission, reescrito em Rust (GTK 4 + libadwaita) a partir do
[transmission-remote-gtk](https://github.com/transmission-remote-gtk/transmission-remote-gtk) (C/GTK 3).
Binário `trr`, ID `io.github.pedrohmartini.TrRemote`. Distribuído como `.deb`.
Licença GPL-2.0-or-later (herdada do original).

## Como trabalhar

- Interface, mensagens e documentação em **português do Brasil**; código e identificadores em inglês;
  comentários em português.
- Mantenha **todas as funções do original** (decisão do usuário). Colunas da lista iguais às do original.
- Tema claro/escuro segue o do GNOME (`adw::ColorScheme::Default`); não forçar escuro.
- Faça commit e push somente quando o usuário pedir.

## Plataforma e limites

- Alvos: Ubuntu 24.04 e 26.04, Linux Mint 22, Debian 13 e testing (mais antigos são bônus).
- Use apenas APIs do **GTK 4.14 e libadwaita 1.5** (nível do 24.04). Não suba as features
  `v4_14` e `v1_5` do `Cargo.toml` (ex.: `adw::InlineViewSwitcher` é 1.7 — use `ViewSwitcher`).
- Rede pela RPC JSON do Transmission (`reqwest` + `rustls`, protocolo legado, RPC 2.x–4.x).
  `trackerList` só com `rpc-version >= 17`; abaixo disso, `trackerAdd/Remove/Replace`.

## Comandos

```sh
cargo run                       # app (instância única: com ele aberto, só traz a janela existente)
cargo test                      # testes
./gerar-deb.sh                  # gera e testa o .deb nos 5 alvos (Docker)
```

- Depuração visual sem abrir uma segunda janela interativa: `TRR_SCREENSHOT=arquivo.png`
  (+ `TRR_SCREENSHOT_SELECT=<linha>`, `TRR_SCREENSHOT_TAB=<aba>`, `TRR_SCREENSHOT_ACTION=<ação, sem o "win.">`)
  roda como instância separada, salva a imagem da janela em ~5 s e sai. Use `TRR_CONFIG=<arquivo>`
  para não mexer na configuração real do usuário.
- O `.deb` é gerado **somente** por `./gerar-deb.sh`: compila em Ubuntu 24.04, instala e abre a janela
  em Ubuntu 24.04 e 26.04, Mint 22.3, Debian 13 e testing, e só então grava em `dist/`. Não crie outro
  caminho de empacotamento nem gere o pacote no host.
- `gerar-deb.sh` e `empacotamento/` (`Dockerfile`, `montar.sh`, `testar.sh`, `bump-versao.sh`) são
  **cópias idênticas** dos do Super AloLinux (`../super-alolinux`) e do Super RDP. Não altere aqui;
  se precisar mudar, mude lá e copie. O que é deste projeto fica em `empacotamento/projeto.conf`.
- **Versionamento:** SemVer `0.MINOR.PATCH`. Ao concluir algo que muda o comportamento, **proponha** a
  versão, escreva a entrada no `CHANGELOG.md` e **peça confirmação** antes de rodar
  `empacotamento/bump-versao.sh X.Y.Z` (commit + tag, sem push).

## Estrutura

| Arquivo | Responsabilidade |
| --- | --- |
| `src/rpc/` (lib) | Cliente da RPC (token 409, auth, todos os métodos) e tipos (`Torrent`, `Session`…) |
| `src/torrent_file.rs` (lib) | Leitura de `.torrent` (bencode) para o diálogo de adicionar |
| `src/config.rs` (lib) | `ConnectionConfig`; `.env` só é importado na primeira execução |
| `src/settings.rs` | Perfis, preferências e estado da janela em `~/.config/trremote/settings.json` (0600) |
| `src/window.rs` | Janela principal, atualização periódica, ações, perfis, bandeja, notificações |
| `src/columns.rs` | Colunas da lista (mesmas do original) e renderização das células |
| `src/sidebar.rs`, `src/filters.rs` | Barra lateral e filtros (status, tracker, pasta) |
| `src/details.rs`, `src/files.rs`, `src/table.rs` | Painel de detalhes: Geral, Arquivos (árvore), Peers, Trackers, Velocidade |
| `src/graph.rs` | Gráfico de velocidade (Cairo) |
| `src/dialogs/` | Adicionar, propriedades, preferências (app e servidor), mover, estatísticas, sobre |
| `src/tray.rs` | Ícone na bandeja (StatusNotifierItem via `ksni`); só minimiza se a bandeja existir de fato |
| `src/runtime.rs` | Ponte tokio ↔ loop do GTK (`spawn(fut, done)`) |
