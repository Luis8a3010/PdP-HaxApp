<div align="center">

<img src="cliente/app/icono/logo.png" alt="Logo do PdP HaxApp" width="220">

# PdP HaxApp

**Jogue HaxBall em um programa leve para Windows e veja o que dá para melhorar nas suas partidas.**

[Español](README.md) · [English](README.en.md) · **Português (Brasil)**

### [Baixar a última versão](../../releases/latest)

[![Trailer do PdP HaxApp](docs/imagenes/video.jpg)](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)

**[Trailer, 45 segundos](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[Tour completo, 3:12](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)** (textos em espanhol)

</div>

![Menu principal](docs/imagenes/menu-pt.jpg)

> O PdP HaxApp **não é oficial**: não tem relação com o HaxBall nem com seu autor. Não tem trapaças nem vantagens sobre outros jogadores.

## O que você pode fazer

- **Jogar** nas mesmas salas do site, com seu nick e seu avatar.
- **Criar salas** e administrá-las, com mapas `.hbs`.
- **Gravar partidas** e assistir de novo.
- **Analisar suas partidas:** estatísticas, mapa de calor, evolução e dicas.
- **Escolher o visual:** três modos gráficos, 18 placares, estádios em 3D no estilo de dez famosos, skins que só você vê e as letras do seu jeito.
- **Jogar em 3D:** bonecos com sua camisa e seu número em vez de fichas, cinco câmeras, até em primeira pessoa, e qualidade Leve, Média ou Máxima.
- **Ver os gols de novo:** replay quando sai um gol e clipes que se salvam sozinhos.
- **Controlar sua música** do Spotify, do navegador ou de uma pasta sua, sem sair do jogo.
- **Escolher como responde:** jogabilidade PdP, com os movimentos suavizados e ajuda nos passes, ou Clássica, que responde na hora. Mude em **Ajustes → Conexão**.
- **Ficar em dia:** avisa quando há uma versão nova, conta o que ela traz e atualiza com um botão, se você quiser.
- **Usar no seu idioma:** espanhol, inglês ou português do Brasil.

![Uma partida](docs/imagenes/partida-pt.jpg)

### O estádio em 3D

![O estádio em 3D com bonecos](docs/imagenes/estadio.jpg)

Vá em **Ajustes → Gráficos → Experimental** e ligue **Estádio 3D**. Na partida, **B** troca as fichas por bonecos e **V** passa de uma câmera para outra: Clássica, Televisão, À beira do campo, Atrás do seu jogador e Primeira pessoa. Se o PC não der conta, baixe a qualidade para Leve ou fique no Clássico, que é como começa.

## Instalar

Você precisa do Windows 10 ou 11 de 64 bits. Na [página de downloads](../../releases/latest) há duas opções:

| Arquivo | Para quem |
|---|---|
| `PdP-HaxApp-…-setup.exe` | **Instalador.** O mais prático: cria o atalho e pode ser desinstalado pelo Windows. Não pede permissão de administrador. |
| `PdP-HaxApp-…-portable.zip` | **Portátil.** Descompacte onde quiser e abra `PdP HaxApp.exe`. |

Na primeira vez ele pede um nick. Depois, **Jogar**, escolha uma sala e pronto.

### O Windows diz que protegeu meu PC

É normal. Esse aviso azul aparece em programas sem uma assinatura digital paga, e este não tem. Não quer dizer que encontrou um vírus.

1. Confira se você baixou desta página do GitHub. Para ter certeza total, veja [como conferir](#conferir-se-é-o-original).
2. Clique em **Mais informações**.
3. Clique em **Executar assim mesmo**.

Não é preciso desativar o antivírus. Se alguém pedir isso para instalar, não é este programa.

## Teclas

| Tecla | O que faz |
|---|---|
| WASD ou setas | Mover |
| X, espaço, Ctrl ou Shift | Chutar |
| Enter ou Tab | Escrever no chat |
| Esc | Times, ajustes e sair |
| F5, F6, F7 | Música anterior, pausar ou continuar, próxima |
| F9 | Gravar |
| F11 | Tela cheia |
| 0 a 7, ou a roda do mouse | Aproximar ou afastar a câmera |
| V | Trocar de câmera, com o estádio 3D |
| B | Fichas ou bonecos, com o estádio 3D |
| Ctrl + C | Copiar o que você marcou no chat |

As teclas de mover, chutar, da música e do estádio podem ser trocadas em **Ajustes**. O idioma fica em **Ajustes → Tela**.

## É seguro?

Todo o código está aqui, para qualquer pessoa ler. Isto é o que ele faz e o que não faz:

- **Não pede permissão de administrador** e não abre sozinho com o Windows.
- **Não tem anúncios** nem envia estatísticas de uso a ninguém.
- **Seus replays, gravações e análises não saem do seu PC.**
- **Ele se conecta** aos servidores do HaxBall, ao PC de quem criou a sala e a um servidor público do Google (`stun.l.google.com`), que serve para os dois PCs se encontrarem. Se uma sala pedir captcha, a página oficial do HaxBall se abre e você resolve.
- **Pergunta ao GitHub se há uma versão nova** ao abrir, sem enviar nada seu. Não instala nada até você apertar o botão, e antes confere se o download é o publicado. Desligue em Ajustes → Partida.
- **Como no site do HaxBall**, a conexão é direta entre jogadores: o PC de quem criou a sala pode ver seu endereço IP.

| O que ele guarda | Onde |
|---|---|
| Ajustes, análises e registros de falhas | `%APPDATA%\haxball-cliente` |
| As chaves dos seus perfis, criptografadas | Gerenciador de Credenciais do Windows |
| Gravações e mapas | `Documentos\HaxBall` |

A versão portátil usa as mesmas pastas. Ao desinstalar, nada disso é apagado, caso você volte. Se não quiser, pode apagar essas pastas por conta própria.

### Conferir se é o original

Cada versão traz um arquivo `SHA256SUMS.txt` com a impressão digital de cada download. Abra o PowerShell na pasta onde você baixou e digite:

```powershell
Get-FileHash .\PdP-HaxApp-*
```

Se aparecer o mesmo código do `SHA256SUMS.txt`, o arquivo é idêntico ao publicado. Tanto faz se as letras aparecem em maiúsculas.

Os downloads são feitos pelo GitHub a partir deste código, não no PC de alguém, e o GitHub deixa assinado de qual versão do código saiu cada um. Com o programa [`gh`](https://cli.github.com) dá para conferir assim, com o nome do seu arquivo e o deste repositório:

```powershell
gh attestation verify ARQUIVO --repo USUARIO/REPOSITORIO
```

## Perguntas frequentes

**Posso ser banido por usar?** Cada sala decide quem entra. O programa envia à sala o mesmo que o site: movimentos, chutes e chat.

**Os outros veem minhas skins ou meu placar?** Não. Só mudam o que você vê.

**A janela do captcha não abre.** Instale o [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), que é gratuito. O Windows 11 já traz.

**Algo falhou.** Em **Ajustes → Conexão → Ver registros** está o que aconteceu. Conte em [Issues](../../issues), mas não envie os arquivos da pasta `separadas`: eles têm nomes e chat de outras pessoas.

## Para programadores

É escrito em [Rust](https://rustup.rs). Para compilar e abrir:

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [Como é feito e como testar](cliente/README.md) (em espanhol)
- [O analisador anterior](docs/analizador.md), feito com Electron (em espanhol)

As licenças das bibliotecas usadas estão em `LICENSES.txt`, dentro de cada download.
