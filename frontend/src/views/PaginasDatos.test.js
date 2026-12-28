// Pruebas de las vistas de datos del backend y de «no encontrada»: contenido desde su JSON, filtros iniciales y estados de error y «missing».
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { shell } from '../controllers/pagina.js';
import { router } from '../lib/router.js';
import { afterEach, beforeEach, clic, describe, esperar, expect, it, montar as montarVista, poner, simularJSON, spyOn, texto } from '../pruebas.js';
import './AboutView.js';
import './EtfqView.js';
import './EvaluadorView.js';
import './IndexView.js';
import './NotFoundView.js';
import './QuantView.js';

const $ = (el, sel) => el.querySelector(sel);
const $$ = (el, sel) => [...el.querySelectorAll(sel)];

const celdas = (...ts) => ts.map((t) => ({ t }));
const par = (nombre, a) => ({ q: nombre.toLowerCase(), a, k: celdas(nombre) });

let respuestas;

async function montar(vista, nombre, Body, { Page = nombre, tabla } = {}) {
  respuestas = { [`data/${nombre}.json`]: { Page, Body, DocTitle: `Titulo ${nombre}` }, ...(tabla ? { [tabla.src]: { rows: tabla.rows } } : {}) };
  simularJSON((url) => respuestas[url] ?? null);
  return montarVista(vista);
}

beforeEach(async () => {
  shell.value = null;
  // El router es único: cada prueba parte sin parámetros en la dirección.
  await router.replace('/');
});

afterEach(() => {
  document.body.replaceChildren();
});

describe('estados de página', () => {
  it('muestra el error con «Reintentar» cuando no baja el JSON', async () => {
    let respuesta = null;
    simularJSON(() => respuesta);
    const w = await montarVista('vista-about');
    await esperar();
    expect(texto($(w, '.estado-error'))).toContain('No se pudieron cargar');
    respuesta = { Page: 'about', Body: { Sections: [], Concepts: [], Sources: [], Limits: [] } };
    await clic($(w, 'button'));
    await esperar();
    expect($(w, '.about')).not.toBeNull();
  });

  it('una página «missing» muestra el comando a correr', async () => {
    const w = await montar('vista-about', 'about', 'Ejecute topwx about', { Page: 'missing' });
    expect(texto($(w, '.best.error'))).toBe('Ejecute topwx about');
  });
});

describe('AboutView', () => {
  it('lista secciones, conceptos, fuentes y límites', async () => {
    const w = await montar('vista-about', 'about', {
      Sections: [{ Name: 'Top', Text: 'Las mejores' }], Concepts: [{ Name: 'Momentum', Text: 'Cuánto subió' }],
      Sources: [{ Name: 'Yahoo', Text: 'Precios' }], Limits: ['Sin dividendos', 'Sin costos'],
    });
    expect(w.textContent).toContain('momentum residual');
    expect(w.textContent).toContain('análisis fundamental');
    expect($$(w, '.cards .item')).toHaveLength(2);
    expect(texto($(w, 'dt'))).toBe('Yahoo');
    expect($$(w, 'details li').map(texto)).toEqual(['Sin dividendos', 'Sin costos']);
  });
});

