// Canal de desviación estándar: regresión lineal con bandas de ±1 a ±4σ para el S&P 500, los ETF y el IPSA.
// Los datos salen de public/desviacion/<universo>/ (topwx desviacion); la vista baja el índice del universo y la serie del instrumento elegido.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing, repeat, unsafeHTML } from '../../vendor/lit.js';
import { pageGate, pager } from '../components/basicos.js';
import { ColumnasEstables } from '../controllers/columnas.js';
import { Pagina } from '../controllers/pagina.js';
import { BANDAS, PAG, claseBanda, claseCelda, claveZ, columnas, datosCaja, filtrar, fmt, historiaCorta, HORIZONTES, ordenar, senal, svgCanal, textoNumerico, zbar } from '../lib/desviacion.js';
import { Elemento, definir } from '../lib/elemento.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { htmlLimpio } from '../lib/sanitize.js';

const SIN_FILTROS = { q: '', sector: '', banda: '', sig: '', alcista10: false, alcista5: false, alcista3: false, alcista1: false };
const ALCISTAS = ['alcista10', 'alcista5', 'alcista3', 'alcista1'];
const SENALES = [['', 'Todas las señales'], ['c10', '-3σ a 10 años'], ['c5', '-3σ a 5 años'], ['c3', '-3σ a 3 años'], ['c1', '-3σ a 1 año'], ['any', '-3σ a cualquier plazo']];

const seniales = (r) => HORIZONTES.map((h) => (datosCaja(r, h).z <= -3 ? `${h}a ${fmt(datosCaja(r, h).z)}` : '')).filter(Boolean).join(' · ');

export class DesviacionView extends Elemento {
  static properties = {
    universo: { state: true },
    U: { attribute: false }, // universo cargado: { rows, etf, moneda, N, generado, id }
    estado: { state: true },
    sel: { state: true },
    serie: { attribute: false },
    orden: { attribute: false },
    pg: { state: true },
    f: { attribute: false },
  };

  constructor() {
    super();
    this.universo = '';
    this.U = null;
    this.estado = 'Cargando…';
    this.sel = '';
    this.serie = null;
    this.orden = { k: 'z', dir: 1 };
    this.pg = 0;
    this.f = { ...SIN_FILTROS };
    this.filas = [];
    this.cargaId = 0;
    this.universoId = 0;
    this.pagina = new Pagina(this, 'desviacion');
    new ColumnasEstables(this, () => [this.querySelector('#dv-tabla')], () => this.U?.id);
  }

  willUpdate(cambios) {
    const u = this.pagina.page?.Body?.Universos;
    if (u?.length && !this.universo) this.cargar((u.find((x) => x.Selected) ?? u[0]).ID);
    if (cambios.has('U') || cambios.has('f') || cambios.has('orden')) {
      this.filas = this.U ? ordenar(filtrar(this.U.rows, this.f), this.orden.k, this.orden.dir) : [];
    }
    if (cambios.has('U') || cambios.has('sel') || cambios.has('serie')) this.armarCajas();
  }

  // Las cajas solo se rehacen al cambiar el instrumento: así los filtros no vuelven a dibujar los canales.
  armarCajas() {
    const fila = this.U?.rows.find((x) => x.ticker === this.sel);
    this.cajas = fila
      ? { fila, lista: HORIZONTES.map((h) => ({ h, d: datosCaja(fila, h), svg: this.serie ? htmlLimpio(svgCanal(this.serie, fila.ticker, h)) : '' })) }
      : null;
  }

  // Universo nuevo y lo que solo depende de él; se calcula al asignarlo porque la selección inicial lo usa antes de repintar.
  fijarUniverso(U) {
    this.U = U;
    if (!U) return;
    const zk = claveZ(U.etf);
    const ok = U.rows.filter((r) => !historiaCorta(r, 10));
    const completas = ok.length ? ok : U.rows;
    const con = (h) => U.rows.filter((r) => senal(r, h)).length;
    this.resumen = {
      sectores: [...new Set(U.rows.map((r) => r.sector))].sort(),
      barata: completas.reduce((a, b) => (b[zk] < a[zk] ? b : a), completas[0]),
      cortas: U.rows.filter((r) => historiaCorta(r, 10)).length,
      c10: con(10),
      c5: con(5),
      c3: con(3),
      c1: con(1),
      cualquiera: U.rows.filter((r) => HORIZONTES.some((h) => senal(r, h))),
    };
  }

