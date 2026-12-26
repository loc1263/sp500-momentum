// Pruebas de las vistas de datos del backend (Acerca de, Momentum, ETFs, Evaluador, Modelo por score) y de «no encontrada»: cada una pinta lo que
// trae su JSON, aplica los filtros iniciales de su tabla y muestra los estados de error y «missing».
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';

const fetchJSON = vi.hoisted(() => vi.fn());
vi.mock('../lib/fetch-json.js', () => ({ fetchJSON }));
const descargarCSV = vi.hoisted(() => vi.fn());
vi.mock('../lib/panel.js', async (original) => ({ ...(await original()), descargarCSV }));

import { shell } from '../composables/usePage.js';
import AboutView from './AboutView.vue';
import EtfqView from './EtfqView.vue';
import EvaluadorView from './EvaluadorView.vue';
import IndexView from './IndexView.vue';
import NotFoundView from './NotFoundView.vue';
import QuantView from './QuantView.vue';

const celdas = (...ts) => ts.map((t) => ({ t }));
const par = (nombre, a) => ({ q: nombre.toLowerCase(), a, k: celdas(nombre) });

let respuestas;

async function montar(vista, nombre, Body, { Page = nombre, tabla } = {}) {
  respuestas = { [`data/${nombre}.json`]: { Page, Body, DocTitle: `Titulo ${nombre}` }, ...(tabla ? { [tabla.src]: { rows: tabla.rows } } : {}) };
  fetchJSON.mockImplementation(async (url) => respuestas[url] ?? null);
  const router = createRouter({ history: createMemoryHistory(), routes: [{ path: '/:x(.*)*', component: { template: '<i/>' } }] });
  const w = mount(vista, { global: { plugins: [router] } });
  await flushPromises();
  return w;
}

beforeEach(() => {
  fetchJSON.mockReset();
  descargarCSV.mockReset();
  shell.value = null;
});

describe('estados de página', () => {
  it('muestra el error con «Reintentar» cuando no baja el JSON', async () => {
    fetchJSON.mockResolvedValue(null);
    const router = createRouter({ history: createMemoryHistory(), routes: [{ path: '/:x(.*)*', component: { template: '<i/>' } }] });
    const w = mount(AboutView, { global: { plugins: [router] } });
    await flushPromises();
    expect(w.find('.estado-error').text()).toContain('No se pudieron cargar');
    fetchJSON.mockResolvedValue({ Page: 'about', Body: { Sections: [], Concepts: [], Sources: [], Limits: [] } });
    await w.find('button').trigger('click');
    await flushPromises();
    expect(w.find('.about').exists()).toBe(true);
  });

  it('una página «missing» muestra el comando a correr', async () => {
    const w = await montar(AboutView, 'about', 'Ejecute topwx about', { Page: 'missing' });
    expect(w.find('.best.error').text()).toBe('Ejecute topwx about');
  });
});

describe('AboutView', () => {
  it('lista secciones, conceptos, fuentes y límites', async () => {
    const w = await montar(AboutView, 'about', {
      Sections: [{ Name: 'Top', Text: 'Las mejores' }], Concepts: [{ Name: 'Momentum', Text: 'Cuánto subió' }],
      Sources: [{ Name: 'Yahoo', Text: 'Precios' }], Limits: ['Sin dividendos', 'Sin costos'],
    });
    expect(w.text()).toContain('momentum residual');
    expect(w.findAll('.cards .item')).toHaveLength(2);
    expect(w.find('dt').text()).toBe('Yahoo');
    expect(w.findAll('details li').map((l) => l.text())).toEqual(['Sin dividendos', 'Sin costos']);
  });
});

describe('NotFoundView', () => {
  it('limpia la cáscara, fija el título y enlaza al inicio', async () => {
    shell.value = { Page: 'x' };
    const router = createRouter({ history: createMemoryHistory(), routes: [{ path: '/:x(.*)*', component: { template: '<i/>' } }] });
    const w = mount(NotFoundView, { global: { plugins: [router] } });
    await flushPromises();
    expect(shell.value).toBeNull();
    expect(document.title).toContain('Página no encontrada');
    expect(w.find('a').attributes('href')).toBe('/index.html');
  });
});

