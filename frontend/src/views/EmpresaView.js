// Detalle de una empresa del evaluador: una sola vista para todas. El ticker sale del hash (empresa.html#AAPL) y la ficha, ya formateada por el backend, de empresas/<TICKER>.json.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, nothing, unsafeHTML } from '../../vendor/lit.js';
import { enlace, hint, opciones } from '../components/basicos.js';
import { Detalle } from '../controllers/detalle.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';
import { claveEmpresa } from '../lib/empresa.js';
import { htmlLimpio } from '../lib/sanitize.js';

const clases = (...c) => c.filter(Boolean).join(' ');
const pill = (p) => html`<span class=${clases('pill', p.Level)}>${p.Text}</span>`;
const limpio = (x) => unsafeHTML(htmlLimpio(x));
const volver = () => enlace('/evaluador.html', '← Volver al listado', 'btn back');

const pares = (s) => html`<div><p class="muted intro">${s.Intro}</p><div class="wrap"><table class="pares"><thead><tr><th>Métrica</th><th class="r">${s.Peers.Ticker}</th>${s.Peers.Heads?.map(
  (h) => html`<th class="r" title=${h.Name ?? nothing}>${h.Ticker}</th>`,
)}<th class="r">Mediana</th><th>Vs.</th></tr></thead><tbody>${s.Peers.Rows?.map(
  (r) => html`<tr><td><span>${r.Name}</span> ${hint(r.Why)}</td><td class=${clases('r', 'me', r.MineBest && 'best')}>${r.Mine}</td>${r.Values?.map(
    (v) => html`<td class=${clases('r', v.Best && 'best')}>${v.Text}</td>`,
  )}<td class="r">${r.Median}</td><td>${pill(r.Pill)}</td></tr>`,
)}</tbody></table></div></div>`;

const tendencia = (s) => html`<div class="mcards">${s.Metrics?.map(
  (m) => html`<article class="mcard"><div class="mcard-h"><span class="mname"><span>${m.Name}</span> ${hint(m.Why)}</span>${pill(m.Pill)}</div><div class="mval">${m.Value}</div>${m.Spark
    ? html`<div>${limpio(m.Spark)}</div>`
    : nothing}${m.Note ? html`<p class="note muted">${m.Note}</p>` : nothing}</article>`,
)}</div>`;

const rango = (m) => html`<div class="rng" role="img" aria-label=${`De ${m.Lo} a ${m.Hi}`}><div class="track"><span class="dot" .style=${`left:${m.Left}%`}></span></div><div class="lbls"><span>${m.Lo}</span><span>${m.Hi}</span></div></div>`;

const filas = (s) => html`<ul class="rows">${s.Metrics?.map(
  (m) => html`<li><div class="row"><span class="mname"><span>${m.Name}</span> ${hint(m.Why)}</span><span class="mval">${m.Value}</span>${pill(m.Pill)}</div>${m.Spark
    ? html`<div>${limpio(m.Spark)}</div>`
    : nothing}${m.HasRange ? rango(m) : nothing}${m.Note ? html`<p class="note muted">${m.Note}</p>` : nothing}</li>`,
)}</ul>`;

const seccion = (s) => html`<section class=${clases('sec', s.Wide && 'wide')} aria-labelledby=${`sec-${s.ID}`}><div class="sec-h"><h4 id=${`sec-${s.ID}`}><span>${s.Title}</span> ${hint(s.Why)}</h4>${pill(s.Pill)}</div>${
  s.Kind === 'peers' ? pares(s) : nothing}${
  s.Kind === 'peers-none' ? html`<p class="muted">No hay otras empresas de la misma industria o sector en este mercado para comparar.</p>` : nothing}${
  s.Kind === 'empty' ? html`<p class="muted">Sin datos suficientes de Yahoo Finance.</p>` : nothing}${
  s.Kind === 'metrics' ? (s.ID === 'trend' ? tendencia(s) : filas(s)) : nothing}</section>`;

const diagrama = (id, titulo, intro, svg, nota) => html`<section class="flow-card" aria-labelledby=${id}><h4 id=${id}>${titulo}</h4><p class="muted intro">${intro}</p>${svg
  ? html`<div class="sankey">${limpio(svg)}</div>`
  : html`<p class="muted">${nota}</p>`}</section>`;

export class EmpresaView extends Elemento {
  static properties = { fy: { state: true } };

  constructor() {
    super();
    this.fy = 0; // posición del ejercicio elegido en los diagramas de flujos
    this.pagina = new Pagina(this, 'empresa');
    this.ficha = new Detalle(this, {
      claveDe: claveEmpresa,
      rutaDe: (k) => `empresas/${k}.json`,
      alCargar: () => {
        this.fy = 0;
      },
    });
  }

  // La página fija su propio título al llegar: el de la ficha se reasigna cuando cambia cualquiera de las dos.
  updated() {
    const c = this.ficha.datos;
    const { page } = this.pagina;
    if (!c || (c === this.titulada && page === this.paginaTitulada)) return;
    this.titulada = c;
    this.paginaTitulada = page;
    document.title = `${c.Ticker} · ${page?.SiteName ?? document.title.split(' · ')[0]}`;
  }

  render() {
    const c = this.ficha.datos;
    if (!c) {
      return html`<div><div class="head">${volver()}<p class="muted">${this.ficha.cargado ? 'No hay datos de esa empresa en el evaluador.' : 'Cargando…'}</p></div></div>`;
    }
    return html`<div><div><div class="head">${volver()}<h3><a href=${c.TickerHref ?? nothing} target="_blank" rel="noopener noreferrer" title=${`Ver ${c.Ticker} en stockanalysis.com`}><strong>${c.Ticker}</strong></a><span class="name">${c.Name}</span><span class=${clases('pill', c.Verdict.Level)}>${c.Verdict.Text}</span></h3><p class="muted facts">${c.Facts}</p>${c.Bank
      ? html`<p class="muted">Banco o aseguradora: su deuda y su caja son materia prima del negocio, así que caja, deuda y liquidez no se evalúan.</p>`
      : nothing}</div><div class="grid">${c.Sections?.map(seccion)}</div>${c.Flows ? this.flujos(c) : nothing}</div></div>`;
  }

  flujos(c) {
    const year = c.Flows.Years?.[this.fy] ?? {};
    return html`<div class="flows"><div class="flows-h"><h3>Estados financieros en diagramas</h3><label>Ejercicio <select @change=${(e) => {
      this.fy = Number(e.target.value);
    }}>${opciones(c.Flows.Years.map((y, i) => [i, `${y.Label} · cierre ${y.Date}`]), this.fy)}</select></label></div>${diagrama(
      'flow-income',
      `¿Cómo gana dinero ${c.Name}?`,
      'Recorre cada dólar de ingresos por el estado de resultados: costo de ventas, gastos operativos e impuestos, hasta lo que queda como utilidad.',
      year.Income,
      year.IncomeNote,
    )}${diagrama(
      'flow-cash',
      `¿A dónde va la caja de ${c.Name}?`,
      'Parte de la utilidad neta y los ajustes sin efectivo, pasa por el flujo operativo y llega a CapEx, flujo libre, recompras, dividendos, pago de deuda y caja retenida.',
      year.Cash,
      year.CashNote,
    )}<p class="muted note">${`Cifras en ${c.Flows.Currency}, anuales, de Yahoo Finance. Los porcentajes son parte de los ingresos (primer diagrama) o del flujo operativo (segundo). Las partidas que la empresa no desglosa se derivan de las demás para que los flujos cuadren. Solo informativo.`}</p></div>`;
  }
}
definir('vista-empresa', EmpresaView);
