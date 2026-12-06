# hope — design da v1

*made by Pakenome · documento de design · 2026-12-06*

Protótipos de referência (abrir no navegador):
- `docs/design/prototipo-hope.html`: frente, parte de trás, cortina, cabos e knobs, tudo interativo (sem som)
- `docs/design/portal-reage-ao-som.html`: como o portal lê o áudio (espectro, brilho, volume)
- `docs/design/limao.html`: o limão. **Escolhido: B, folha preta.**

---

## 1. O que é e por quê

O **hope** é um plugin de efeito para o FL Studio que **reamostra** o som. Ele captura o áudio que passa e o transforma com granular, chorus, delay e reverb, numa cadeia que você monta com cabos, como no Modular e no VCV Rack. A referência de *vibe* é o Output Portal, mas com identidade própria.

O Pakenome quer um plugin **com a cara dele**: branco, knobs pretos com lua crescente azul, um limão como botão e assinatura em caligrafia. Ele precisa ser fácil na frente (um X/Y grande e poucos knobs) e profundo atrás (caixas e cabos).

Ele desenvolve no **Arch Linux** e usa o FL Studio em **outro PC, com Windows**.

## 2. Metas, não-metas, anti-metas

**Metas da v1**
- Um efeito estéreo que carrega no FL Studio (Windows, VST3) e no Carla (Linux, VST3/CLAP), além de uma versão standalone com JACK para usar com o VCV Rack.
- Frente: portal animado que segue o som, X/Y, CAPTURAR, VINTAGE, MIX, VOLUME, PAN e STEREO.
- Atrás: caixas de som e de modulação ligadas por cabos e editáveis pelo usuário.
- Presets de fábrica que já soam bem ao abrir, e presets do usuário.
- Leve: a animação nunca pode atrapalhar o áudio.

**Não-metas da v1**
- Publicar no GitHub ou ter CI. A v1 é feita e testada localmente, e o GitHub vem depois.
- Versão para macOS.
- Os extras do "nível 4" da modulação: sequência de passos, acaso, mistura e MIDI.
- Arrastar o áudio processado para a playlist do FL (a opção 3 do resample).

**Anti-metas** (seria um fracasso mesmo funcionando)
- Pesar no PC: travar o FL, estalar o áudio ou esquentar a CPU por causa da animação.
- Ficar com cara de plugin genérico ou de cópia do Portal.
- Um cabo ou knob mal ligado gerar microfonia infinita ou um estouro de volume.
- Abrir um preset de fábrica e ele soar ruim ou mudo.

## 3. Restrições

- **Máquina de desenvolvimento:** Arch Linux, 4 núcleos, **3,7 GB de RAM**, Intel HD 620. A compilação precisa caber nisso. Use `CARGO_BUILD_JOBS=2` e um único diretório `target/` compartilhado, sem builds paralelas de cópias do repositório.
- **Teste no Linux:** Carla 2.5.10 já instalado e PipeWire com JACK. O VCV Rack 2.6.6 é ligado pelo JACK.
- **Teste no FL:** num PC Windows separado. A v1 precisa gerar um `hope.vst3` de Windows **aqui no Arch**, por compilação cruzada, para levar por pendrive ou nuvem.
- **Linguagem:** Rust, escolha do Pakenome.
- **Licença:** antes de qualquer publicação, conferir a licença das dependências. Os bindings VST3 usados pelo nih-plug historicamente obrigavam a usar GPLv3. Isso não bloqueia a v1, mas precisa estar resolvido antes de subir.

## 4. Abordagens consideradas

**Linguagem:** C++ com JUCE ou Rust com nih-plug. **Escolhido: Rust com nih-plug** (decisão do Pakenome). O nih-plug exporta VST3, CLAP e standalone com JACK a partir do mesmo código.

**Tela:**
- **egui, escolhido.** Desenha tudo por código (portal, cabos, knobs, cortina) e é o mais usado com o nih-plug.
- **vizia, descartado.** Estilo parecido com CSS, mas a documentação é fraca e não ajuda num visual todo desenhado à mão.
- **webview, descartado.** É o mais pesado e costuma dar problema no Linux e no Wine.