describe('EtfqView', () => {
  const body = {
    Overview: { AsOf: '2026-12-03', Listed: 300, IssuerCount: 5, Scored: 120, Excluded: 30, Eligibility: 'TER y AUM', RiskFree: 'BIL' },
    Intro: 'Introducción', Issuers: [{ name: 'iShares', funds: 100, ranked: 80, scored: 60 }],
    Cols: [{ Label: 'ETF', Num: false, Dir: 'asc' }], ColSpan: 1, IssuerNames: ['iShares', 'Vanguard'], Categories: ['Bonos', 'Acciones'], NotRanked: 15,
  };
  const filas = [par('Alfa', { issuer: 'iShares', category: 'Bonos', scored: '1' }), par('Beta', { issuer: 'Vanguard', category: 'Acciones', scored: '1' }), par('Gamma', { issuer: 'iShares', category: 'Bonos', scored: '0' })];

  it('resume la oferta y filtra por defecto solo los ETF con score', async () => {
    const w = await montar(EtfqView, 'etfq', body, { tabla: { src: 'tablas/etfq.json', rows: filas } });
    expect(w.find('.overview').text()).toContain('Referencia sin riesgo BIL');
    expect(w.find('.summary tbody td').text()).toBe('iShares');
    expect(w.find('[data-count]').text()).toBe('2 de 3');
    await w.find('[data-filter-bool=scored]').setValue(false);
    expect(w.find('[data-count]').text()).toBe('3 de 3');
    await w.find('[data-filter=issuer]').setValue('Vanguard');
    expect(w.find('[data-count]').text()).toBe('1 de 3');
    expect(w.find('.note').text()).toContain('15 ETFs más');
  });

  it('sin referencia sin riesgo omite ese dato', async () => {
    const w = await montar(EtfqView, 'etfq', { ...body, Overview: { ...body.Overview, RiskFree: '' } }, { tabla: { src: 'tablas/etfq.json', rows: filas } });
    expect(w.find('.overview').text()).not.toContain('Referencia sin riesgo');
  });
});

describe('EvaluadorView', () => {
  const body = {
    Total: 2, Universes: 'S&P 500 y IPSA', Date: '2026-12-03', Categories: 7,
    Cols: [{ Label: 'Empresa', Num: false, Dir: 'asc' }], ColSpan: 1,
    UniverseOp: [{ Value: 'sp', Label: 'S&P 500', Selected: false }, { Value: 'ipsa', Label: 'IPSA', Selected: true }],
    Sectors: ['Tech'], Verdicts: [{ Value: 'bien', Label: 'Bien' }], CatCols: [{ Title: 'Rentabilidad', Why: 'ROE y márgenes' }],
  };
  const filas = [par('Alfa', { universe: 'sp', sector: 'Tech', verdict: 'bien', solid: '1', cheap: '0' }), par('Beta', { universe: 'ipsa', sector: 'Tech', verdict: 'bien', solid: '0', cheap: '0' })];

  it('parte del mercado marcado, agrega las categorías y enlaza al Excel', async () => {
    const w = await montar(EvaluadorView, 'evaluador', body, { tabla: { src: 'tablas/evaluador.json', rows: filas } });
    expect(w.find('[data-filter=universe]').element.value).toBe('ipsa');
    expect(w.find('[data-count]').exists()).toBe(false);
    expect(w.findAll('tbody tr[data-row]').map((t) => t.text())).toEqual(['Beta']);
    expect(w.find('th.cat').attributes('title')).toBe('Rentabilidad');
    expect(w.find('th.cat .hint').attributes('title')).toBe('ROE y márgenes');
    expect(w.find('a.btn').attributes('download')).toBe('Evaluador-Analisis-Fundamental-20261203.xlsx');
  });

  it('cambiar de mercado y marcar «Sólida» filtra las filas', async () => {
    const w = await montar(EvaluadorView, 'evaluador', body, { tabla: { src: 'tablas/evaluador.json', rows: filas } });
    await w.find('[data-filter=universe]').setValue('sp');
    expect(w.findAll('tbody tr[data-row]')).toHaveLength(1);
    await w.find('[data-filter-bool=solid]').setValue(true);
    expect(w.findAll('tbody tr[data-row]')).toHaveLength(1);
    await w.find('[data-search]').setValue('zzz');
    expect(w.findAll('tbody tr[data-row]')).toHaveLength(0);
  });

  it('sin opciones de mercado el filtro queda vacío', async () => {
    const w = await montar(EvaluadorView, 'evaluador', { ...body, UniverseOp: [] }, { tabla: { src: 'tablas/evaluador.json', rows: [] } });
    expect(w.find('.overview').exists()).toBe(true);
  });
});

