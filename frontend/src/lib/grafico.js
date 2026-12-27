// Dibujo en SVG de los gráficos del sitio: escalas, marcas de los ejes y las cuatro formas (puntos, series, barras y calor).
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/*
 * Un gráfico se describe con un objeto; los formatos son funciones (número) → texto:
 *   { tipo: 'puntos', x: eje, y: eje, grupos: [{ nombre, color, puntos: [{ x, y, titulo, detalle }] }], guias: { x, y }, nota }
 *     con eje = { titulo, rango: [min, max], formato }
 *   { tipo: 'series', x: [textos], escala: 'tiempo' | 'categoria', paneles: [{ titulo, formato, peso, desdeCero, series: [...] }] }
 *     con serie = { nombre, color, y: [números o null], forma: 'linea' | 'area' | 'barra', marcas, continua, grosor }
 *   { tipo: 'barras', titulo, rango, guia, filas: [{ nombre, v, color, etiqueta, ayuda }], leyenda: [{ nombre, color }] }
 *   { tipo: 'calor', nombres, z: matriz con valores de 0 a 1 o null, formato }
 * Todos llevan aria: la descripción para lectores de pantalla.
 */

const DIA = 86_400_000;
const n1 = (v) => +v.toFixed(1);

// ---- Escalas y marcas

export const escala = (d0, d1, r0, r1) => (v) => (d1 === d0 ? (r0 + r1) / 2 : r0 + ((v - d0) / (d1 - d0)) * (r1 - r0));

// Valores redondos dentro de [lo, hi], cerca de `cuantos`.
export function marcas(lo, hi, cuantos = 5) {
  if (!(hi > lo)) return [lo];
  const bruto = (hi - lo) / Math.max(1, cuantos);
  const base = 10 ** Math.floor(Math.log10(bruto));
  const paso = [1, 2, 2.5, 5, 10].map((m) => m * base).find((p) => p >= bruto * 0.999);
  const salida = [];
  for (let i = Math.ceil(lo / paso - 1e-9); i * paso <= hi + paso * 1e-9; i++) salida.push(+(i * paso).toPrecision(12));
  return salida;
}

// Fechas (ISO) redondas entre dos fechas: días, meses o años según el tramo. Da [{ t, texto }].
export function marcasTiempo(t0, t1, cuantos = 6) {
  const iso = (t) => new Date(t).toISOString();
  const dias = (t1 - t0) / DIA;
  if (dias < 60) {
    const paso = Math.max(1, Math.ceil(dias / Math.max(1, cuantos - 1)));
    return Array.from({ length: Math.floor(dias / paso + 1e-9) + 1 }, (_, i) => t0 + i * paso * DIA).map((t) => ({ t, texto: iso(t).slice(0, 10) }));
  }
  const paso = [1, 2, 3, 6, 12, 24, 60].find((p) => dias / 30.4 / p <= cuantos) ?? 120;
  const inicio = new Date(t0);
  const salida = [];
  for (let m = Math.ceil((inicio.getUTCFullYear() * 12 + inicio.getUTCMonth()) / paso) * paso; ; m += paso) {
    const t = Date.UTC(Math.floor(m / 12), m % 12, 1);
    if (t > t1) return salida;
    if (t >= t0) salida.push({ t, texto: iso(t).slice(0, paso >= 12 ? 4 : 7) });
  }
}

export function recortarTexto(texto, max, medir) {
  if (medir(texto) <= max) return texto;
  let t = texto;
  while (t.length > 1 && medir(`${t}…`) > max) t = t.slice(0, -1);
  return `${t.trimEnd()}…`;
}

// ---- Piezas

const trazo = (x1, y1, x2, y2, clase) => `<line class="${clase}" x1="${n1(x1)}" y1="${n1(y1)}" x2="${n1(x2)}" y2="${n1(y2)}"/>`;
const rotulo = (x, y, texto, { ancla = 'middle', clase = '', giro = 0 } = {}) =>
  `<text x="${n1(x)}" y="${n1(y)}" text-anchor="${ancla}"${clase && ` class="${clase}"`}${giro ? ` transform="rotate(${giro} ${n1(x)} ${n1(y)})"` : ''}>${esc(texto)}</text>`;