  async cargar(id) {
    this.universo = id;
    const mia = ++this.universoId;
    this.estado = 'Cargando…';
    this.fijarDetalle(true);
    const datos = await fetchJSON(`desviacion/${id}/index.json`);
    if (mia !== this.universoId) return;
    this.estado = datos ? '' : 'No se pudo cargar este universo.';
    if (!datos) {
      this.fijarUniverso(null);
      this.fijarDetalle(false);
      return;
    }
    this.fijarUniverso(datos);
    this.orden = { k: claveZ(datos.etf), dir: 1 };
    this.pg = 0;
    this.f = { ...SIN_FILTROS };
    this.sel = '';
    this.serie = null;
    const { cualquiera, barata } = this.resumen;
    this.mostrar(cualquiera.length ? cualquiera[0].ticker : barata.ticker, false);
  }

  async mostrar(ticker, desplazar = true) {
    if (!this.U.rows.some((x) => x.ticker === ticker)) return;
    const id = ++this.cargaId;
    const s = await fetchJSON(`desviacion/${this.U.id}/series/${encodeURIComponent(ticker)}.json`);
    if (id !== this.cargaId) return;
    this.sel = ticker;
    this.serie = s;
    await this.updateComplete;
    this.fijarDetalle(false);
    if (desplazar) this.querySelector('#dv-detalle')?.scrollIntoView?.({ behavior: 'smooth', block: 'start' });
  }

  // Fija la altura del detalle mientras llega la serie nueva para que la página no se acorte y vuelva a crecer.
  fijarDetalle(fijar) {
    const detalle = this.querySelector('#dv-detalle');
    if (detalle) detalle.style.minHeight = fijar ? `${detalle.offsetHeight}px` : '';
  }

  filtrarPor(cambios) {
    this.f = { ...this.f, ...cambios };
    this.pg = 0;
  }

  async kpi(k) {
    if (k === 'barata') return this.mostrar(this.resumen.barata.ticker);
    this.filtrarPor({ ...SIN_FILTROS, sig: k });
    await this.updateComplete;
    this.querySelector('#dv-tabla')?.scrollIntoView?.({ behavior: 'smooth', block: 'start' });
  }

  ordenarPor(k) {
    this.orden = { k, dir: this.orden.k === k ? -this.orden.dir : 1 };
    this.pg = 0;
  }

  get paginaTabla() {
    return Math.min(this.pg, Math.max(1, Math.ceil(this.filas.length / PAG)) - 1);
  }

  async ir(go) {
    const ultima = Math.max(0, Math.ceil(this.filas.length / PAG) - 1);
    this.pg = { first: 0, prev: this.paginaTabla - 1, next: this.paginaTabla + 1, last: ultima }[go];
    await this.updateComplete;
    this.querySelector('#dv-tabla')?.scrollIntoView?.({ block: 'start' });
  }

  render() {
    return pageGate(this.pagina, (page) => html`<div id="dv">${this.controles(page)}${this.U ? this.contenido(this.U) : nothing}</div>`);
  }

  controles(page) {
    const { U, estado } = this;
    let sello = nothing;
    if (estado) sello = html`<span id="dv-estado" class="muted">${estado}</span>`;
    else if (U) {
      sello = html`<span id="dv-sello" class="muted">Datos al <b>${U.generado}</b> · <b>${U.rows.length}</b> ${U.etf ? 'ETF' : U.rows.length === 1 ? 'acción' : 'acciones'} · canal de <b>${U.N}</b> sesiones${U.moneda === 'CLP' ? ' · precios en pesos chilenos' : ''}</span>`;
    }
    return html`<div class="controls"><div id="dv-universos" class="seg" role="tablist" aria-label="Universo">${repeat(
      page.Body.Universos,
      (u) => u.ID,
      (u) => html`<button type="button" role="tab" data-u=${u.ID} aria-selected=${String(this.universo === u.ID)} class=${this.universo === u.ID ? 'active' : nothing} @click=${() => this.cargar(u.ID)}>${u.Label}</button>`,
    )}</div>${sello}</div>`;
  }

