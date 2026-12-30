{
const $ = id => document.getElementById(id);
const AZUL = '#1f6bff', TINTA = '#111', KNOB = '#111', CAIXA = '#fff';
const calmo = matchMedia('(prefers-reduced-motion: reduce)');
const DUR = 15;

// ---------- desenhos do plugin ----------
const inteiro = `<svg viewBox="0 0 132 90"><g transform="rotate(-8 62 46)"><path id="c" d="M8 48C8 45 10 43 13 42.5 18 27 37 15 60 15c22 0 40 10 47 25 4 .5 7 2.500 7 5.500s-3 5-6.500 5.500C101 66 83 77 60 77 37 77 19 67 13.500 54 10.500 53.500 8 51 8 48Z" fill="#ffd82a" stroke="#111" stroke-width="4.500"/><path d="M19 57c9 10 24 14 41 14 19 0 34-8 41-19-11 10-24 14-41 14-18 0-32-3-41-9Z" fill="#f3bf00"/><path d="M29 33c7-7 17-11 28-11.500" fill="none" stroke="#fff" stroke-width="4.500" stroke-linecap="round"/><path d="M108 41c-2-14 7-26 19-29 2 14-6 26-19 29Z" fill="#111" stroke="#111" stroke-width="4" stroke-linejoin="round"/><path d="M110 38c4-8 9-16 14-22" fill="none" stroke="#fff" stroke-width="2.200"/></g></svg>`;
const cortado = (() => {
  const P = (r, a) => [50 + r * Math.cos(a * Math.PI / 180), 50 + r * Math.sin(a * Math.PI / 180)].map(v => v.toFixed(1)).join(' ');
  let s = '';
  for (let i = 0; i < 9; i++) {
    const a = i * 40 - 86.5, b = i * 40 - 53.5;
    s += `<path d="M${P(7, a + 9)}L${P(31, a)}A31 31 0 0 1 ${P(31, b)}L${P(7, b - 9)}Z" fill="#ffe766" stroke="#111" stroke-width="2.200" stroke-linejoin="round"/>`;
  }
  return `<svg viewBox="0 0 100 100"><circle cx="50" cy="50" r="44" fill="#ffd82a" stroke="#111" stroke-width="4.500"/><circle cx="50" cy="50" r="37" fill="#fffbea" stroke="#111" stroke-width="2.400"/>${s}</svg>`;
})();
const lua = (v, x, y, R) => `<circle cx="${x}" cy="${y}" r="${R}" fill="${KNOB}"/><g transform="rotate(${-135 + 270 * v} ${x} ${y})"><circle cx="${x}" cy="${y - R * .55}" r="${R * .26}" fill="${AZUL}"/><circle cx="${x + R * .1}" cy="${y - R * .6}" r="${R * .22}" fill="${KNOB}"/></g>`;
$('limao').innerHTML = inteiro;

// ---------- caixas do patch (mesmas medidas da parte de trás do plugin) ----------
const T = {
  Input: ['ENTRADA', 70, 24, []], Output: ['SAÍDA', 70, 24, []],
  Resample: ['RESAMPLE', 288, 84, ['captura', 'início', 'speed', , 'kHz', 'bits', 'fita']],
  Granular: ['GRANULAR', 140, 70, ['tam', 'dens', 'pitch', 'spray']], Chorus: ['CHORUS', 140, 70, ['rate', 'depth', 'vozes']],
  Delay: ['DELAY', 140, 70, ['tempo', 'feedb.', 'tom']], Reverb: ['REVERB', 140, 70, ['tam', 'abafar', 'pré']],
  Lfo: ['LFO', 140, 46, ['veloc.', 'forma']], Follow: ['SEGUE VOLUME', 140, 46, ['sensib.', 'suave']],
};
const ehMod = m => m[0] === 'Lfo' || m[0] === 'Follow';
const noPos = (m, i) => {
  if (m[0] === 'Resample') return [m[1] + [26, 66, 106, 0, 170, 210, 250][i], m[2] + 48, 10];
  const [, w, , k] = T[m[0]];
  return [m[1] + w / (k.length + 1) * (i + 1), m[2] + (ehMod(m) ? 26 : 38), ehMod(m) ? 8 : 11];
};
const curva = (a, b, s) => { const d = Math.max(22, Math.abs(b[1] - a[1]) / 2) * s; return `M${a} C${a[0]} ${a[1] + d} ${b[0]} ${b[1] - d} ${b}`; };
function desenhaPatch(p) {
  let caixas = '', fios = '', bolas = '', base = 0;
  const bola = (x, y, r, c) => bolas += `<circle cx="${x}" cy="${y}" r="${r}" fill="${CAIXA}" stroke="${c}" stroke-width="1.400"/>`;
  for (const m of p.m) {
    const [nome, w, h, nos] = T[m[0]], [tipo, x, y, v] = m, mod = ehMod(m), cx = x + w / 2, i = p.m.indexOf(m) + 1;
    base = Math.max(base, y + h);
    caixas += `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${h < 30 ? 8 : 11}" fill="${CAIXA}" stroke="${mod ? AZUL : '#cfcfc7'}" stroke-width=".8"/>` +
      `<text x="${h < 30 ? cx : x + 9}" y="${y + (h < 30 ? 15.5 : 14)}" font-size="8.500"${h < 30 ? ' text-anchor="middle"' : ''} fill="${mod ? AZUL : TINTA}">${nome}</text>`;
    if (tipo === 'Resample') caixas += `<text x="${x + 150}" y="${y + 13}" font-size="8.500">VINTAGE</text><rect x="${x + 200}" y="${y + 5}" width="20" height="10" rx="5" fill="${p.v ? '#ffd82a' : '#ddd'}"/><circle cx="${x + (p.v ? 215 : 205)}" cy="${y + 10}" r="3.500"/>`;
    nos.forEach((n, k) => {
      const [a, b, r] = noPos(m, k), eixo = p.x[0] === i && p.x[1] === k ? 'X' : p.y[0] === i && p.y[1] === k ? 'Y' : '';
      const val = eixo === 'X' ? p.xy[0] : eixo === 'Y' ? 1 - p.xy[1] : v[k];
      if (eixo) caixas += `<circle cx="${a}" cy="${b}" r="${r + 3.5}" fill="none" stroke="${AZUL}" stroke-width="1.300"/><text x="${a - r - 7}" y="${b - r + 3}" font-size="8" text-anchor="middle" fill="${AZUL}">${eixo}</text>`;
      caixas += lua(val, a, b, r) + `<text x="${a}" y="${b + r + 10}" font-size="8" text-anchor="middle">${n}</text>`;
    });
    if (mod) bola(cx, y, 4, AZUL);
    else { if (tipo !== 'Input') bola(cx, y, 4, TINTA); if (tipo !== 'Output') bola(cx, y + h, 4, TINTA); }
  }
  for (const [a, b] of p.c) {
    const A = p.m[a - 1], B = p.m[b - 1], wa = T[A[0]], wb = T[B[0]];
    fios += `<path d="${curva([A[1] + wa[1] / 2, A[2] + wa[2]], [B[1] + wb[1] / 2, B[2]], 1)}" fill="none" stroke="${TINTA}" stroke-width="1.300" stroke-linecap="round"/>`;
  }
  for (const [a, b, k] of p.k) {
    const A = p.m[a - 1], [x, y, r] = noPos(p.m[b - 1], k), j = [x + r * .8, y + r * .8];
    fios += `<path d="${curva([A[1] + 70, A[2]], j, -1)}" fill="none" stroke="${AZUL}" stroke-width=".9" stroke-linecap="round"/>`;
    bola(...j, 2.6, AZUL);
  }
  const s = $('patch');
  s.setAttribute('viewBox', `-4 -6 308 ${base + 12}`);
  s.parentNode.parentNode.style.setProperty('--razao', (base + 12) / 308);
  s.setAttribute('fill', TINTA);
  s.setAttribute('font-family', 'Plex, ui-monospace, monospace');
  s.setAttribute('font-weight', '500');
  s.innerHTML = caixas + fios + bolas;
}

// ---------- som: limpo e efeito tocam juntos, o MIX cruza os dois como no plugin ----------
let ctx, an, gSeco, gEfeito, fontes = [], inicio = 0, pos = 0, tocando = false, atual = 0, mix = .72, pedido = 0;
const buffers = {};
const carrega = nome => buffers[nome] ||= fetch(`som/${nome}.mp3`)
  .then(r => { if (!r.ok) throw Error(r.status); return r.arrayBuffer(); })
  .then(b => ctx.decodeAudioData(b))
  .catch(e => { delete buffers[nome]; throw e; });
const agora = () => tocando ? (ctx.currentTime - inicio) % DUR : pos;
const corta = () => { fontes.forEach(f => f.stop()); fontes = []; };
function ajustaMix() {
  if (!ctx) return;
  gSeco.gain.setTargetAtTime(1 - mix, ctx.currentTime, .02);
  gEfeito.gain.setTargetAtTime(mix, ctx.currentTime, .02);
}
async function toca() {
  const meu = ++pedido;
  if (!ctx) {
    ctx = new (window.AudioContext || window.webkitAudioContext)();
    an = ctx.createAnalyser(); an.fftSize = 1024; an.smoothingTimeConstant = .8; an.connect(ctx.destination);
    [gSeco, gEfeito] = [1 - mix, mix].map(v => { const g = ctx.createGain(); g.gain.value = v; g.connect(an); return g; });
  }
  ctx.resume();
  $('estado').textContent = 'Carregando…';
  try {
    const bufs = await Promise.all([carrega('entrada'), carrega(PRESETS[atual].s)]);
    if (meu !== pedido) return;
    const p = agora();
    corta();
    const t0 = ctx.currentTime + .03;
    fontes = bufs.map((b, i) => {
      const f = ctx.createBufferSource();
      f.buffer = b; f.loop = true; f.loopEnd = Math.min(DUR, b.duration);
      f.connect(i ? gEfeito : gSeco); f.start(t0, p);
      return f;
    });
    inicio = t0 - p; tocando = true;
    pintaBotoes();
  } catch (e) {
    if (meu !== pedido) return;
    para();
    $('estado').textContent = 'O áudio não carregou. Tente de novo.';
  }
}
function para() { pedido++; pos = agora(); corta(); tocando = false; pintaBotoes(); }
const alterna = () => tocando ? para() : toca();
function pintaBotoes() {
  document.body.classList.toggle('tocando', tocando);
  $('tocarTxt').textContent = tocando ? 'Parar' : 'Ouvir';
  $('tocarTopo').setAttribute('aria-label', `${tocando ? 'Parar' : 'Ouvir'} ${PRESETS[atual].n}`);
  pintaLista(); pintaTempo();
}

// ---------- presets ----------
// cada flor é o volume do preset: seis anéis de 2,5 s, do meio para a borda
const flor = p => {
  const pet = 3 + Math.round(p.xy[0] * 5), max = Math.max(...p.p), n = pet * 28;
  let s = '';
  for (let k = 5; k >= 0; k--) {
    const v = p.p.slice(k * 25, k * 25 + 25).map(x => x / max);
    const pts = [];
    for (let i = 0; i < n; i++) {
      const f = i / 28 % 1, u = (1 - Math.cos(f * 2 * Math.PI)) / 2 * 23, j = Math.min(23, u | 0), y = v[j] + (v[j + 1] - v[j]) * (u - j);
      const r = 9 + k * 10.5 + y * (13 + k * 3.4), a = i / n * 2 * Math.PI - Math.PI / 2;
      pts.push((100 + r * Math.cos(a)).toFixed(1) + ' ' + (100 + r * Math.sin(a)).toFixed(1));
    }
    s += `<path d="M${pts.join('L')}Z" stroke="${k % 2 ? '#e6edff' : '#7fa6ff'}"/>`;
  }
  return `<svg viewBox="0 0 200 200" aria-hidden="true">${s}<circle cx="100" cy="100" r="3.500" fill="#e6edff"/></svg>`;
};
$('lista').innerHTML = PRESETS.map((p, i) => `<li><button type="button" data-i="${i}">${flor(p)}<strong>${p.n}</strong><small>${p.d}</small></button></li>`).join('');
const itens = [...document.querySelectorAll('#lista button')];
function pintaLista() {
  itens.forEach((b, i) => {
    const on = i === atual;
    b.classList.toggle('atual', on);
    b.setAttribute('aria-pressed', on && tocando);
  });
}
function escolhe(i, tocar) {
  atual = (i + PRESETS.length) % PRESETS.length;
  const p = PRESETS[atual];
  $('nome').textContent = $('nomeTopo').textContent = p.n;
  desenhaPatch(p); pintaBotoes();
  if (tocar) toca();
}
itens.forEach((b, i) => b.onclick = () => i === atual && tocando ? para() : escolhe(i, true));
$('ant').onclick = () => escolhe(atual - 1, tocando);
$('prox').onclick = () => escolhe(atual + 1, tocando);
$('tocar').onclick = $('tocarTopo').onclick = alterna;
function vira(sim) {
  const v = $('aparelho').classList.toggle('virado', sim);
  $('limao').innerHTML = v ? cortado : inteiro;
  $('limao').setAttribute('aria-pressed', v);
}
$('limao').onclick = () => vira();
// sobre o azul, a folha preta sumiria
$('vira').firstChild.innerHTML = inteiro.replace('fill="#111" stroke="#111"', 'fill="#e6edff" stroke="#e6edff"').replace('stroke="#fff" stroke-width="2.200"', 'stroke="#1233b8" stroke-width="2.200"');
$('vira').onclick = () => vira(true);

// ---------- MIX: arrasta para cima e para baixo, como no plugin ----------
const mixIn = $('mix');
function poeMix(v) {
  mix = Math.max(0, Math.min(1, v));
  mixIn.value = Math.round(mix * 100);
  $('mixV').textContent = mixIn.value + '%';
  $('lua').innerHTML = lua(mix, 32, 32, 30);
  ajustaMix(); pintaTempo();
}
mixIn.oninput = () => poeMix(mixIn.value / 100);
mixIn.onpointerdown = e => {
  e.preventDefault(); mixIn.focus({ preventScroll: true }); mixIn.setPointerCapture(e.pointerId);
  const y = e.clientY, v = mix;
  mixIn.onpointermove = m => poeMix(v + (y - m.clientY) / 150);
};
mixIn.onpointerup = mixIn.onpointercancel = () => mixIn.onpointermove = null;
mixIn.ondblclick = () => poeMix(.72);

// ---------- linha do tempo ----------
const temResample = () => PRESETS[atual].m.some(m => m[0] === 'Resample');
const fase = t => !temResample() ? '' : t < 5 ? 'Ao vivo' : t < 9 ? 'Gravando' : t < 13 ? 'Congelado: a entrada não passa' : 'Solto: volta ao vivo';
const ajusta = cv => {
  const d = Math.min(devicePixelRatio || 1, 2), w = cv.clientWidth, h = cv.clientHeight;
  if (cv.width !== Math.round(w * d) || cv.height !== Math.round(h * d)) { cv.width = Math.round(w * d); cv.height = Math.round(h * d); }
  const g = cv.getContext('2d'); g.setTransform(d, 0, 0, d, 0, 0);
  return [g, w, h];
};
function pintaTempo() {
  const [g, w, h] = ajusta($('ondaCv')), t = agora(), p = PRESETS[atual].p, passo = w / p.length;
  g.clearRect(0, 0, w, h);
  if (temResample()) { g.fillStyle = '#dfe9ff'; g.fillRect(w * 9 / DUR, 0, w * 4 / DUR, h); g.fillStyle = '#ebebe5'; g.fillRect(w * 5 / DUR, 0, w * 4 / DUR, h); }
  p.forEach((v, i) => {
    const a = Math.max(2, (SECO[i] * (1 - mix) + v * mix) / 75 * h);
    g.fillStyle = i / p.length < t / DUR ? AZUL : '#a3a39d';
    g.fillRect(i * passo, (h - a) / 2, Math.max(1, passo * .6), a);
  });
  g.fillStyle = TINTA; g.fillRect(Math.min(w - 2, w * t / DUR), 0, 2, h);
  $('onda').setAttribute('aria-valuenow', t.toFixed(1));
  if (tocando || t > 0) $('estado').textContent = fase(t) || `${t.toFixed(0)} de ${DUR} segundos`;
  else $('estado').textContent = temResample() ? 'Aos 9 s o som congela' : 'Trecho de 15 segundos';
}
function vaiPara(t) { t = Math.max(0, Math.min(DUR - .05, t)); if (tocando) { inicio = ctx.currentTime - t; toca(); } else { pos = t; pintaTempo(); } }
$('onda').onclick = e => { const b = $('onda').getBoundingClientRect(); vaiPara((e.clientX - b.left) / b.width * DUR); };
$('onda').onkeydown = e => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (d) { e.preventDefault(); vaiPara(agora() + d); } };

