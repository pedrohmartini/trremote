# Changelog

Versionamento [SemVer](https://semver.org/lang/pt-BR/) com `0.`: **MINOR** para funcionalidade
nova, **PATCH** para correção e ajuste de texto/layout. A versão fica no `Cargo.toml`; cada
release ganha a tag `vX.Y.Z` (veja `empacotamento/bump-versao.sh`).

## [0.1.2] — 2026-12-08

- Corrige o redimensionamento da última coluna da lista de torrents. A coluna "Nome" deixa de se
  esticar sozinha: a largura dela é a que você ajustar.

## [0.1.1] — 2026-12-08

- Corrige a falha de conexão ("resposta inválida: invalid type: floating point") com servidores
  que mandam números inteiros como decimais (ex.: `100.0`).

## [0.1.0] — 2026-12-05

Primeira versão do **TrRemote**: implementação nova em Rust (GTK 4 + libadwaita), inspirada no
transmission-remote-gtk. Comando `trr`; projeto não oficial, sem ligação com o Transmission.

- Lista de torrents com as mesmas colunas do original (as extras se ligam no menu), ordenação,
  busca e barra lateral com filtros por status, tracker e pasta.
- Detalhes do torrent selecionado: Geral, Arquivos (baixar/ignorar, prioridade, renomear),
  Peers (com nome do host) e Trackers (adicionar, editar, remover).
- Adicionar arquivos .torrent e links magnet, escolhendo pasta, arquivos e prioridade;
  abrir direto pelo sistema.
- Propriedades do torrent, mover dados, fila, verificar, reanunciar e copiar link magnet.
- Preferências do servidor completas, estatísticas e velocidade alternativa.
- Vários perfis de servidor, notificações, ícone na bandeja (opcional) e o estado da janela e
  das colunas guardado entre execuções.
- Tema claro/escuro acompanhando o sistema.