  tarjetas(U) {
    const r = this.resumen;
    const noun = (n) => (U.etf ? 'ETF' : n === 1 ? 'acción' : 'acciones');
    const tocan = (n) => `${noun(n)} tocando la banda inferior`;
    return [
      ['', 'Universo analizado', U.rows.length, `${noun(U.rows.length)} con historia suficiente${r.cortas ? `; ${r.cortas} con historia corta no ${r.cortas === 1 ? 'cuenta en los horizontes que no alcanza' : 'cuentan en los horizontes que no alcanzan'}` : ''}`],
      ['c10', '-3σ a 10 años', r.c10, tocan(r.c10)],
      ['c5', '-3σ a 5 años', r.c5, tocan(r.c5)],
      ['c3', '-3σ a 3 años', r.c3, tocan(r.c3)],
      ['c1', '-3σ a 1 año', r.c1, tocan(r.c1)],
      ['barata', 'Más barata hoy', r.barata.ticker, `${U.etf ? 'z log' : 'z'} ${fmt(r.barata[claveZ(U.etf)])} a 10 años`],
    ];
  }

  contenido(U) {
    const { cualquiera } = this.resumen;
    return html`<div id="dv-contenido"><div id="dv-kpis" class="cards">${this.tarjetas(U).map(
      ([k, t, n, d]) => html`<button type="button" class="item dv-kpi${k.startsWith('c') ? ' bad' : ''}" data-k=${k} @click=${() => this.kpi(k)}><strong>${t}</strong><span class="dv-n">${n}</span><span class="muted">${d}</span></button>`,
    )}</div><h3 class="dv-h">Señales de compra · tocan -3σ o -4σ</h3><p class="muted">Instrumentos cuyo precio de hoy está en -3σ o más abajo en el canal de 10, 5, 3 o 1 año. Haga clic para ver sus gráficos.</p><div id="dv-chips" class="dv-chips">${cualquiera.length
      ? repeat(
          cualquiera,
          (r) => r.ticker,
          (r) => html`<button type="button" class="dv-chip${r.ticker === this.sel ? ' on' : ''}" data-t=${r.ticker} @click=${() => this.mostrar(r.ticker)}><b>${r.ticker}</b><small>${seniales(r)}</small></button>`,
        )
      : html`<p class="muted">Hoy ${U.etf ? 'ningún ETF' : 'ninguna acción'} toca -3σ en ningún canal (10, 5, 3 y 1 año).</p>`}</div><h3 class="dv-h">Instrumento seleccionado</h3><div id="dv-detalle">${this.cajas
      ? html`<div class="dv-par">${this.cajas.lista.map((c) => this.caja(this.cajas.fila, c))}</div>`
      : nothing}</div>${this.ranking(U)}${this.nota(U)}</div>`;
  }

  caja(fila, { h, d, svg }) {
    return html`<div class="dv-caja"><div class="dv-caja-top"><div><div class="dv-cap">Canal de ${h} ${h === 1 ? 'año' : 'años'}</div><strong class="dv-tk">${fila.ticker}</strong> <span>${fila.name}</span></div><span class="pill ${claseBanda(d.banda)}">${d.banda}</span></div><p class="muted dv-meta">${fila.sector} · Tendencia ${fmt(d.pendiente, 1)}% anual${d.bajista
      ? html` · <b class="dv-dn">▼ bajista</b>`
      : nothing}${d.corta ? ` · historia corta (${fila.sesiones} sesiones)` : ''}</p><div class="dv-stats"><div><span>Precio</span><b>${fmt(fila.close)}</b></div><div><span>z</span><b class="${d.z <= -3 ? 'neg' : ''}">${fmt(d.z)}</b></div><div><span>Banda -3σ</span><b>${d.m3 > 0 ? fmt(d.m3) : '—'}</b></div><div><span>Banda -4σ</span><b>${d.m4 > 0 ? fmt(d.m4) : '—'}</b></div></div>${this.serie
      ? html`<div>${unsafeHTML(svg)}</div>`
      : html`<p class="muted">No se pudo cargar el gráfico.</p>`}<p class="dv-leyenda muted"><span><i class="l-precio"></i>Precio</span><span><i class="l-reg"></i>Regresión</span><span><i class="l-ambar"></i>-1σ / -2σ</span><span><i class="l-rojo"></i>-3σ / -4σ</span><span><i class="l-verde"></i>+1σ / +2σ</span><span><i class="l-azul"></i>+3σ / +4σ</span></p></div>`;
  }