describe('NotFoundView', () => {
  it('limpia la cáscara, fija el título y enlaza al inicio', async () => {
    shell.value = { Page: 'x' };
    const w = await montarVista('vista-no-encontrada');
    await esperar();
    expect(shell.value).toBeNull();
    expect(document.title).toContain('Página no encontrada');
    expect($(w, 'a').getAttribute('href')).toBe('/evaluador.html');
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
    const w = await montar('vista-etfq', 'etfq', body, { tabla: { src: 'tablas/etfq.json', rows: filas } });
    expect(texto($(w, '.overview'))).toContain('Referencia sin riesgo BIL');
    expect(texto($(w, '.summary tbody td'))).toBe('iShares');
    expect(texto($(w, '[data-count]'))).toBe('2 de 3');
    await poner($(w, '[data-filter-bool=scored]'), false);
    expect(texto($(w, '[data-count]'))).toBe('3 de 3');
    await poner($(w, '[data-filter=issuer]'), 'Vanguard');
    expect(texto($(w, '[data-count]'))).toBe('1 de 3');
    expect(texto($(w, '.note'))).toContain('15 ETFs más');
  });

  it('sin referencia sin riesgo omite ese dato', async () => {
    const w = await montar('vista-etfq', 'etfq', { ...body, Overview: { ...body.Overview, RiskFree: '' } }, { tabla: { src: 'tablas/etfq.json', rows: filas } });
    expect(texto($(w, '.overview'))).not.toContain('Referencia sin riesgo');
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
    const w = await montar('vista-evaluador', 'evaluador', body, { tabla: { src: 'tablas/evaluador.json', rows: filas } });
    expect($(w, '[data-filter=universe]').value).toBe('ipsa');
    expect($(w, '[data-count]')).toBeNull();
    expect($$(w, 'tbody tr[data-row]').map(texto)).toEqual(['Beta']);
    expect($(w, 'th.cat').getAttribute('title')).toBe('Rentabilidad');
    expect($(w, 'th.cat .hint').getAttribute('title')).toBe('ROE y márgenes');
    expect($(w, 'a.btn').getAttribute('download')).toBe('Evaluador-Analisis-Fundamental-20261203.xlsx');
  });

  it('cambiar de mercado y marcar «Sólida» filtra las filas', async () => {
    const w = await montar('vista-evaluador', 'evaluador', body, { tabla: { src: 'tablas/evaluador.json', rows: filas } });
    await poner($(w, '[data-filter=universe]'), 'sp');
    expect($$(w, 'tbody tr[data-row]')).toHaveLength(1);
    await poner($(w, '[data-filter-bool=solid]'), true);
    expect($$(w, 'tbody tr[data-row]')).toHaveLength(1);
    await poner($(w, '[data-search]'), 'zzz');
    expect($$(w, 'tbody tr[data-row]')).toHaveLength(0);
  });

  it('sin opciones de mercado el filtro queda vacío', async () => {
    const w = await montar('vista-evaluador', 'evaluador', { ...body, UniverseOp: [] }, { tabla: { src: 'tablas/evaluador.json', rows: [] } });
    expect($(w, '.overview')).not.toBeNull();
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
    const w = await montar('vista-index', 'index', cuerpo([cartera('10'), cartera('20')]));
    expect($(w, 'select')).toBeNull();
    const titulos = $$(w, 'section h2').map(texto);
    expect(titulos).toEqual(['Cartera de 10 acciones', 'Cartera de 20 acciones']);
    expect($$(w, 'section').every((s) => s.style.display !== 'none')).toBe(true);
  });

  it('muestra las fechas y los parámetros una sola vez', async () => {
    const w = await montar('vista-index', 'index', cuerpo([cartera('10'), cartera('20')]));
    expect($$(w, '.overview')).toHaveLength(1);
    expect(texto($(w, '.overview'))).toContain('2026-11-30');
    expect(texto($(w, '.overview'))).toContain('495 de 503');
    expect(w.textContent).toContain('t-12 a t-2');
    expect(w.textContent).toContain('unidades de riesgo residual');
    expect(w.textContent).toContain('a lo sumo 5 acciones por sector');
    expect($$(w, '.muted').filter((m) => texto(m).includes('Primera cartera guardada'))).toHaveLength(2);
    expect(w.textContent).not.toContain('Seguimiento de carteras anteriores');
    expect(w.textContent).not.toContain('Caja:');
  });

  it('informa los cambios, la caja y el seguimiento de cada cartera', async () => {
    const c = cartera('20', {
      Changes: { Previous: '2026-10-30', None: false, Entered: 'AAA', Exited: 'ZZZ', Kept: 'BBB' }, FirstRun: false, Cash: '12,0%',
      Tracking: [inline('2026-10-30', '2026-11-02', '2026-12-01', '29', 'cerrada', '95', '+3,0%', '+1,0%', '+2,0%')],
    });
    const w = await montar('vista-index', 'index', cuerpo([cartera('10'), c]));
    expect($$(w, '.changes')).toHaveLength(1);
    expect(texto($(w, '.changes'))).toContain('entran AAA');
    expect(w.textContent).toContain('Caja: 12,0%');
    expect(w.textContent).toContain('Seguimiento de carteras anteriores (20 acciones)');
  });

  it('cada tabla tiene su botón para bajar el CSV con los valores crudos', async () => {
    const c = (Key, V) => cartera(Key, { Picks: [{ Cells: [{ Text: '1', V: '1' }, { Text: 'AAA' }, { Text: 'Alfa, Inc.' }, { Text: 'Tech' }, { Text: '+25,0%', V }, { Text: '2,50', V: '2.5' }, { Text: '+10,0%', V: '0.1' }, { Text: '30,0%', V: '0.3' }, { Text: '2,00%', V: '0.02' }, { Text: '100,00', V: '100' }] }] });
    const w = await montar('vista-index', 'index', cuerpo([c('10', '0.25'), c('20', '0.4')]));
    expect($$(w, 'button[data-csv]')).toHaveLength(2);
    // La descarga se intercepta en el navegador: el archivo es el Blob y su nombre, el del enlace.
    let nombre;
    const crear = spyOn(URL, 'createObjectURL').mockImplementation(() => 'blob:x');
    const pulsar = spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function () {
      nombre = this.download;
    });
    await clic($(w, 'button[data-csv="20"]'));
    crear.mockRestore();
    pulsar.mockRestore();
    expect(crear).toHaveBeenCalledTimes(1);
    const contenido = await crear.mock.calls[0][0].text();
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
    const w = await montar('vista-index', 'index', { ...cuerpo([cartera('10')]), Diaria });
    const s = $(w, 'section[data-case=seguimiento]');
    expect(texto($(s, 'h2'))).toBe('Seguimiento de carteras de 10 acciones');
    expect(s.textContent).toContain('cae 20% desde su entrada');
    const rotulos = [...s.querySelectorAll('data-table')].map((t) => t.querySelector('td')?.parentElement.querySelectorAll('td[data-label]').length);
    expect(rotulos.every((n) => n > 0)).toBeTruthy();
    expect(texto($(s, '.overview'))).toContain('Carteras seguidas 2');
    expect($$(s, 'tbody tr').length).toBeGreaterThanOrEqual(2);
    // Parte mostrando la más reciente; el selector lista las dos.
    expect(s.textContent).toContain('Partió con: AAA, BBB');
    expect(s.textContent).toContain('Caja: 8,0%');
    expect($$(s, 'option').map(texto)).toEqual(['2027-01-05', '2026-12-18']);
    await poner($(s, 'select[data-seguimiento-select]'), '2026-12-18');
    expect(s.textContent).toContain('Partió con: AAA, CCC');
    expect(s.textContent).not.toContain('Caja:');
    expect($$(s, 'h3').map(texto)).toContain('Posiciones cerradas');
    expect(s.textContent).toContain('Stop de -20%');
  });

  it('sin seguimiento no pinta la sección', async () => {
    const w = await montar('vista-index', 'index', cuerpo([cartera('10')]));
    expect($(w, 'section[data-case=seguimiento]')).toBeNull();
  });

  it('sin cambios lo dice', async () => {
    const w = await montar('vista-index', 'index', cuerpo([cartera('20', { Changes: { Previous: 'x', None: true }, FirstRun: false })]));
    expect(texto($(w, '.changes'))).toContain('ninguno');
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
    const w = await montar('vista-quant', 'modelo', body, { tabla: { src: 'tablas/modelo.json', rows: filas } });
    expect(texto($(w, '.overview'))).toContain('480 de 503');
    expect(w.textContent).toContain('Las 10 mejores');
    expect($$(w, '.best').map(texto)).toEqual(['Se relajaron los topes', 'Sin retorno máximo']);
    const fila = $(w, 'tbody tr');
    expect($(fila, 'a').getAttribute('href')).toBe('https://stockanalysis.com/stocks/aaa/');
    expect(texto($$(fila, 'td').at(-1))).toBe('5 %');
    expect(texto($(w, 'tfoot'))).toContain('100 %');
    expect(texto($(w, '.narrow tbody'))).toContain('30 %');
  });

  it('la tabla del ranking parte de la vista marcada y filtra por sector', async () => {
    const w = await montar('vista-quant', 'modelo', body, { tabla: { src: 'tablas/modelo.json', rows: filas } });
    expect($(w, '[data-view]').value).toBe('v2');
    expect(texto($(w, '[data-count]'))).toBe('2 de 2');
    await poner($(w, '[data-filter=sector]'), 'Salud');
    expect(texto($(w, '[data-count]'))).toBe('1 de 2');
  });

  it('sin avisos opcionales no pinta esos párrafos', async () => {
    const w = await montar('vista-quant', 'modelo', { ...body, RelaxedNote: '', NoMaxReturnNote: '', Views: [] }, { tabla: { src: 'tablas/modelo.json', rows: filas } });
    expect($(w, '.best')).toBeNull();
  });
});