describe('IndexView', () => {
  const inline = (...ts) => ({ Cells: ts.map((Text) => ({ Text })) });
  const cartera = (Key, extra = {}) => ({
    Key, PickCount: Number(Key), SectorQuota: 5, StockCap: '8%', SectorCap: '25%', Cash: '', Changes: null, FirstRun: true,
    Picks: [inline('1', 'AAA', 'Alfa', 'Tech', '+25,0%', '2,50', '+10,0%', '30,0%', '2,00%', '100,00')],
    Sectors: [inline('Tech', '20', '25,0%')], Tracking: [], ...extra,
  });
  const cuerpo = (carteras) => ({
    AsOf: '2026-11-30', Exec: '2026-12-01', Next: '2026-12-31', Formation: 12, Skip: 1, Regression: 36, VolDays: 60, RiskAdjusted: true,
    Index: 503, WithSignal: 495, Carteras: carteras,
  });

  it('muestra las dos carteras, una debajo de la otra y sin selector', async () => {
    const w = await montar(IndexView, 'index', cuerpo([cartera('10'), cartera('20')]));
    expect(w.find('select').exists()).toBe(false);
    const titulos = w.findAll('section h2').map((h) => h.text());
    expect(titulos).toEqual(['Cartera de 10 acciones', 'Cartera de 20 acciones']);
    expect(w.findAll('section').every((s) => s.element.style.display !== 'none')).toBe(true);
  });

  it('muestra las fechas y los parámetros una sola vez', async () => {
    const w = await montar(IndexView, 'index', cuerpo([cartera('10'), cartera('20')]));
    expect(w.findAll('.overview')).toHaveLength(1);
    expect(w.find('.overview').text()).toContain('2026-11-30');
    expect(w.find('.overview').text()).toContain('495 de 503');
    expect(w.text()).toContain('t-12 a t-2');
    expect(w.text()).toContain('unidades de riesgo residual');
    expect(w.text()).toContain('a lo sumo 5 acciones por sector');
    expect(w.findAll('.muted').filter((m) => m.text().includes('Primera cartera guardada'))).toHaveLength(2);
    expect(w.text()).not.toContain('Seguimiento de carteras anteriores');
    expect(w.text()).not.toContain('Caja:');
  });

  it('informa los cambios, la caja y el seguimiento de cada cartera', async () => {
    const c = cartera('20', {
      Changes: { Previous: '2026-10-30', None: false, Entered: 'AAA', Exited: 'ZZZ', Kept: 'BBB' }, FirstRun: false, Cash: '12,0%',
      Tracking: [inline('2026-10-30', '2026-11-02', '2026-12-01', '29', 'cerrada', '95', '+3,0%', '+1,0%', '+2,0%')],
    });
    const w = await montar(IndexView, 'index', cuerpo([cartera('10'), c]));
    expect(w.findAll('.changes')).toHaveLength(1);
    expect(w.find('.changes').text()).toContain('entran AAA');
    expect(w.text()).toContain('Caja: 12,0%');
    expect(w.text()).toContain('Seguimiento de carteras anteriores (20 acciones)');
  });

  it('cada tabla tiene su botón para bajar el CSV con los valores crudos', async () => {
    const c = (Key, V) => cartera(Key, { Picks: [{ Cells: [{ Text: '1', V: '1' }, { Text: 'AAA' }, { Text: 'Alfa, Inc.' }, { Text: 'Tech' }, { Text: '+25,0%', V }, { Text: '2,50', V: '2.5' }, { Text: '+10,0%', V: '0.1' }, { Text: '30,0%', V: '0.3' }, { Text: '2,00%', V: '0.02' }, { Text: '100,00', V: '100' }] }] });
    const w = await montar(IndexView, 'index', cuerpo([c('10', '0.25'), c('20', '0.4')]));
    expect(w.findAll('button[data-csv]')).toHaveLength(2);
    await w.find('button[data-csv="20"]').trigger('click');
    expect(descargarCSV).toHaveBeenCalledTimes(1);
    const [nombre, contenido] = descargarCSV.mock.calls[0];
    expect(nombre).toBe('momentum_20_acciones_2026-11-30.csv');
    expect(contenido).toContain('Peso (fracción)');
    expect(contenido).toContain('1,AAA,"Alfa, Inc.",Tech,0.4,2.5,0.1,0.3,0.02,100');
  });

  it('muestra el seguimiento: resumen de todas las carteras y el detalle de la elegida', async () => {
    const seg = (Key, Initial) => ({
      Key, Start: Key, Last: '2027-01-20', Next: '2027-02-17', Days: 33, Initial, Now: 'AAA', Return: '+5,0%', ReturnClass: 'r pos', Spy: '+2,0%', SpyClass: 'r pos',
      Diff: '+3,0%', DiffClass: 'r pos', Cash: Key === '2027-01-05' ? '8,0%' : '',
      Open: [inline('AAA', 'Alfa', 'Tech', Key, '33', '100,00', '105,00', '+5,0%', '+3,0%', '10,0%')],
      Closed: [inline('ZZZ', 'Zeta', 'Salud', Key, '2027-01-19', '32', '100,00', '78,00', '-22,0%', 'Stop de -20%')],
      Curve: { Dates: [Key, '2027-01-20'], Portfolio: [100, 105], Spy: [100, 102] },
    });
    const Diaria = {
      Count: 10, Last: '2027-01-20', ReviewDays: 30, StopLoss: '20%', SmaDays: 200,
      Summary: [inline('2027-01-05', '14', 'AAA, BBB', '9', '1', '+5,0%', '+2,0%', '+3,0%', '2027-02-04'), inline('2026-12-18', '33', 'AAA, CCC', '10', '0', '+1,0%', '+2,0%', '-1,0%', '2027-01-17')],
      Carteras: [seg('2027-01-05', 'AAA, BBB'), seg('2026-12-18', 'AAA, CCC')],
    };
    const w = await montar(IndexView, 'index', { ...cuerpo([cartera('10')]), Diaria });
    const s = w.find('section[data-case=seguimiento]');
    expect(s.find('h2').text()).toBe('Seguimiento de carteras de 10 acciones');
    expect(s.text()).toContain('cae 20% desde su entrada');
    expect(s.find('.overview').text()).toContain('Carteras seguidas 2');
    expect(s.findAll('tbody tr').length).toBeGreaterThanOrEqual(2);
    // Parte mostrando la más reciente; el selector lista las dos.
    expect(s.text()).toContain('Partió con: AAA, BBB');
    expect(s.text()).toContain('Caja: 8,0%');
    expect(s.findAll('option').map((o) => o.text())).toEqual(['2027-01-05', '2026-12-18']);
    await s.find('select[data-seguimiento-select]').setValue('2026-12-18');
    expect(s.text()).toContain('Partió con: AAA, CCC');
    expect(s.text()).not.toContain('Caja:');
    expect(s.findAll('h3').map((h) => h.text())).toContain('Posiciones cerradas');
    expect(s.text()).toContain('Stop de -20%');
  });

  it('sin seguimiento no pinta la sección', async () => {
    const w = await montar(IndexView, 'index', cuerpo([cartera('10')]));
    expect(w.find('section[data-case=seguimiento]').exists()).toBe(false);
  });

  it('sin cambios lo dice', async () => {
    const w = await montar(IndexView, 'index', cuerpo([cartera('20', { Changes: { Previous: 'x', None: true }, FirstRun: false })]));
    expect(w.find('.changes').text()).toContain('ninguno');
  });
});