  celda(r, c) {
    const k = c[0];
    let valor;
    if (k === 'banda') valor = html`<span class="pill ${claseBanda(r.banda)}">${r.banda}</span>`;
    else if (['z', 'z5', 'z3', 'z1'].includes(k)) {
      const b = zbar(r[k]);
      valor = html`<span class="dv-zc">${fmt(r[k])}<span class="dv-zb"><i .style=${`${b.lado}:50%;width:${b.ancho}%;background:${b.color}`}></i></span></span>`;
    } else if (c[2] || k === 'rank') valor = r[k];
    else valor = textoNumerico(r, k);
    return html`<td class="${claseCelda(r, c)}">${valor}${k === 'ticker' && r.bajista ? html`<span class="dv-dn" title="Tendencia bajista">▼</span>` : nothing}</td>`;
  }

  ranking(U) {
    const { f, orden, filas } = this;
    const cols = columnas(U.etf, U.moneda);
    const pagina = this.paginaTabla;
    const visibles = filas.slice(pagina * PAG, (pagina + 1) * PAG);
    const texto = (e) => this.filtrarPor({ q: e.target.value });
    const elegir = (campo) => (e) => this.filtrarPor({ [campo]: e.target.value });
    const casilla = (id, campo) => html`<input id=${id} type="checkbox" .checked=${live(f[campo])} @change=${(e) => this.filtrarPor({ [campo]: e.target.checked })}>`;
    const marcadas = ALCISTAS.filter((k) => f[k]).length;
    const todas = (e) => this.filtrarPor(Object.fromEntries(ALCISTAS.map((k) => [k, e.target.checked])));
    const opcion = (campo, v, t) => html`<option value=${v} .selected=${v === f[campo]}>${t}</option>`;
    return html`<h3 class="dv-h">Ranking completo</h3><p class="muted">De más barato a más caro según z a 10 años (z log en ETF). Haga clic en un encabezado para ordenar y en una fila para ver su canal.</p><div class="controls"><label class="grow">Buscar <input id="dv-q" type="search" placeholder="Ticker o nombre" .value=${live(f.q)} @input=${texto}></label><label>Sector<select id="dv-fs" @change=${elegir('sector')}><option value="" .selected=${f.sector === ''}>Todos ${U.etf ? 'las categorías' : 'los sectores'}</option>${repeat(
      this.resumen.sectores,
      (s) => s,
      (s) => opcion('sector', s, s),
    )}</select></label><label>Banda<select id="dv-fb" @change=${elegir('banda')}><option value="" .selected=${f.banda === ''}>Todas las bandas</option>${BANDAS.map(
      (b) => html`<option .selected=${b === f.banda}>${b}</option>`,
    )}</select></label><label>Señal <select id="dv-fm" @change=${elegir('sig')}>${SENALES.map(([v, t]) => opcion('sig', v, t))}</select></label><div class="dv-tend" role="group" aria-labelledby="dv-tend-t"><span id="dv-tend-t" class="muted">Solo tendencia alcista:</span><label class="dv-ck"><input id="dv-fdt" type="checkbox" .checked=${live(marcadas === ALCISTAS.length)} .indeterminate=${live(marcadas > 0 && marcadas < ALCISTAS.length)} @change=${todas}> Todos</label><label class="dv-ck">${casilla('dv-fd', 'alcista10')} 10 años</label><label class="dv-ck">${casilla('dv-fd5', 'alcista5')} 5 años</label><label class="dv-ck">${casilla('dv-fd3', 'alcista3')} 3 años</label><label class="dv-ck">${casilla('dv-fd1', 'alcista1')} 1 año</label></div></div><div class="wrap"><table id="dv-tabla"><thead><tr>${repeat(
      cols,
      (c) => c[0],
      (c) => html`<th class=${c[2] ? nothing : 'r'} aria-sort=${orden.k === c[0] ? (orden.dir > 0 ? 'ascending' : 'descending') : 'none'}><button type="button" class="sort" data-k=${c[0]} @click=${() => this.ordenarPor(c[0])}>${c[1]}<span class="arrow">${orden.k === c[0] ? (orden.dir > 0 ? ' ▲' : ' ▼') : ''}</span></button></th>`,
    )}</tr></thead><tbody>${visibles.length
      ? repeat(
          visibles,
          (r) => r.ticker,
          (r) => html`<tr data-t=${r.ticker} class=${r.ticker === this.sel ? 'marked' : nothing} @click=${() => this.mostrar(r.ticker)}>${repeat(cols, (c) => c[0], (c) => this.celda(r, c))}</tr>`,
        )
      : html`<tr><td colspan=${cols.length}>Sin resultados para estos filtros.</td></tr>`}</tbody></table></div>${pager({
      id: 'dv-pager', label: 'Páginas de la tabla', page: pagina, size: PAG, total: filas.length, alIr: (go) => this.ir(go),
    })}`;
  }

