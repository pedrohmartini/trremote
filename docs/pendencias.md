# Pendências

> Anotado em 05/12/2026, ao fim da primeira rodada (fases 1 a 5 concluídas, versão 0.1.0).
> Apague cada item quando resolver.

## Publicar no GitHub (decidir antes de deixar público)

A licença permite publicar (GPL-2.0-or-later, a mesma do original). O que falta:

- [ ] O repositório `github.com/pedrohmartini/trremote` está **privado**; torná-lo público quando
  terminar os testes abaixo. Depois, publicar o `.deb` numa release (o README aponta para `releases`).

Já conferido: as 223 dependências têm licenças permissivas compatíveis com a GPL (MIT, Apache, BSD,
ISC, Unicode-3.0, CDLA-Permissive-2.0). O `.env`, a configuração real e as capturas de tela (que mostram
os nomes dos torrents) ficam fora do repositório.

## Testar manualmente

Nada disto foi testado de verdade, porque altera torrents ou depende de cliques. Use um torrent pausado
para não atrapalhar os outros.

- [ ] Iniciar, pausar, remover e remover apagando os dados.
- [ ] Adicionar `.torrent` e link magnet pelo app, escolhendo pasta, arquivos e prioridade.
- [ ] Aba Arquivos: marcar/desmarcar, prioridade, renomear e o **menu do botão direito**.
- [ ] Aba Trackers: adicionar, editar e remover.
- [ ] Salvar Propriedades do torrent e Preferências do servidor (só o que mudou é enviado).
- [ ] Mover dados, fila, verificar, reanunciar, copiar link magnet.
- [ ] Velocidade alternativa (botão da folha na barra de status).
- [ ] Popup do gráfico global (clicar nas velocidades da barra de status).
- [ ] Trocar entre dois servidores (Menu → Servidor) e conectar/desconectar.
- [ ] Com o `.deb` instalado: ícone no menu de aplicativos, notificações de "adicionado" e "concluído",
  abrir `.torrent` e `magnet:` pelo sistema.
- [ ] Ícone na bandeja: precisa da extensão AppIndicator (o GNOME deste computador não tem).

## Diferenças em relação ao original (decidir se fazem falta)

- Sem busca de país dos peers (GeoIP), que no original era opcional.
- Sem a opção "tentativas" de reconexão: o app tenta de novo a cada atualização.

## Versão

- A 0.1.0 (já com o nome TrRemote) é a primeira versão, tag `v0.1.0`. Próximas mudanças: proponha a
  versão no `CHANGELOG.md` e rode `empacotamento/bump-versao.sh` (exige o repositório sem alterações
  pendentes).