// ---------- portal: formato = espectro, tamanho = volume ----------
const N = 48, esp = new Float32Array(N), fft = new Uint8Array(512), PT = 160;
let vol = .12, relogio = 0;
function escuta() {
  if (tocando) an.getByteFrequencyData(fft);
  let soma = 0;
  for (let i = 0; i < N; i++) {
    let v = 0;
    if (tocando) { const a = Math.floor(1 + 200 ** (i / N)), b = Math.max(a + 1, Math.floor(1 + 200 ** ((i + 1) / N))); for (let k = a; k < b; k++) v = Math.max(v, fft[k] / 255); }
    else v = .2 + .16 * Math.sin(i * .32 + relogio * .7);
    esp[i] += (v - esp[i]) * .3; soma += v;
  }
  vol += (soma / N - vol) * .2;
}
function portal() {
  const [g, w] = ajusta($('portal')), C = w / 2, u = C / 100, p = PRESETS[atual];
  if (!w) return;
  const t = agora(), frio = temResample() && (tocando || pos > 0) && t >= 9 && t < 13;
  g.clearRect(0, 0, w, w);
  g.beginPath(); g.arc(C, C, C - 1, 0, 7); g.strokeStyle = '#cfcfc7'; g.lineWidth = 1; g.stroke();
  const petalas = 3 + Math.round(p.xy[0] * 4), forca = 9 + (1 - p.xy[1]) * 13, pts = p.v ? 48 : 220;
  const dx = (p.xy[0] - .5) * w * .4, dy = (p.xy[1] - .5) * w * .4, K = 9;
  g.lineJoin = 'round';
  for (let k = K - 1; k >= 0; k--) {
    const m = (1 - k / (K - 1)) ** 1.3, preto = !frio && k % 2 === 0;
    g.beginPath();
    for (let i = 0; i < pts; i++) {
      const a = i / pts * Math.PI * 2 - Math.PI / 2, q = (1 - Math.cos(i / pts * petalas * 2 * Math.PI)) / 2;
      const f = Math.max(0, Math.min(N - 2, q * 26 + k * 1.2)), j = f | 0;
      let n = (esp[j] + (esp[j + 1] - esp[j]) * (f - j)) * forca * (.5 + k * .085);
      if (p.v) n = Math.round(n / 2.5) * 2.5;
      const r = Math.min(97, 11 + k * 7 + vol * (6 + k * 1.5) + n) * u;
      const x = C + dx * m + r * Math.cos(a), y = C + dy * m + r * Math.sin(a);
      i ? g.lineTo(x, y) : g.moveTo(x, y);
    }
    g.closePath();
    g.fillStyle = preto ? 'rgba(17,17,17,.035)' : `rgba(31,107,255,${.05 + vol * .09})`; g.fill();
    g.strokeStyle = preto ? TINTA : AZUL; g.globalAlpha = 1 - k * .06; g.lineWidth = 1.2; g.stroke(); g.globalAlpha = 1;
  }
  g.beginPath(); g.arc(C + dx, C + dy, 4.5 * u, 0, 7); g.fillStyle = TINTA; g.fill();
}
let ultimo = 0, visivel = true;
const olho = new IntersectionObserver(e => visivel = e[0].isIntersecting);
olho.observe($('portal'));
function quadro(ms) {
  requestAnimationFrame(quadro);
  if (document.hidden || ms - ultimo < 32) return;
  ultimo = ms;
  if (!visivel || (calmo.matches && !tocando)) return;
  relogio = ms / 1000; escuta();
  if (!$('aparelho').classList.contains('virado')) portal();
  if (tocando) pintaTempo();
}

