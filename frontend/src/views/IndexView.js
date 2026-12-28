// Momentum residual: una tabla por cartera, una debajo de la otra, cada una con qué entra y sale, peso por sector y seguimiento.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { html, keyed, nothing, repeat } from '../../vendor/lit.js';
import '../components/DataTable.js';
import '../components/GraficoSvg.js';
import { opciones, pageGate } from '../components/basicos.js';
import { Pagina } from '../controllers/pagina.js';
import { filasACSV } from '../lib/csv.js';
import { Elemento, definir } from '../lib/elemento.js';
import { descargarCSV } from '../lib/panel.js';
import { curvaSeguimiento } from '../lib/seguimiento.js';

// Tarjetas en móvil: #, Ticker (título), Señal, Señal / riesgo, Peso y Precio a la vista; el resto al expandir.
const tarjetasPosiciones = ['p', 't', '', '', 'p', 'p', '', '', 'p', 'p'];
const etiquetasPosiciones = ['#', 'Ticker', 'Empresa', 'Sector', 'Señal residual', 'Señal / riesgo', 'Retorno 12-2', 'Vol. anual', 'Peso', 'Precio (US$)'];
const tarjetasResumen = ['t', '', '', '', '', 'p', 'p', 'p', ''];
const tarjetasAbiertas = ['t', '', '', '', '', '', 'p', 'p', 'p', ''];
const tarjetasCerradas = ['t', '', '', '', '', '', '', '', 'p', 'p'];
// Las tablas con encabezado propio no tienen cols: los rótulos de sus tarjetas van aparte.
const etiquetasResumen = ['Cartera (inicio)', 'Días', 'Partió con', 'Abiertas', 'Cerradas', 'Cartera', 'SPY', 'Diferencia', 'Próxima revisión'];
const etiquetasAbiertas = (media) => ['Ticker', 'Empresa', 'Sector', 'Entrada', 'Días', 'Precio entrada (US$)', 'Precio actual (US$)', 'Rendimiento', `Vs. media ${media}`, 'Peso'];
const etiquetasCerradas = ['Ticker', 'Empresa', 'Sector', 'Entrada', 'Salida', 'Días', 'Precio entrada (US$)', 'Precio salida (US$)', 'Rendimiento', 'Motivo'];

// Los valores bajan sin formato (fracciones: 0.05 es 5 %).
const encabezadosCSV = ['#', 'Ticker', 'Empresa', 'Sector', 'Señal residual (fracción)', 'Señal / riesgo', 'Retorno 12-2 (fracción)', 'Vol. anual (fracción)', 'Peso (fracción)', 'Precio (US$)'];

const headResumen = html`<th>Cartera (inicio)</th><th class="r">Días</th><th>Partió con</th><th class="r">Abiertas</th><th class="r">Cerradas</th><th class="r">Cartera</th><th class="r">SPY</th><th class="r">Diferencia</th><th>Próxima revisión</th>`;
const headCerradas = html`<th>Ticker</th><th>Empresa</th><th>Sector</th><th>Entrada</th><th>Salida</th><th class="r">Días</th><th class="r">Precio entrada (US$)</th><th class="r">Precio salida (US$)</th><th class="r">Rendimiento</th><th>Motivo</th>`;
const headPosiciones = html`<th>#</th><th>Ticker</th><th>Empresa</th><th>Sector</th><th class="r">Señal residual</th><th class="r">Señal / riesgo</th><th class="r">Retorno 12-2</th><th class="r">Vol. anual</th><th class="r">Peso</th><th class="r">Precio (US$)</th>`;
const headSectores = html`<th>Sector</th><th class="r">Acciones</th><th class="r">Peso</th>`;
const headSeguimiento = html`<th>Señal</th><th>Compra</th><th>Hasta</th><th class="r">Días</th><th>Estado</th><th class="r">Acciones</th><th class="r">Cartera</th><th class="r">SPY</th><th class="r">Diferencia</th>`;

const clase = (c) => c || nothing;

export class IndexView extends Elemento {
  static properties = { elegida: { state: true } };

  constructor() {
    super();
    this.pagina = new Pagina(this, 'index');
    this.elegida = '';
    // Un spec por curva: una referencia nueva repintaría el gráfico.
    this.specs = new WeakMap();
  }

  curva(curva) {
    let spec = this.specs.get(curva);
    if (!spec) this.specs.set(curva, (spec = curvaSeguimiento(curva)));
    return spec;
  }

  bajar(c) {
    descargarCSV(`momentum_${c.PickCount}_acciones_${this.pagina.page.Body.AsOf}.csv`, filasACSV(encabezadosCSV, c.Picks));
  }

  // La cartera elegida en el selector; si no hay una (o ya no existe), la más reciente.
  detalle(diaria) {
    return diaria.Carteras.find((c) => c.Key === this.elegida) ?? diaria.Carteras[0];
  }

  seguimiento(diaria) {
    const d = this.detalle(diaria);
    return html`<section class="seguimiento" data-case="seguimiento"><h2>Seguimiento de carteras de ${diaria.Count} acciones</h2><p class="sub">Cada vez que la cartera de ${diaria.Count} acciones cambia nace una cartera seguida, armada ese día a pesos iguales; las anteriores siguen vivas y se miden aparte. A diario sale toda acción que cae ${diaria.StopLoss} desde su entrada. Cada ${diaria.ReviewDays} días de la cartera se revisa y salen las que cotizan bajo su media móvil de ${diaria.SmaDays} ruedas con rendimiento negativo desde su entrada. Las vacantes se llenan con las acciones de la cartera de ese día que no se tienen (una que salió por el stop no vuelve hasta la siguiente revisión); lo que cobra una acción que sale pasa a la que entra. Rendimientos con dividendos, sin costos.</p><p class="range overview"><strong>Último dato</strong> ${diaria.Last} · <strong>Carteras seguidas</strong> ${diaria.Carteras.length}</p><data-table .rows=${diaria.Summary} .tarjetas=${tarjetasResumen} .etiquetas=${etiquetasResumen} .head=${headResumen}></data-table>${
      d ? keyed(d.Key, this.detalleCartera(diaria, d)) : nothing
    }</section>`;
  }