// Barra desde la base hasta el dato, con las esquinas redondeadas solo en la punta.
function barraVertical(x, ancho, base, punta) {
  const r = Math.min(4, ancho / 2, Math.abs(base - punta));
  const s = punta <= base ? 1 : -1;
  return `M${n1(x)} ${n1(base)}V${n1(punta + s * r)}Q${n1(x)} ${n1(punta)} ${n1(x + r)} ${n1(punta)}H${n1(x + ancho - r)}Q${n1(x + ancho)} ${n1(punta)} ${n1(x + ancho)} ${n1(punta + s * r)}V${n1(base)}Z`;
}
function barraHorizontal(y, alto, base, punta) {
  const r = Math.min(4, alto / 2, Math.abs(punta - base));
  const s = punta >= base ? 1 : -1;
  return `M${n1(base)} ${n1(y)}H${n1(punta - s * r)}Q${n1(punta)} ${n1(y)} ${n1(punta)} ${n1(y + r)}V${n1(y + alto - r)}Q${n1(punta)} ${n1(y + alto)} ${n1(punta - s * r)} ${n1(y + alto)}H${n1(base)}Z`;
}

// ---- Formas. Cada una da { svg, items, cerca }: items son los datos señalables y cerca('x' | 'y' | 'xy') cómo se elige el más próximo.

function puntos(g, { W, H, medir, oculta }) {
  const yT = marcas(...g.y.rango, H < 320 ? 4 : 6);
  const L = 14 + Math.max(...yT.map((v) => medir(g.y.formato(v))));
  const [R, T, B] = [14, 26, 42];
  const X = escala(...g.x.rango, L, W - R);
  const Y = escala(...g.y.rango, H - B, T);
  const xT = marcas(...g.x.rango, W < 500 ? 4 : 8);
  let s = rotulo(4, 14, recortarTexto(g.y.titulo, W - 8, medir), { ancla: 'start', clase: 'gr-titulo' });
  for (const v of yT) s += trazo(L, Y(v), W - R, Y(v), 'gr-rejilla') + rotulo(L - 7, Y(v) + 4, g.y.formato(v), { ancla: 'end' });
  for (const v of xT) s += trazo(X(v), T, X(v), H - B, 'gr-rejilla') + rotulo(X(v), H - B + 16, g.x.formato(v));
  if (g.guias) s += trazo(X(g.guias.x), T, X(g.guias.x), H - B, 'gr-guia') + trazo(L, Y(g.guias.y), W - R, Y(g.guias.y), 'gr-guia');
  s += rotulo((L + W - R) / 2, H - 6, recortarTexto(g.x.titulo, W - 8, medir), { clase: 'gr-titulo' });
  const dentro = (v, [a, b]) => v !== null && v >= a && v <= b;
  const items = [];
  for (const c of g.grupos.filter((c) => !oculta(c.nombre))) {
    for (const p of c.puntos.filter((p) => dentro(p.x, g.x.rango) && dentro(p.y, g.y.rango))) {
      const [x, y] = [X(p.x), Y(p.y)];
      s += `<circle class="gr-punto" cx="${n1(x)}" cy="${n1(y)}" r="4" style="fill:${c.color}"/>`;
      items.push({ x, y, titulo: p.titulo, filas: [{ color: c.color, nombre: c.nombre }, ...p.detalle.map(([nombre, valor]) => ({ nombre, valor }))], marcas: [{ x, y, color: c.color }] });
    }
  }
  return { svg: s, items, cerca: 'xy', alcance: 28 };
}

