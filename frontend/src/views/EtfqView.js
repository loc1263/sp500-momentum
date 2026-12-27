// ETFs por gestora: resumen, filtros (gestora, categoría, solo con score) y tabla ordenable y paginada.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing } from '../../vendor/lit.js';
import '../components/DataTable.js';
import { pageGate } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';

const INICIAL = { filters: { issuer: '', category: '' }, bools: { scored: true } };

const eleccion = (lista, elegida) => lista.map((n) => html`<option .selected=${n === elegida}>${n}</option>`);

export class EtfqView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'etfq');
  }

  controles(page, t) {
    const { filters, bools } = t.state;
    return html`<div class="tfilters"><label>Gestora <select data-filter="issuer" @change=${t.alCambiar('filters', 'issuer')}><option value="">Todas</option>${eleccion(page.Body.IssuerNames, filters.issuer)}</select></label><label>Categoría <select data-filter="category" @change=${t.alCambiar('filters', 'category')}><option value="">Todas</option>${eleccion(page.Body.Categories, filters.category)}</select></label><label class="check"><input type="checkbox" data-filter-bool="scored" .checked=${live(bools.scored)} @change=${t.alCambiar('bools', 'scored')}> Solo con score final</label><span class="muted" data-count>${t.count}</span></div>`;
  }

  contenido(page) {
    const { Overview: o, Intro, Issuers, Cols, ColSpan, NotRanked } = page.Body;
    return html`<p class="range overview"><strong>Datos al cierre del</strong> ${o.AsOf} · <strong>ETFs listados</strong> ${o.Listed} <span class="muted">(de ${o.IssuerCount} gestoras)</span> · <strong>Con score final</strong> ${o.Scored} <span class="muted">(${o.Excluded} fuera por TER o AUM)</span> · <strong>Filtro de elegibilidad</strong> ${o.Eligibility}${
      o.RiskFree ? html` · <strong>Referencia sin riesgo</strong> ${o.RiskFree} <span class="muted">(su retorno se resta al de cada ETF)</span>` : nothing
    }</p><h2>ETFs por gestora</h2><p class="sub wide">${Intro}</p><div class="wrap summary"><table><thead><tr><th>Gestora</th><th class="r">ETFs listados</th><th class="r">Con momentum</th><th class="r">Con score final</th></tr></thead><tbody>${Issuers.map(
      (i) => html`<tr><td><strong>${i.name}</strong></td><td class="r">${i.funds}</td><td class="r">${i.ranked}</td><td class="r">${i.scored}</td></tr>`,
    )}</tbody></table></div><data-table .urlKey=${'t'} .src=${'tablas/etfq.json'} .cols=${Cols} .initial=${INICIAL} .emptyText=${'Ningún ETF cumple el filtro.'} .colspan=${ColSpan} .controles=${(t) => this.controles(page, t)}></data-table><p class="muted note">${NotRanked} ETFs más quedaron fuera por no tener historia suficiente para el plazo más largo, tener huecos de precios o ser de tipo efectivo. TER y AUM son los que informa Yahoo Finance hoy.</p>`;
  }

  render() {
    return pageGate(this.pagina, (page) => this.contenido(page));
  }
}
definir('vista-etfq', EtfqView);