  detalleCartera(diaria, d) {
    return html`<h3>Detalle de una cartera</h3><p class="actions"><label>Cartera iniciada el <select data-seguimiento-select @change=${(e) => (this.elegida = e.target.value)}>${opciones(
      diaria.Carteras.map((c) => [c.Key, c.Key]),
      d.Key,
    )}</select></label></p><p class="range overview"><strong>Desde</strong> ${d.Start} (${d.Days} días) · <strong>Próxima revisión</strong> ${d.Next} · <strong>Cartera</strong> <span class=${clase(d.ReturnClass)}>${d.Return}</span> · <strong>SPY</strong> <span class=${clase(d.SpyClass)}>${d.Spy}</span> · <strong>Diferencia</strong> <span class=${clase(d.DiffClass)}>${d.Diff}</span></p><p class="sub"><strong>Partió con:</strong> ${d.Initial}.<br><strong>Hoy tiene:</strong> ${d.Now || 'ninguna acción'}.</p>${
      d.Cash ? html`<p class="muted">Caja: ${d.Cash} (ranuras sin una acción candidata en la cartera de hoy).</p>` : nothing
    }<grafico-svg .spec=${this.curva(d.Curve)} .alto=${320}></grafico-svg><h3>Posiciones abiertas para el día de hoy</h3><data-table .rows=${d.Open} .pageSize=${25} .tarjetas=${tarjetasAbiertas} .etiquetas=${etiquetasAbiertas(diaria.SmaDays)} .head=${html`<th>Ticker</th><th>Empresa</th><th>Sector</th><th>Entrada</th><th class="r">Días</th><th class="r">Precio entrada (US$)</th><th class="r">Precio actual (US$)</th><th class="r">Rendimiento</th><th class="r">Vs. media ${diaria.SmaDays}</th><th class="r">Peso</th>`}></data-table>${
      d.Closed?.length > 0
        ? html`<h3>Posiciones cerradas</h3><data-table .rows=${d.Closed} .pageSize=${25} .tarjetas=${tarjetasCerradas} .etiquetas=${etiquetasCerradas} .head=${headCerradas}></data-table>`
        : nothing
    }`;
  }

  cambios(c) {
    if (c.Changes) {
      return html`<p class="changes"><strong>Cambios vs. ${c.Changes.Previous}:</strong>${
        c.Changes.None
          ? ' ninguno, la cartera se mantiene.'
          : html` entran <span class="pos">${c.Changes.Entered}</span> · salen <span class="neg">${c.Changes.Exited}</span> · se mantienen ${c.Changes.Kept}`
      }</p>`;
    }
    return c.FirstRun ? html`<p class="muted">Primera cartera guardada: todavía no hay una anterior para comparar.</p>` : nothing;
  }

  cartera(c) {
    return html`<section data-case=${c.Key}><h2>Cartera de ${c.PickCount} acciones</h2><p class="sub">Tope de ${c.StockCap} por acción y ${c.SectorCap} por sector, con a lo sumo ${c.SectorQuota} acciones por sector (si un sector se llena, entran las siguientes de otros sectores).</p>${
      c.Cash ? html`<p class="muted">Caja: ${c.Cash} (los topes no permiten invertir todo).</p>` : nothing
    }${this.cambios(c)}<p class="actions"><button type="button" class="btn" data-csv=${c.Key} @click=${() => this.bajar(c)}>Descargar CSV</button></p><data-table .rows=${c.Picks} .pageSize=${25} .tarjetas=${tarjetasPosiciones} .etiquetas=${etiquetasPosiciones} .head=${headPosiciones}></data-table><h3>Peso por sector (${c.PickCount} acciones)</h3><data-table .rows=${c.Sectors} .head=${headSectores}></data-table>${
      c.Tracking?.length > 0
        ? html`<h3>Seguimiento de carteras anteriores (${c.PickCount} acciones)</h3><p class="sub">Cómo le fue a cada cartera guardada, comprada al cierre siguiente a su señal y mantenida hasta la señal siguiente, contra el SPY. No incluye costos.</p><data-table .rows=${c.Tracking} .head=${headSeguimiento}></data-table>`
        : nothing
    }</section>`;
  }

  contenido(page) {
    const b = page.Body;
    return html`<p class="range overview"><strong>Señal al cierre del</strong> ${b.AsOf} · <strong>Operación al cierre del</strong> ${b.Exec} · <strong>Acciones con señal</strong> ${b.WithSignal} de ${b.Index} en el índice · <strong>Próxima señal</strong> ${b.Next}</p><p class="sub">Retorno de los meses t-${b.Formation} a t-${b.Skip + 1} sobre los residuos de una regresión de ${b.Regression} meses contra mercado, tamaño y valor. Se ordenan las acciones por ${
      b.RiskAdjusted ? 'señal en unidades de riesgo residual (residuo acumulado ÷ la desviación de los residuos)' : 'señal residual'
    } y cada cartera toma las mejores. Peso proporcional al inverso de la volatilidad de ${b.VolDays} ruedas.</p>${b.Diaria ? this.seguimiento(b.Diaria) : nothing}${repeat(
      b.Carteras,
      (c) => c.Key,
      (c) => this.cartera(c),
    )}`;
  }

  render() {
    return pageGate(this.pagina, (page) => this.contenido(page));
  }
}
definir('vista-index', IndexView);