**Automação no FL:**
- **A · Frente + 8 macros, escolhido.** O FL vê X, Y, MIX, VOLUME, PAN, STEREO, CAPTURAR, VINTAGE e MACRO 1–8. Atrás, qualquer knob pode ser ligado a uma macro, ao X ou ao Y.
- **B · Tudo automatizável, descartado.** Seriam centenas de parâmetros genéricos ("Caixa 3 · Knob 2").

**Movimento:** quatro níveis foram apresentados. **Escolhido o nível 3:** caixas de modulação (LFO e Segue Volume) com cabos até qualquer knob.

**Resample:** três sentidos foram apresentados. **Escolhidos o 1 (capturar e congelar) e o 2 (modo vintage).**

## 5. O que foi decidido

### 5.1 Frente (fixa, retângulo em pé, ~360×510 px lógicos)
De cima para baixo, tudo centralizado num mesmo eixo:

1. **Topo:** o **limão inteiro** à esquerda (é o botão que abre a parte de trás), a palavra **hope** em sans-serif bold, e à direita o **botão de salvar** com borda e ícone preto/azul.
2. **Preset:** `◀ NOME ▶`, com o nome centralizado exatamente entre as setas. As setas passam de preset.
3. **Portal** (~150 px), dentro de um contorno circular fininho. Ver §5.4.
4. Uma linha discreta: `X → granular tam · Y → reverb tam`.
5. Duas pílulas: **● CAPTURAR** e a chave **VINTAGE**.
6. Quatro knobs: **MIX** (% de efeito), **VOLUME** (dB de saída), **PAN** e **STEREO**. MIX e VOLUME são separados.
7. **"made by Pakenome"** na fonte **Pinyon Script** (SIL OFL, pode ir embutida).

**Cores:** fundo `#f7f7f4`, borda `#d6d6cf`, tinta `#111`, azul `#1f6bff`, amarelo do limão `#ffd82a`.

**Knob:** um círculo preto com uma **lua crescente azul** como marcador, que gira de −135° a +135°. Arrastar para cima ou para baixo muda o valor. **Dois cliques voltam ao valor do preset atual** (não a um valor genérico). Enquanto arrasta, o valor aparece em azul.

### 5.2 Troca entre frente e trás: a cortina
- Clicar no **limão inteiro** faz a parte de trás **descer como uma persiana** (~0,7 s, ease in-out), e o limão vira o **limão cortado**.
- Clicar no limão cortado faz a cortina subir e volta para a frente.
- Não há abas nem textos "frente/trás".

### 5.3 Parte de trás
O mesmo topo e o mesmo seletor de preset, seguidos da área de caixas, do botão **+ ADICIONAR CAIXA** (que abre um menu) e da assinatura.

**Caixas de som** (cada uma tem entrada em cima e saída embaixo, bolinhas pretas):

| Caixa | Knobs |
|---|---|
| ENTRADA | (vem do FL) |
| RESAMPLE | captura (1/2/4/8 compassos), início, speed · VINTAGE: chave, kHz, bits, fita |
| GRANULAR | tamanho, densidade, pitch, spray |
| CHORUS | rate, depth, vozes |
| DELAY | tempo (sincronizado ao FL), feedback, tom |
| REVERB | tamanho, abafar, pré-delay |
| SAÍDA | (vai para o FL, depois de MIX, VOLUME, PAN e STEREO) |

**Caixas de modulação** (contorno azul tracejado, uma bolinha azul de saída **no topo**):

| Caixa | Knobs |
|---|---|
| LFO | velocidade (sincronizada ao FL), forma |
| SEGUE VOLUME | sensibilidade, suavidade |