  nota(U) {
    return html`<details class="dv-nota"><summary>Cómo leer esta sección</summary>${U.moneda === 'CLP'
      ? html`<p id="dv-nota-clp"><b>IPSA:</b> precios y capitalización en pesos chilenos (CLP), de Yahoo Finance (bolsa de Santiago). La lista de acciones es fija (<code>backend/src/desviacion/ipsa_lista.csv</code>) y se actualiza a mano cuando cambia la composición del índice, normalmente cada enero. Varias acciones tienen poca liquidez y los precios ajustados pueden mostrar saltos.</p>`
      : nothing}${U.etf
      ? html`<p id="dv-nota-etf"><b>ETF:</b> los índices crecen de forma exponencial, por eso el ranking se ordena por <b>z log</b> y la banda lineal puede engañar. Las señales -3σ son raras en índices amplios. Las materias primas pueden pasar años sin tendencia o cambiar de régimen, así que su canal es menos fiable. La lista es la de «ETFs por gestora» (iShares, Vanguard, SPDR, Invesco y Schwab, sin bonos, preferentes ni divisas; los que tienen historia suficiente) y se renueva con cada corrida; incluye ETF apalancados e inversos, cuyo precio decae por el rebalanceo diario y no sigue una tendencia estable, así que su canal no es interpretable.</p>`
      : nothing}<p>Regresión lineal del cierre ajustado de las últimas 2500 sesiones (≈10 años), con bandas a ±1, ±2, ±3 y ±4 desviaciones estándar de los residuos (como el indicador de TradingView, escala lineal). <b>z</b> = (precio − línea) / σ.</p><p><b>Dist. -3σ / -4σ %</b>: cuánto debe moverse el precio para tocar la banda; negativo = tiene que caer, positivo = ya está por debajo de la banda; «—» = la banda cae bajo 0.</p><p><b>z 5a</b>, <b>z 3a</b> y <b>z 1a</b> son el mismo cálculo con solo los últimos 5, 3 y 1 años (≈1250, 750 y 250 sesiones), cada uno con su propia regresión y bandas. <b>z log</b> repite el cálculo en escala logarítmica, más justo para acciones que crecieron mucho.</p><p><b>Tend. %/año</b> es la tasa anual compuesta de una regresión en escala logarítmica de cada ventana; puede no coincidir con la inclinación de la línea del gráfico. La marca <span class="dv-dn">▼</span> junto al ticker señala una tendencia negativa a 10 años según esa tasa: estar en -3σ puede reflejar una caída estructural y no solo un precio bajo. Las acciones con menos de 500 sesiones no se incluyen; las de menos de 2500 usan lo disponible.</p><p><b>Aviso:</b> esta sección es solo informativa y educativa. No constituye asesoría financiera ni recomendación de compra o venta. Depende de datos de terceros (Yahoo Finance) y el desempeño pasado no garantiza resultados futuros.</p></details>`;
  }
}
definir('vista-desviacion', DesviacionView);
