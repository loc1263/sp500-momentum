// Modelo por score: cómo se calcula, carteras de Markowitz y ranking del S&P 500 con tres vistas de columnas.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, live, nothing, repeat } from '../../vendor/lit.js';
import '../components/DataTable.js';
import { hint, opciones, pageGate } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { Elemento, definir } from '../lib/elemento.js';

function inicialDe(page) {
  const v = page?.Body?.Views ?? [];
  return { filters: { sector: '' }, view: (v.find((x) => x.Selected) ?? v[0])?.Value ?? null };
}

const ayuda = (texto) => (texto ? hint(texto) : nothing);

const comoSeCalcula = (b) => html`<h2>Cómo se calcula</h2><div class="cards how"><div class="item"><strong>Momentum</strong><p>Cuánto subió cada acción en 12 y 6 meses, sin contar el último. 100 = la mejor.</p></div><div class="item"><strong>Salud financiera</strong><p>Calidad de los últimos balances publicados, en 4 grupos de indicadores.</p><details><summary>Ver grupos</summary><ul><li><b>Rentabilidad:</b> ROE, ROA y márgenes.</li><li><b>Solvencia:</b> deuda/patrimonio, deuda neta/EBITDA, caja/deuda.</li><li><b>Liquidez:</b> liquidez corriente y prueba ácida.</li><li><b>Caja:</b> flujo libre y operativo, conversión de utilidad y años con flujo positivo. Pesa el doble.</li></ul><p>Bancos y aseguradoras se miden solo con rentabilidad.</p></details></div><div class="item"><strong>Técnico</strong><p>Estado del precio y el volumen, en 4 grupos de indicadores.</p><details><summary>Ver grupos</summary><ul><li><b>Tendencia:</b> medias móviles de 20, 50 y 200 ruedas, ADX.</li><li><b>Impulso:</b> MACD, RSI, estocástico, Bollinger.</li><li><b>Volumen:</b> OBV y MFI.</li><li><b>Posición:</b> lugar en el rango de 52 semanas.</li></ul><p>RSI, estocástico y MFI premian la zona alcista y penalizan la sobrecompra.</p></details></div><div class="item"><strong>Score final</strong><p>Promedio de los tres${b.WeightsNote}. Markowitz se calcula sobre las ${b.TopN} primeras.</p></div></div>`;

const carteras = (b) => html`<div class="wrap"><table><thead><tr><th>Ticker</th><th>Empresa</th><th>Sector</th><th class="r">Score${hint(
  'Score final, de 0 a 100: promedio de los scores de momentum, salud financiera y técnico.',
)}</th><th class="r">Retorno esp.${hint('Retorno anual esperado de la acción: mezcla su retorno de 12 meses con un retorno de largo plazo.')}</th><th class="r">Vol. anual${hint(
  'Volatilidad anual: cuánto oscila el precio en un año. Más alta = más riesgo.',
)}</th>${b.MkHead.map((h) => html`<th class="r">${h.Label}${ayuda(h.Help)}</th>`)}</tr></thead><tbody>${repeat(
  b.MkRows,
  (r) => r.Ticker,
  (r) => html`<tr><td><a href=${r.Href} target="_blank" rel="noopener noreferrer" title=${`Ver ${r.Ticker} en stockanalysis.com`}><strong>${r.Ticker}</strong></a></td><td>${r.Name}</td><td class="muted" title=${r.SectorTitle || nothing}>${r.Sector}</td><td class="r"><strong>${r.Score}</strong></td><td class="r ${r.ExpClass}">${r.ExpRet}</td><td class="r">${r.Vol}</td>${r.Weights.map(
    (w) => html`<td class="r ${w.Class}">${w.Text}</td>`,
  )}</tr>`,
)}</tbody><tfoot>${b.MkFoot.map(
  (f) => html`<tr><td colspan="6">${f.Label}${ayuda(f.Help)}</td>${f.Cells.map((c) => html`<td class="r ${c.Class}">${c.Text}</td>`)}</tr>`,
)}</tfoot></table></div>`;

const sectores = (b) => html`<h3>Peso por sector</h3><div class="wrap narrow"><table><thead><tr><th>Sector</th>${b.SectorHead.map(
  (h) => html`<th class="r">${h.Label}${ayuda(h.Help)}</th>`,
)}</tr></thead><tbody>${b.SectorRows.map(
  (r) => html`<tr><td>${r.Name}</td>${r.Cells.map((c) => html`<td class="r ${c.Class}">${c.Text}</td>`)}</tr>`,
)}</tbody></table></div><p class="sub note">En negrita, los sectores que llegan al tope de ${b.SectorCap}.</p>`;

export class QuantView extends Elemento {
  constructor() {
    super();
    this.pagina = new Pagina(this, 'modelo');
  }

  willUpdate() {
    if (this.pagina.page !== this.previa) {
      this.previa = this.pagina.page;
      this.inicial = inicialDe(this.previa);
    }
  }

  controles(page, t) {
    const { filters, search, view } = t.state;
    return html`<div class="tfilters"><label>Buscar <input type="search" data-search placeholder="ticker o empresa" .value=${live(search)} @input=${t.alCambiar('search')}></label><label>Sector <select data-filter="sector" @change=${t.alCambiar('filters', 'sector')}><option value="">Todos</option>${page.Body.Sectors.map(
      (x) => html`<option .selected=${x === filters.sector}>${x}</option>`,
    )}</select></label><label>Detalle <select data-view @change=${t.alCambiar('view')}>${opciones(
      page.Body.Views.map((v) => [v.Value, v.Label]),
      view,
    )}</select></label><span class="muted" data-count>${t.count}</span></div>`;
  }

  contenido(page) {
    const b = page.Body;
    return html`<p class="range overview"><strong>Datos al cierre del</strong> ${b.AsOf} · <strong>Acciones rankeadas</strong> ${b.Ranked} de ${b.Universe} <span class="muted">(las del S&amp;P 500 con los tres scores)</span> · <strong>Score final</strong> 0 a 100 <span class="muted">(promedio de los scores de momentum, de salud financiera y técnico)</span></p>${comoSeCalcula(b)}<h2>Las ${b.TopN} mejores y sus pesos (Markowitz)</h2><p class="sub">${b.Constraints}</p><details class="more"><summary>Cómo se estiman retorno y riesgo</summary><p>${b.Estimation}</p></details>${
      b.RelaxedNote ? html`<p class="best">${b.RelaxedNote}</p>` : nothing
    }${b.NoMaxReturnNote ? html`<p class="best">${b.NoMaxReturnNote}</p>` : nothing}${carteras(b)}${sectores(b)}<h2>Ranking del S&amp;P 500</h2><p class="sub">${b.RankingNote}</p><details class="more"><summary>Qué significan las columnas</summary><p>Porcentajes: ROE, márgenes, flujo de caja libre (FCF) sobre ventas, capitalización y utilidad, y distancia a las EMA. «Deuda/Patr.» = deuda sobre patrimonio; «Años FCF+» = parte de los últimos 4 años con flujo libre positivo.</p></details><data-table .urlKey=${'t'} .src=${'tablas/modelo.json'} .cols=${b.Cols} .initial=${this.inicial} .emptyText=${'Ninguna acción cumple el filtro.'} .colspan=${b.ColSpan} .controles=${(t) => this.controles(page, t)}></data-table>`;
  }

  render() {
    return pageGate(this.pagina, (page) => this.contenido(page));
  }
}
definir('vista-quant', QuantView);