function series(g, { W, H, medir, oculta }) {
  const n = g.x.length;
  const paneles = g.paneles.map((p) => ({ ...p, series: p.series.filter((s) => !oculta(s.nombre)) }));
  const tiempo = g.escala === 'tiempo';
  const [R, B, SEP] = [16, 26, 42];
  const peso = paneles.reduce((a, p) => a + (p.peso ?? 1), 0);
  const util = H - B - SEP * paneles.length + 16;
  let y0 = -16; // el primer panel no necesita separarse de otro
  for (const p of paneles) {
    p.T = y0 + SEP;
    p.B = y0 + SEP + (util * (p.peso ?? 1)) / peso;
    y0 = p.B;
    const v = p.series.flatMap((s) => s.y).filter((x) => x !== null);
    const cero = p.desdeCero || p.series.some((s) => s.forma === 'barra' || s.forma === 'area');
    let lo = Math.min(...v, ...(cero || !v.length ? [0] : []));
    let hi = Math.max(...v, ...(cero || !v.length ? [0] : []));
    if (hi === lo) [lo, hi] = cero ? [lo, hi + 1] : [lo - 1, hi + 1];
    const aire = (hi - lo) * 0.06;
    p.lo = cero && lo === 0 ? 0 : lo - aire;
    p.hi = cero && hi === 0 ? 0 : hi + aire;
    p.Y = escala(p.lo, p.hi, p.B, p.T);
    p.marcas = marcas(p.lo, p.hi, Math.max(2, Math.round((p.B - p.T) / 40)));
  }
  const L = 14 + Math.max(...paneles.flatMap((p) => p.marcas.map((v) => medir(p.formato(v)))));

  const t = tiempo ? g.x.map((d) => Date.parse(d)) : null;
  const banda = (W - R - L) / Math.max(1, n);
  const holgura = paneles.some((p) => p.series.some((s) => s.marcas)) ? 8 : 0;
  const Xt = tiempo && escala(t[0], t[n - 1], L + holgura, W - R - holgura);
  const X = tiempo ? (i) => Xt(t[i]) : (i) => L + banda * (i + 0.5);
  let ejeX;
  if (tiempo) {
    ejeX = marcasTiempo(t[0], t[n - 1], Math.max(2, Math.floor((W - R - L) / 90))).map((m) => ({ x: Xt(m.t), texto: m.texto }));
  } else {
    const cada = Math.ceil((Math.max(0, ...g.x.map((c) => medir(c))) + 10) / banda);
    ejeX = g.x.map((texto, i) => ({ x: X(i), texto })).filter((_, i) => (n - 1 - i) % cada === 0);
  }

  let s = '';
  for (const p of paneles) {
    s += rotulo(4, p.T - 12, p.titulo, { ancla: 'start', clase: 'gr-titulo' });
    for (const v of p.marcas) s += trazo(L, p.Y(v), W - R, p.Y(v), v === 0 ? 'gr-base' : 'gr-rejilla') + rotulo(L - 7, p.Y(v) + 4, p.formato(v), { ancla: 'end' });
    const barras = p.series.filter((c) => c.forma === 'barra');
    const ancho = Math.min(24, (banda * 0.76) / Math.max(1, barras.length) - 2);
    barras.forEach((c, k) => {
      const x0 = (i) => X(i) + (k - barras.length / 2) * (ancho + 2) + 1;
      const d = c.y.map((v, i) => (v === null ? '' : barraVertical(x0(i), Math.max(1, ancho), p.Y(0), p.Y(v)))).join('');
      s += `<path d="${d}" fill="${c.color}"/>`;
    });
    for (const c of p.series.filter((x) => x.forma !== 'barra')) {
      // Un valor ausente corta la línea, salvo en las series continuas.
      const tramos = [[]];
      c.y.forEach((v, i) => {
        if (v !== null) tramos.at(-1).push([X(i), p.Y(v)]);
        else if (!c.continua && tramos.at(-1).length) tramos.push([]);
      });
      for (const tr of tramos.filter((x) => x.length)) {
        const d = `M${tr.map(([x, y]) => `${n1(x)} ${n1(y)}`).join('L')}`;
        if (c.forma === 'area') s += `<path d="${d}V${n1(p.Y(0))}H${n1(tr[0][0])}Z" fill="${c.color}" fill-opacity=".18"/>`;
        if (tr.length > 1) s += `<path class="gr-linea" d="${d}" stroke="${c.color}" stroke-width="${c.grosor ?? 2}"/>`;
        if (c.marcas || tr.length === 1) s += tr.map(([x, y]) => `<circle class="gr-punto" cx="${n1(x)}" cy="${n1(y)}" r="4" style="fill:${c.color}"/>`).join('');
      }
    }
  }
  for (const m of ejeX) {
    const ancho = medir(m.texto) / 2;
    s += rotulo(Math.min(Math.max(m.x, ancho + 2), W - ancho - 2), H - 8, m.texto);
  }

  const items = g.x.map((titulo, i) => {
    const vistos = paneles.flatMap((p) => p.series.filter((c) => c.y[i] !== null).map((c) => ({ p, c })));
    return {
      x: X(i),
      y: paneles[0].T,
      titulo,
      filas: vistos.map(({ p, c }) => ({ color: c.color, nombre: c.nombre, valor: (p.detalle ?? p.formato)(c.y[i]) })),
      marcas: vistos.filter(({ c }) => c.forma !== 'barra').map(({ p, c }) => ({ x: X(i), y: p.Y(c.y[i]), color: c.color })),
      guia: [paneles[0].T, paneles.at(-1).B],
    };
  });
  return { svg: s, items: items.filter((i) => i.filas.length), cerca: 'x' };
}

