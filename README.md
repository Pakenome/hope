<p align="center">
  <img src="docs/img/hope.png" width="720" alt="hope: à esquerda a frente, com o portal animado, o X/Y e os knobs; à direita a parte de trás, com as caixas ligadas por cabos">
</p>

<h1 align="center">🍋 hope</h1>

<p align="center"><i>made by Pakenome</i></p>

<p align="center">
  Um plugin de efeito que <b>reamostra</b> o seu som: captura, congela e transforma com<br>
  <b>granular · chorus · delay · reverb</b>, ligados por cabos que você monta como quiser.
</p>

<p align="center">
  <b>VST3</b> · <b>CLAP</b> · <b>Standalone</b> &nbsp;|&nbsp; FL Studio · Carla · Bitwig · Reaper · VCV Rack (via JACK)
</p>

<p align="center"><sub>⚠️ Versão de teste. A imagem acima é o protótipo do visual. Veja o <a href="#andamento">andamento</a>.</sub></p>

---

## Como ele funciona

O hope tem duas telas. Para trocar entre elas, clique no **limão**.

**🍋 Frente: para tocar**
- Um **portal** animado que **segue o som** (frequências, brilho e volume), não a batida
- Uma **bolinha X/Y** dentro do portal, que mexe em dois controles de uma vez. O que cada eixo faz depende do preset.
- **● CAPTURAR**: grava o que está passando e, no segundo clique, **congela** o trecho para os efeitos tocarem em cima dele
- **VINTAGE**: som de sampler antigo (menos definição, menos bits, fita oscilando)
- **MIX**, **VOLUME**, **PAN** e **STEREO**

**🍋 (cortado) Atrás: para montar**
- Caixas de som: **RESAMPLE**, **GRANULAR**, **CHORUS**, **DELAY** e **REVERB**, entre a ENTRADA e a SAÍDA
- Caixas de movimento: **LFO** e **SEGUE VOLUME**, que mexem sozinhas em qualquer knob
- Puxe **cabos** de uma bolinha a outra, ligue várias coisas no mesmo ponto e mude as caixas de lugar. O plugin cresce para caber tudo.
- Ligações que fariam o som entrar em loop infinito são recusadas.
- Clique com o botão direito num knob para ligá-lo ao **X**, ao **Y** ou a uma das **8 macros**, que você automatiza no FL.

Vem com **12 presets** prontos, e você pode salvar os seus: Neblina, Vidro Quebrado, Coro Distante, Fita Derretendo, Garoa, Maré, Telha de Zinco, Igreja Submersa, Disco Riscado, Vaga-lume, Respiro e Dois Sóis.

O visual de referência está em [`docs/design/prototipo-hope.html`](docs/design/prototipo-hope.html). Baixe o arquivo e abra no navegador para mexer.

---

## Instalar

### Windows (FL Studio)
1. Baixe o `hope-windows-vst3.zip` do release mais recente, em [**Releases**](../../releases).
2. Descompacte em `C:\Program Files\Common Files\VST3`. Lá dentro deve ficar a pasta `hope.vst3`.
3. No FL Studio: **Options → Manage plugins → Find plugins**.
4. Coloque o **hope** num canal do mixer como efeito.

### Linux (Carla, Bitwig, Reaper…)
Compile a partir do código (próxima seção) e copie:
```bash
cp -r target/bundled/hope.vst3 ~/.vst3/
cp target/bundled/hope.clap ~/.clap/
```

Também tem uma **versão standalone** (`hope_standalone`), que roda pelo **JACK**. Com ela dá para ligar o hope no **VCV Rack** pela Patchbay do Carla ou do qpwgraph.

---

## Compilar a partir do código

Feito e testado no **Arch Linux**.

```bash
# 1. Rust (se ainda não tiver)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 2. Para gerar a versão de Windows a partir do Linux
sudo pacman -S --needed mingw-w64-gcc
rustup target add x86_64-pc-windows-gnu

# 3. Compilar
cargo xtask bundle hope --release                                  # Linux: VST3 + CLAP
cargo xtask bundle hope --release --target x86_64-pc-windows-gnu   # Windows: VST3
```

Os plugins saem em `target/bundled/`. A primeira compilação demora (uns 20 minutos num notebook simples) e as seguintes são bem mais rápidas.

**Pouca memória?** O projeto já vem configurado para compilar com 2 processos (`.cargo/config.toml`), e assim cabe em máquinas com 4 GB de RAM.

### Testes
```bash
cargo test -p hope-dsp --release     # efeitos
cargo test -p hope-graph --release   # cabos, presets e motor
cargo test -p hope-ui --release      # tela
cargo test -p hope --release         # plugin
cargo bench -p hope --bench cpu      # CPU de cada preset
cargo run -p hope --example render_presets --release   # um WAV por preset, em demo-out/presets/
```

---

## Organização do código

| Pasta | O que tem |
|---|---|
| `crates/hope-dsp` | O som: resample, vintage, granular, chorus, delay, reverb, LFO, segue volume. Rust puro. |
| `crates/hope-graph` | As caixas e os cabos (regras, presets) e o motor que faz o som passar por eles em tempo real |
| `crates/hope-ui` | A tela: portal, knobs de lua crescente, limão, cortina, parte de trás editável |
| `crates/hope` | A cola com o [nih-plug](https://github.com/robbert-vdh/nih-plug): parâmetros do FL, estado salvo, VST3/CLAP/standalone |
| `docs/design/design-v1.md` | O design completo da v1 |
| `docs/design` | Protótipos visuais (abra no navegador) |

---

## Andamento

| Parte | Situação |
|---|---|
| Design e protótipo | ✅ pronto |
| Esqueleto (carrega no FL e no Carla, VST3/CLAP, build de Windows) | ✅ pronto |
| Cabos, presets e motor de tempo real | ✅ pronto, com 42 testes |
| Efeitos (resample, granular, chorus, delay, reverb, vintage) | ✅ pronto, com 41 testes |
| Tela (portal, knobs, cortina, parte de trás) | ✅ pronto, com 30 testes |
| Juntar tudo no plugin (parâmetros do FL, estado salvo, presets do usuário) | ✅ pronto, passa no pluginval |
| 12 presets de fábrica | ✅ pronto |
| CPU (48 kHz, blocos de 256, sem a tela) | ✅ até 3% de um núcleo por preset (meta: 15%) |
| Teste no FL Studio ([roteiro](docs/teste-no-fl.md)) e pluginval da v0.2.0 | ⏳ a fazer |

---

## Licença

**GPL-3.0-or-later.** O hope usa os bindings VST3 do nih-plug, que exigem GPLv3. O código precisa ficar aberto para quem receber o plugin, e vender continua permitido.

**Créditos:**
- [nih-plug](https://github.com/robbert-vdh/nih-plug), de Robbert van der Helm (ISC)
- Fonte [Pinyon Script](https://fonts.google.com/specimen/Pinyon+Script), de Nicole Fally (SIL Open Font License)