// ---------- caixas explicadas ----------
$('efeitos').innerHTML = [
  ['RESAMPLE', 'Guarda os últimos 1, 2, 4 ou 8 compassos e, congelado, toca o trecho em loop. Speed vai de um quarto da velocidade até o dobro, com o tom junto, como fita. A chave VINTAGE tira definição e bits e faz a fita oscilar.', ['captura', .5, 'início', .3, 'speed', .5, 'kHz', .35, 'bits', .5, 'fita', .4]],
  ['GRANULAR', 'Pica o som em grãos de 10 a 500 milésimos de segundo e espalha, até uma oitava acima ou abaixo.', ['tam', .4, 'dens', .6, 'pitch', .5, 'spray', .3]],
  ['CHORUS', 'De uma a quatro vozes levemente desafinadas, abertas entre os dois lados.', ['rate', .3, 'depth', .6, 'vozes', .5]],
  ['DELAY', 'Eco preso ao andamento do projeto, de 1/16 até um compasso inteiro.', ['tempo', .5, 'feedb.', .45, 'tom', .6]],
  ['REVERB', 'De um quarto pequeno a uma cauda de 12 segundos.', ['tam', .7, 'abafar', .4, 'pré', .2]],
  ['LFO', 'Mexe sozinho em qualquer knob, no andamento da música. O cabo dele é azul.', ['veloc.', .5, 'forma', .3], 1],
  ['SEGUE VOLUME', 'Quanto mais forte o som que entra, mais ele gira o knob em que está ligado.', ['sensib.', .6, 'suave', .4], 1],
].map(([n, d, k, mod]) => `<article class="caixa${mod ? ' mod' : ''}"><h3>${n}</h3><ul class="nos">${k.map((x, i) => i % 2 ? '' : `<li><svg viewBox="0 0 48 48" aria-hidden="true">${lua(k[i + 1], 24, 24, 22)}</svg>${x}</li>`).join('')}</ul><p>${d}</p></article>`).join('');