function barras(g, { W, H, medir }) {
  const [T, B] = [10, 42];
  const etiqueta = Math.max(0, ...g.filas.map((f) => medir(f.etiqueta)));
  const max = Math.min(W * 0.46, Math.max(0, ...g.filas.map((f) => medir(f.nombre))));
  const L = max + 14;
  const R = etiqueta + 12;
  const hi = g.rango?.[1] ?? Math.max(...g.filas.map((f) => f.v), 1e-9);
  const X = escala(0, hi, L, W - R);
  const alto = (H - T - B) / Math.max(1, g.filas.length);
  const grueso = Math.min(18, alto * 0.72);
  let s = '';
  for (const v of marcas(0, hi, W < 500 ? 4 : 6)) s += trazo(X(v), T, X(v), H - B, v === 0 ? 'gr-base' : 'gr-rejilla') + rotulo(X(v), H - B + 16, g.formato(v));
  const items = g.filas.map((f, i) => {
    const y = T + alto * (i + 0.5);
    s += `<path d="${barraHorizontal(y - grueso / 2, grueso, X(0), X(f.v))}" fill="${f.color}"/>`;
    s += rotulo(L - 8, y + 4, recortarTexto(f.nombre, max, medir), { ancla: 'end', clase: 'gr-nombre' }) + rotulo(X(f.v) + 6, y + 4, f.etiqueta, { ancla: 'start', clase: 'gr-nombre' });
    return { x: X(f.v), y, titulo: f.ayuda?.titulo ?? f.nombre, filas: (f.ayuda?.filas ?? [[g.titulo, f.etiqueta]]).map(([nombre, valor]) => ({ nombre, valor })), marcas: [], caja: [L, y - alto / 2, W - R - L, alto] };
  });
  if (g.guia !== undefined) s += trazo(X(g.guia), T, X(g.guia), H - B, 'gr-guia');
  s += rotulo((L + W - R) / 2, H - 6, recortarTexto(g.titulo, W - 8, medir), { clase: 'gr-titulo' });
  return { svg: s, items, cerca: 'y' };
}

function calor(g, { W, H, medir }) {
  const n = g.nombres.length;
  const max = Math.min(W * 0.36, Math.max(...g.nombres.map((x) => medir(x))));
  const L = max + 10;
  const B = max * 0.72 + 14;
  const [ancho, alto] = [(W - L - 6) / n, (H - B - 6) / n];
  let s = '';
  const items = [];
  g.z.forEach((fila, i) =>
    fila.forEach((v, j) => {
      const [x, y] = [L + j * ancho, 6 + i * alto];
      if (v === null) return;
      const z = Math.min(1, Math.max(0, v));
      const texto = g.formato(v);
      s += `<rect x="${n1(x + 1)}" y="${n1(y + 1)}" width="${n1(ancho - 2)}" height="${n1(alto - 2)}" rx="2" fill="var(--s1)" fill-opacity="${z.toFixed(2)}"/>`;
      if (medir(texto) < ancho - 3) s += rotulo(x + ancho / 2, y + alto / 2 + 4, texto, { clase: z > 0.9 ? 'gr-sobre' : 'gr-nombre' });
      items.push({ x: x + ancho / 2, y: y + alto / 2, titulo: `${g.nombres[i]} / ${g.nombres[j]}`, filas: [{ nombre: g.titulo, valor: texto }], marcas: [], caja: [x, y, ancho, alto] });
    }),
  );
  g.nombres.forEach((nombre, i) => {
    const t = recortarTexto(nombre, max, medir);
    s += rotulo(L - 6, 6 + alto * (i + 0.5) + 4, t, { ancla: 'end', clase: 'gr-nombre' });
    s += rotulo(L + ancho * (i + 0.5) + 4, H - B + 14, t, { ancla: 'end', clase: 'gr-nombre', giro: -45 });
  });
  return { svg: s, items, cerca: 'xy' };
}

const FORMAS = { puntos, series, barras, calor };

/**
 * Dibuja un gráfico de W × H píxeles. medir(texto) da su ancho; oculta(nombre) dice si una serie está apagada en la leyenda.
 * Da { svg, items, cerca, alcance }; svg es el contenido, con los textos ya escapados.
 */
export const dibujar = (g, { W, H, medir, oculta = () => false }) => FORMAS[g.tipo](g, { W, H, medir, oculta });

// Índice del dato más próximo a un punto del gráfico, o -1.
export function masCercano({ items, cerca, alcance = Infinity }, x, y) {
  let mejor = -1;
  let min = alcance;
  items.forEach((p, i) => {
    const d = cerca === 'x' ? Math.abs(p.x - x) : cerca === 'y' ? Math.abs(p.y - y) : Math.hypot(p.x - x, p.y - y);
    if (d < min) [min, mejor] = [d, i];
  });
  return mejor;
}

// Series que se pueden apagar en la leyenda: solo si hay más de una.
export function leyenda(g) {
  const s = g.tipo === 'puntos' ? g.grupos : g.tipo === 'series' ? g.paneles.flatMap((p) => p.series) : [];
  return s.length > 1 ? s.map(({ nombre, color }) => ({ nombre, color })) : [];
}