**Comportamento:**
- **Mover:** arrastar a caixa pelo título.
- **Ligar o som:** arrastar de uma bolinha preta até outra, em qualquer direção (da saída para a entrada ou ao contrário). O cabo **gruda** na bolinha compatível mais próxima.
- **Modular:** arrastar da bolinha azul de um LFO ou Segue Volume até a bolinha azul de um knob, ou ao contrário.
- **Uma bolinha aceita vários cabos.** Um LFO pode mexer em vários knobs, várias caixas podem entrar na mesma entrada (somam), e uma saída pode alimentar várias caixas.
- **Ligações que criam loop são recusadas**, com um aviso vermelho: "isso faria o som voltar em loop infinito".
- **Apagar um cabo:** clicar nele. Ao passar o mouse, ele fica vermelho.
- **Remover uma caixa:** clicar no ×. ENTRADA e SAÍDA não podem ser removidas.
- **Botão direito num knob** abre o menu: ligar ao X, ligar ao Y, ligar à Macro 1–8, voltar ao padrão. Os knobs ligados ao X/Y ganham um anel azul com a letra.
- **Limite de 14 caixas.** Caixas repetidas são permitidas, como dois delays.
- **A caixa nova procura um espaço livre.** Se não tiver, entra embaixo e **a janela cresce para baixo**. Também cresce quando uma caixa é arrastada para baixo, e encolhe quando sobra espaço. A largura nunca muda.
- **Os cabos ficam sempre dentro do plugin.** O som desce de cima para baixo e a modulação sobe até o knob.
- **Cores dos cabos:** som em preto tracejado com um traço andando devagar, modulação em azul pontilhado.

### 5.4 Portal (a animação)
- Tema claro: anéis em **azul e preto** alternados sobre um "líquido" de aquarela azul clara.
- **Segue o som, não a batida:**
  - **Formato dos anéis = espectro**, com um padrão **simétrico** que se repete ao redor. Nunca pode pender para um lado.
  - **Cor e intensidade = brilho** (centroide espectral).
  - **Tamanho e força = volume** (envelope suave). Um pad faz o portal "respirar".
- A **bolinha do X/Y** é arrastável dentro do círculo e começa no centro. Quanto às formas: X muda o número de pétalas e Y muda a amplitude. O que X e Y fazem no som vem do preset.
- **CAPTURAR:** o 1º clique começa a gravar (a pílula pisca em azul, "GRAVANDO…"), o 2º **congela** (pílula azul, "❄ CONGELADO", o portal fica todo azul e para de seguir o som de fora), e o 3º solta.
- **VINTAGE ligado:** os anéis ficam **serrilhados**, com menos pontos e amplitude em degraus.
- **Desempenho:** no máximo **30 quadros por segundo**, desenho pela GPU, sem blur. Quando a parte de trás está aberta, o portal **não é desenhado**. A análise do áudio vai para a tela por uma fila sem trava (lock-free), e a thread de áudio **nunca** espera a tela.
- **Qualidade da animação:** completa, leve ou desligada, num menu de botão direito no portal.

### 5.5 Som
- **Resample:** um buffer circular sincronizado ao andamento do FL (1, 2, 4 ou 8 compassos). **Congelar** faz o buffer tocar em loop no lugar da entrada ao vivo. **Início** escolhe de onde a leitura parte (é modulável, e é isso que deixa a captura "passeando"). **Speed** vai de 0,25× a 2×, como fita: tom e velocidade juntos.
  - **Antes de congelar, o som passa ao vivo** (com o vintage, se ligado), e o buffer só grava em segundo plano. Início e speed só fazem efeito com a captura congelada (opção A, aprovada pelo Pakenome).
  - A gravação começa **na hora** em que o CAPTURAR é apertado, sem esperar o compasso.
  - **CAPTURAR e VINTAGE da frente controlam todas as caixas RESAMPLE** do preset. Se não houver nenhuma, os dois botões ficam apagados. Para o FL, CAPTURAR é um parâmetro de 3 estados: livre, gravando, congelado.