// ---------- o cabo que desce a página de plugue em plugue ----------
function cabo() {
  const m = document.querySelector('main').getBoundingClientRect();
  const ps = [...document.querySelectorAll('[data-plugue]')].map(e => { const b = e.getBoundingClientRect(); return [b.left - m.left + b.width / 2, b.top - m.top + b.height / 2]; });
  const L = Math.max(4, ps[0][0] - 8), x = ps[0][0], n = v => v.toFixed(1);
  let d = `M${n(x)} 0L${n(x)} ${n(ps[0][1])}`;
  for (let i = 1; i < ps.length; i++) {
    const y0 = ps[i - 1][1], y1 = ps[i][1], h = y1 - y0, c = y0 + h * .55, r = L * .8;
    // desce solto, dá um laço e segue
    d += `C${n(x)} ${n(y0 + h * .2)} ${n(x - L)} ${n(y0 + h * .3)} ${n(x - r * .3)} ${n(c)}`
      + `C${n(x + r * .25)} ${n(c + r * 1.5)} ${n(x + r)} ${n(c + r * 1.1)} ${n(x + r * .75)} ${n(c + r * .4)}`
      + `C${n(x + r * .4)} ${n(c - r * .5)} ${n(x - r * .7)} ${n(c + r * .2)} ${n(x - r * .7)} ${n(c + r * 1.8)}`
      + `C${n(x - r * .7)} ${n(c + h * .25)} ${n(x)} ${n(y1 - h * .15)} ${n(x)} ${n(y1)}`;
  }
  const a = $('assina').getBoundingClientRect(), y = ps.at(-1)[1], ax = a.left - m.left + a.width * .012, ay = a.top - m.top + a.height * .655;
  d += `C${n(x)} ${n(y + (ay - y) * .75)} ${n(x + (ax - x) * .2)} ${n(ay + 60)} ${n(ax)} ${n(ay)}`;
  document.querySelectorAll('#cabo path').forEach(p => p.setAttribute('d', d));
}
function fios() {
  const cx = [...document.querySelectorAll('.caixa')], uma = cx[1].offsetLeft === cx[2].offsetLeft;
  const pares = uma ? [[0, 1], [1, 2], [2, 3], [3, 4]] : [[0, 1], [0, 2], [1, 3], [2, 4]];
  const meio = e => e.offsetLeft + e.offsetWidth / 2;
  $('fios').innerHTML = pares.map(([a, b]) => {
    const p = [meio(cx[a]), cx[a].offsetTop + cx[a].offsetHeight], q = [meio(cx[b]), cx[b].offsetTop], d = curva(p, q, 1);
    return `<path d="${d}"/>` + [p, q].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="5"/>`).join('');
  }).join('');
}
const medidor = new ResizeObserver(() => { cabo(); fios(); pintaTempo(); portal(); });
medidor.observe(document.querySelector('main'));

// o cabeçalho acompanha o azul do fundo (mesmas paradas do degradê do body)
const PARADAS = [[0, 6, 12, 44], [.45, 10, 22, 86], [1, 18, 51, 184]];
function pintaTopo() {
  const f = Math.min(1, scrollY / document.body.scrollHeight), i = f < .45 ? 0 : 1, [a, b] = [PARADAS[i], PARADAS[i + 1]], q = (f - a[0]) / (b[0] - a[0]);
  document.querySelector('header').style.background = `rgb(${[1, 2, 3].map(k => Math.round(a[k] + (b[k] - a[k]) * q))})`;
}
addEventListener('scroll', pintaTopo, { passive: true });

poeMix(.72); escolhe(0, false); pintaTopo();
for (let i = 0; i < 30; i++) escuta();
portal(); cabo();
document.fonts?.ready.then(cabo);
requestAnimationFrame(quadro);
}