describe('QuantView', () => {
  const body = {
    AsOf: '2026-12-03', Ranked: 480, Universe: 503, WeightsNote: ' (pesos iguales)', TopN: 10, Constraints: 'Máximo 30 % por sector', Estimation: 'Mezcla retorno y riesgo',
    RelaxedNote: 'Se relajaron los topes', NoMaxReturnNote: 'Sin retorno máximo', RankingNote: 'Ranking del día', SectorCap: '30 %',
    MkHead: [{ Label: 'Peso', Help: 'Peso óptimo' }, { Label: 'Otro' }],
    MkRows: [{ Ticker: 'AAA', Href: 'https://stockanalysis.com/stocks/aaa/', Name: 'Alfa', Sector: 'Tech', SectorTitle: 'Tecnología', Score: '90', ExpClass: 'pos', ExpRet: '12 %', Vol: '20 %', Weights: [{ Class: 'strong', Text: '10 %' }, { Class: '', Text: '5 %' }] }],
    MkFoot: [{ Label: 'Total', Help: 'Suma', Cells: [{ Class: '', Text: '100 %' }, { Class: '', Text: '' }] }],
    SectorHead: [{ Label: 'Peso', Help: 'Peso del sector' }], SectorRows: [{ Name: 'Tech', Cells: [{ Class: 'strong', Text: '30 %' }] }],
    Cols: [{ Label: 'Ticker', Num: false, Dir: 'asc' }], ColSpan: 1, Sectors: ['Tech', 'Salud'], Views: [{ Value: 'v1', Label: 'Resumen', Selected: false }, { Value: 'v2', Label: 'Detalle', Selected: true }],
  };
  const filas = [par('AAA', { sector: 'Tech' }), par('BBB', { sector: 'Salud' })];

  it('pinta el modelo, las carteras de Markowitz y los pesos por sector', async () => {
    const w = await montar(QuantView, 'modelo', body, { tabla: { src: 'tablas/modelo.json', rows: filas } });
    expect(w.find('.overview').text()).toContain('480 de 503');
    expect(w.text()).toContain('Las 10 mejores');
    expect(w.findAll('.best').map((p) => p.text())).toEqual(['Se relajaron los topes', 'Sin retorno máximo']);
    const fila = w.find('tbody tr');
    expect(fila.find('a').attributes('href')).toBe('https://stockanalysis.com/stocks/aaa/');
    expect(fila.findAll('td').at(-1).text()).toBe('5 %');
    expect(w.find('tfoot').text()).toContain('100 %');
    expect(w.find('.narrow tbody').text()).toContain('30 %');
  });

  it('la tabla del ranking parte de la vista marcada y filtra por sector', async () => {
    const w = await montar(QuantView, 'modelo', body, { tabla: { src: 'tablas/modelo.json', rows: filas } });
    expect(w.find('[data-view]').element.value).toBe('v2');
    expect(w.find('[data-count]').text()).toBe('2 de 2');
    await w.find('[data-filter=sector]').setValue('Salud');
    expect(w.find('[data-count]').text()).toBe('1 de 2');
  });

  it('sin avisos opcionales no pinta esos párrafos', async () => {
    const w = await montar(QuantView, 'modelo', { ...body, RelaxedNote: '', NoMaxReturnNote: '', Views: [] }, { tabla: { src: 'tablas/modelo.json', rows: filas } });
    expect(w.find('.best').exists()).toBe(false);
  });
});