- **Vintage:** redução da taxa de amostragem (kHz), redução de bits e oscilação de fita (wow/flutter). Tudo pode ser modulado.
- **Granular:** grãos com janela suave. Os controles são tamanho, densidade, pitch (±12 semitons) e spray (aleatoriedade de posição e tempo).
- **Chorus, delay e reverb:** clássicos, estéreo, com feedback do delay limitado para nunca estourar.
- **Saída:** MIX (seco/molhado), VOLUME (−24 a +12 dB), PAN e STEREO (0–200%, por mid/side).
- **Proteção:** limitador suave no fim da cadeia. Nada de NaN, nem de denormais, nem de alocação de memória na thread de áudio.
- **Como as fontes de controle se somam:** cada knob tem um **valor base** (o que você gira e o que os dois cliques restauram). Uma ligação ao **X, ao Y ou a uma Macro** tem uma faixa (mín–máx, por padrão o curso inteiro): enquanto existir, ela **substitui** o valor base dentro dessa faixa. Os **cabos de LFO e Segue Volume** **somam** por cima disso, com o "quanto" de cada cabo, e o total é limitado ao curso do knob. Um eixo ou macro pode controlar **vários knobs**, e um knob pode estar no X **e** receber LFO ao mesmo tempo.
- **Macros:** uma fileira de 8 knobs pequenos (M1–M8) no topo da parte de trás, abaixo do preset, também automatizáveis pelo FL.
- **SEGUE VOLUME:** segue sempre a **entrada ao vivo do plugin**, mesmo com a captura congelada. Assim, cantar ou tocar por cima de um trecho congelado ainda mexe no som.
- **Cada cabo de modulação tem um "quanto"** (−100% a +100%), ajustado arrastando no anel do knob ligado. O protótipo não tinha isso, mas sem ele o LFO sempre varre o knob inteiro.
- **Trocar a cadeia enquanto o som toca não pode estalar.** As mudanças entram com um crossfade curto.

### 5.6 Presets
- **Neblina, Vidro Quebrado e Coro Distante** vêm do protótipo, com a mesma cadeia. A Neblina é a referência de CPU. **Fita Derretendo** e os outros 8 têm um áudio de demonstração de cada, e o Pakenome aprova ou pede ajuste.
- **12 de fábrica.** Quatro já têm nome: **Neblina**, **Vidro Quebrado**, **Coro Distante** e **Fita Derretendo**. Os outros 8 são criados e aprovados pelo Pakenome.
- Cada preset guarda as caixas, as posições, os cabos, os valores, as ligações ao X/Y e às macros, a posição do X/Y e o estado do VINTAGE.
- Os presets do usuário são salvos em arquivo, pelo botão de salvar. O estado completo também é salvo dentro do projeto do FL.

### 5.7 Formatos e entrega da v1
- **Linux:** VST3, CLAP e standalone (JACK), para o Carla e o VCV Rack.
- **Windows:** VST3 gerado no Arch por compilação cruzada, para o FL Studio no outro PC.
- **Escala da janela:** 100%, 125% e 150%, no menu do botão direito no topo.

## 6. Como saber que a v1 está pronta
- Abre e toca no Carla e no FL (Windows) sem estalos, com cada um dos 12 presets.
- Passa no **pluginval** (VST3) e no **clap-validator** (CLAP).
- Testes automáticos do som: nada de NaN ou explosão de volume com nenhum preset nem com entradas extremas (silêncio, ruído, impulso, seno em 0 dBFS). Loops proibidos são recusados. O estado salvo e recarregado é idêntico.
- **CPU:** com o preset Neblina, 48 kHz e buffer de 256, **menos de 15% de um núcleo** nesta máquina. A tela aberta não pode dobrar esse número.
- O Pakenome escuta, mexe e aprova.

## 7. Fica a cargo de quem for construir
- Algoritmos exatos de reverb, chorus e granular, desde que soem bem e respeitem a CPU.
- Organização do código: sugestão de um workspace com `hope-dsp` (som, Rust puro, sem dependências pesadas), `hope-ui` (tela com egui) e `hope` (cola do plugin com nih-plug).
- Formato do arquivo de preset.
- Ferramenta de compilação cruzada para Windows (mingw ou `cargo-xwin`), desde que o `.vst3` gerado carregue no FL.
