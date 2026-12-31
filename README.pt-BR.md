<div align="center">

<img src="cliente/app/icono/logo.png" alt="Logo do PdP HaxApp" width="180">

# PdP HaxApp

**Cliente de HaxBall para Windows: leve, com estádio em 3D, Futebol 3D e análise de partidas.**

[Español](README.md) · [English](README.en.md) · **Português (Brasil)**

**[Baixar](../../releases/latest)** · **[Trailer](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[Trailer do Futebol 3D](../../releases/download/v1.3.0/RSx3D-trailer.mp4)** · **[Tutorial](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)** (textos em espanhol)

</div>

![Menu principal](docs/imagenes/menu-pt.jpg)

> Projeto **não oficial**, sem relação com o HaxBall nem com seu autor. Não tem trapaças nem vantagens sobre outros jogadores.

**Conteúdo:** [Recursos](#recursos) · [Futebol 3D](#futebol-3d) · [Requisitos](#requisitos) · [Instalação](#instalação) · [Controles](#controles) · [Privacidade e segurança](#privacidade-e-segurança) · [Ajuda](#ajuda) · [Desenvolvimento](#desenvolvimento)

## Recursos

- **Salas:** acesso às mesmas salas do site e criação de salas próprias, com mapas `.hbs`, senha e ferramentas de administração.
- **Jogabilidade:** a mesma resposta do HaxBall, com extrapolação configurável e monitor de conexão.
- **Real Soccer:** a bola só aparece fora quando a sala confirma a saída, mesmo com extrapolação alta.
- **Três modos gráficos:** Clássico, com a aparência original do HaxBall; Leve, de cores lisas, e Experimental, com volume e estádio em 3D.
- **Estádio em 3D:** dez estádios, jogadores com número, cinco câmeras, torcida com som e cinco níveis de qualidade.
- **Futebol 3D:** partidas de 4 contra 4 com altura, contra o programa ou com amigos por meio de um link.
- **Unreal Engine (opcional):** o Futebol 3D com jogadores, gramado, torcida e iluminação mais realistas.
- **Análise:** estatísticas, mapa de calor, evolução e recomendações a partir das gravações.
- **Gravação:** partidas completas, replay dos gols e clipes automáticos.
- **Dois menus:** moderno e clássico, cada um com sua própria barra de partida para gravar, conversar, ajustar o som e abrir o menu.
- **Personalização:** oficina de skins por camadas, editor de avatar, 32 rostos ajustáveis para o Futebol 3D, 18 placares, 41 comemorações, teclas e controle da música.
- **Idiomas:** espanhol, inglês e português do Brasil.

![Uma partida](docs/imagenes/partida-pt.jpg)

![Oficina de skins](docs/imagenes/taller-pt.jpg)

## Futebol 3D

![Futebol 3D](docs/imagenes/futbol3d.jpg)

Real Soccer com altura: corrida, salto, cruzamentos, cabeceios, botes e laterais cobrados com as mãos. Inclui árbitro, cartões, goleiro, animações realistas, comemorações, treino e três níveis de dificuldade.

Fica em **Jogar → Futebol 3D**. Joga-se com mouse e teclado, só com teclado ou com controle. Para jogar com amigos, todos precisam da 1.5.3 ou posterior.

### Com Unreal Engine

![Futebol 3D com Unreal](docs/imagenes/unreal.jpg)

Há duas formas de instalar:

- **Pelo aplicativo:** **Ajustes → Mais opções → Desempenho → Motor Unreal** (no menu clássico, **Ajustes → Desempenho**). São analisados a placa de vídeo, a memória e o disco, o aplicativo indica se vale a pena instalar e em qual qualidade começar, e o download é verificado. Se for interrompido, continua de onde parou.
- **Manualmente:** baixe `PdP-HaxApp-…-Unreal.zip` e descompacte a pasta inteira.

O motor é escolhido nessa mesma seção. Só muda o desenho: joga-se nas mesmas salas e com os mesmos ajustes. Se o motor não puder abrir, continua o de sempre.

| Qualidade | Memória da placa de vídeo |
|---|---|
| Mínima | 2 GB, DirectX 11 |
| Leve | 4 GB |
| Média | 6 GB |
| Alta e Ultra | 8 GB |

Pede 8 GB de memória e 1,5 GB de disco. São estimativas a partir de uma GeForce RTX 5060, a única placa testada até agora.

## Requisitos

| | HaxBall | Futebol 3D, mínimo | Futebol 3D, recomendado |
|---|---|---|---|
| **Sistema** | Windows 10 ou 11, 64 bits | Windows 10 ou 11, 64 bits | Windows 10 ou 11, 64 bits |
| **Processador** | 2 núcleos | 4 threads, 2,5 GHz | 4 núcleos, 3 GHz |
| **Memória** | 4 GB | 4 GB | 8 GB |
| **Placa de vídeo** | DirectX 11 ou OpenGL 2.1 | DirectX 11 ou OpenGL 3.3: GeForce GT 1030, Radeon Vega 8 ou Intel Iris Xe | GeForce GTX 1650, Radeon RX 570 ou superior |
| **Disco** | 100 MB | 100 MB | 100 MB |
| **Qualidade esperada** | — | Leve, 720p, 60 FPS | Média, 1080p, 60 FPS |

Os requisitos do Futebol 3D são estimativas a partir de medições próprias. **Ajustes → Imagem → Medir agora** escolhe a melhor configuração para o seu PC. Em placas com OpenGL 3.1 ou 3.2 ele também abre, com qualidade reduzida e sem garantia de fluidez.

## Instalação

| Arquivo | Uso |
|---|---|
| `PdP-HaxApp-…-setup.exe` | Instalador. Não pede permissão de administrador. |
| `PdP-HaxApp-…-portable.zip` | Portátil: descompacte e abra `PdP HaxApp.exe`. |
| `PdP-HaxApp-…-Unreal.zip` | Portátil com o motor Unreal. Cerca de 890 MB. |

Todos estão na [página de downloads](../../releases/latest). O aplicativo avisa das versões novas e atualiza com um botão. O motor Unreal pode ser adicionado depois, sem reinstalar.

### Aviso do Windows SmartScreen

O programa não tem assinatura digital, então o Windows pode mostrar "O Windows protegeu o computador". Confira se o download veio deste repositório e clique em **Mais informações → Executar assim mesmo**. Não é preciso desativar o antivírus.

## Controles

### HaxBall

| Tecla | Ação |
|---|---|
| WASD ou setas | Mover-se |
| X, Espaço, Ctrl ou Shift | Chutar |
| V / B | Câmera / bonecos (estádio 3D) |

### Futebol 3D

| Ação | Mouse e teclado | Só teclado | Controle |
|---|---|---|---|
| Mover-se | WASD | WASD ou setas | Analógico esquerdo |
| Mirar | Cursor | Direção do movimento | Analógico direito |
| Chutar; segurando, mais forte | Clique direito | K ou X | B |
| Passe rasteiro | Clique esquerdo | J ou C | A |
| Passe pelo alto; segurando, mais longe | E | L | X |
| Passe em profundidade | Q | Z | Y |
| Desarme em pé, sem a bola | Clique esquerdo | J ou C | B |
| Carrinho, sem a bola | Clique direito | K ou X | X |
| Cabeceio, com bola alta | Clique direito ou esquerdo | K ou J | B ou A |
| Correr | Shift | Shift | RT |
| Pular | Espaço | Espaço | RB |
| Proteger a bola | Ctrl | Ctrl | LT |
| Câmera | V | V | View |

### Em ambos

| Tecla | Ação |
|---|---|
| Enter ou Tab | Chat |
| F9 / F11 | Gravar / tela cheia |
| Esc | Menu |
| Ctrl + K | Buscar, no menu principal |

Podem ser trocadas em **Ajustes → Teclas**. O controle precisa ser compatível com XInput, como os de Xbox.

## Privacidade e segurança

- Sem anúncios nem estatísticas de uso. Suas gravações e análises não saem do seu PC.
- Conecta-se aos servidores do HaxBall (salas, sons e texturas do modo Clássico), ao anfitrião da sala, a `stun.l.google.com` para ligar os dois computadores e ao GitHub para procurar versões novas (dá para desativar).
- Como no site do HaxBall, o anfitrião da sala pode ver seu endereço IP.
- Os ajustes ficam em `%APPDATA%\haxball-cliente`, as gravações em `Documentos\HaxBall` e as chaves no Gerenciador de Credenciais do Windows. Ao desinstalar, não são apagados.

### Verificar um download

Compare a impressão do arquivo com a de `SHA256SUMS.txt`, na página de downloads:

```powershell
Get-FileHash .\PdP-HaxApp-*
```

## Ajuda

- **A janela do captcha não abre:** instale o [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/).
- **Erro de OpenGL ao abrir:** instale o driver do fabricante da sua placa de vídeo.
- **Outro problema:** abra uma [Issue](../../issues) com o que aparece em **Ajustes → Conexão → Ver registros**. Não envie os arquivos da pasta `separadas`: eles têm nomes e chat de outras pessoas.

## Desenvolvimento

Escrito em [Rust](https://rustup.rs). Este repositório contém o código aberto do cliente de HaxBall, atualizado para a versão 1.5.3. O **Futebol 3D**, o menu e os motores gráficos e estádios incorporados desde a 1.4.0 são de código fechado e são distribuídos somente nos downloads oficiais.

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [Arquitetura e testes](cliente/README.md) (em espanhol)
- [Analisador anterior](docs/analizador.md) (Electron, em espanhol)

Unreal® Engine é uma marca da Epic Games, Inc. nos Estados Unidos e em outros países. As licenças de terceiros vão em `LICENSES.txt`, dentro de cada download.
