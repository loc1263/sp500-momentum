// Pruebas del router: direcciones bajo la base, navegación con carga diferida, query y hash, historial y comportamiento del scroll.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import assert from 'node:assert/strict';
import { beforeEach, describe, it, mock } from 'node:test';

// window y document mínimos: el router lee la dirección al importarse.
function crearWindow() {
  let url = new URL('http://localhost/');
  let entradas = [{ url, state: null }];
  let indice = 0;
  const oyentes = [];
  const escribir = (state, destino) => {
    url = destino === undefined ? url : new URL(destino, url);
    entradas[indice] = { url, state };
  };
  return {
    location: {
      get pathname() {
        return url.pathname;
      },
      get search() {
        return url.search;
      },
      get hash() {
        return url.hash;
      },
      assign: mock.fn(),
    },
    history: {
      get state() {
        return entradas[indice].state;
      },
      replaceState: (state, _, destino) => escribir(state, destino),
      pushState(state, _, destino) {
        entradas = entradas.slice(0, ++indice);
        escribir(state, destino);
      },
      // Como el navegador, popstate llega en una tarea posterior.
      back() {
        setTimeout(() => {
          if (!indice) return;
          const e = entradas[--indice];
          url = e.url;
          for (const [tipo, f] of oyentes) if (tipo === 'popstate') f({ state: e.state });
        });
      },
    },
    addEventListener: (tipo, f) => oyentes.push([tipo, f]),
    // Cada prueba parte sin los listeners de los routers anteriores.
    reiniciar() {
      oyentes.length = 0;
      url = new URL('http://localhost/');
      entradas = [{ url, state: null }];
      indice = 0;
    },
    emitir(tipo, evento) {
      for (const [t, f] of oyentes) if (t === tipo) f(evento);
    },
    scrollX: 0,
    scrollY: 0,
    scrollTo: mock.fn(),
  };
}

const elementos = new Map();
globalThis.window = crearWindow();
globalThis.document = { getElementById: (id) => elementos.get(id) ?? null };

const { fijarQuery } = await import('../controllers/url.js');
const { crearRouter, router: global, scrollBehavior } = await import('./router.js');

beforeEach(() => {
  window.reiniciar();
  window.scrollTo = mock.fn();
  window.scrollX = window.scrollY = 0;
  elementos.clear();
});

const cargador = () => mock.fn(async (path) => `vista:${path}`);
const tarea = () => new Promise((ok) => setTimeout(ok));

describe('direcciones', () => {
  it('href antepone la base con subruta', () => {
    const r = crearRouter({ base: '/repo/' });
    assert.equal(r.href('/quant.html'), '/repo/quant.html');
    assert.equal(r.href({ path: '/empresa.html', hash: 'AAPL' }), '/repo/empresa.html#AAPL');
    assert.equal(r.href({ path: '/', query: { a: '1' } }), '/repo/?a=1');
  });

  it('con subruta, la ruta interna no lleva la base', async () => {
    window.history.replaceState(null, '', '/repo/quant.html?x=1#a');
    const r = crearRouter({ base: '/repo/' });
    await r.iniciar(cargador());
    const { path, query, hash } = r.ruta.value;
    assert.deepStrictEqual({ path, query, hash }, { path: '/quant.html', query: { x: '1' }, hash: '#a' });
    assert.equal(r.vista.value, 'vista:/quant.html');
    await r.push('/about.html');
    assert.equal(window.location.pathname, '/repo/about.html');
  });
});

describe('navegación', () => {
  it('una navegación más nueva cancela a la anterior que aún carga', async () => {
    let soltar;
    const r = crearRouter();
    await r.iniciar(async (path) => {
      if (path === '/quant.html') await new Promise((ok) => (soltar = ok));
      return `vista:${path}`;
    });
    const lenta = r.push('/quant.html');
    await r.push('/about.html');
    soltar();
    await lenta;
    assert.equal(r.ruta.value.path, '/about.html');
    assert.equal(r.vista.value, 'vista:/about.html');
    assert.equal(window.location.pathname, '/about.html');
  });

  it('cambiar la query con replace conserva el hash y no vuelve a cargar la vista', async () => {
    await global.push('/empresa.html#AAPL');
    fijarQuery({ q: 'x' });
    assert.equal(global.ruta.value.fullPath, '/empresa.html?q=x#AAPL');
    assert.equal(window.location.hash, '#AAPL');

    window.history.replaceState(null, '', '/empresa.html#MSFT');
    const r = crearRouter();
    const cargar = cargador();
    await r.iniciar(cargar);
    await r.replace({ query: { a: '1' }, hash: r.ruta.value.hash });
    assert.equal(r.ruta.value.fullPath, '/empresa.html?a=1#MSFT');
    assert.equal(cargar.mock.callCount(), 1);
  });

  it('popstate vuelve a la dirección y vista anteriores', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    await r.push('/quant.html');
    await r.push('/about.html');
    window.history.back();
    await tarea();
    await tarea();
    assert.equal(r.ruta.value.path, '/quant.html');
    assert.equal(r.vista.value, 'vista:/quant.html');
  });

  it('popstate sin estado (hash escrito a mano) crea una entrada nueva', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    window.history.pushState(null, '', '/#manual');
    window.emitir('popstate', { state: null });
    await tarea();
    assert.equal(r.ruta.value.hash, '#manual');
    assert.deepStrictEqual(window.history.state, { pos: 1 });
  });

  it('push de la misma dirección no agrega historial y vuelve a desplazar', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    await r.push('/quant.html#x');
    const estado = window.history.state;
    elementos.set('x', { scrollIntoView: mock.fn() });
    await r.push('/quant.html#x');
    await tarea();
    assert.equal(window.history.state, estado);
    assert.ok(elementos.get('x').scrollIntoView.mock.callCount() > 0);
  });

  it('si la vista no baja abre la dirección con una carga completa', async () => {
    const r = crearRouter({ base: '/repo/' });
    window.location.assign.mock.resetCalls();
    await r.iniciar(async (path) => {
      if (path === '/quant.html') throw new Error('sin archivo');
      return `vista:${path}`;
    });
    await r.push('/quant.html');
    assert.deepStrictEqual(window.location.assign.mock.calls.map((c) => c.arguments), [['/repo/quant.html']]);
  });

  it('guarda el scroll al salir de la página y lo recupera al iniciar', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    window.scrollX = 3;
    window.scrollY = 120;
    window.emitir('pagehide', {});
    assert.deepStrictEqual(window.history.state, { pos: 0, scroll: { left: 3, top: 120 } });
    await crearRouter().iniciar(cargador());
    await tarea();
    assert.deepStrictEqual(window.scrollTo.mock.calls.at(-1).arguments, [3, 120]);
  });
});

describe('scrollBehavior', () => {
  const ruta = (path, hash = '') => ({ path, hash });

  it('conserva la posición guardada al volver atrás', () => {
    const guardada = { left: 0, top: 120 };
    assert.equal(scrollBehavior(ruta('/a'), ruta('/b'), guardada), guardada);
  });

  it('va al elemento del ancla si existe', () => {
    const el = {};
    elementos.set('AAPL', el);
    assert.equal(scrollBehavior(ruta('/a', '#AAPL'), ruta('/b'), null).el, el);
  });

  it('con un ancla sin elemento o mal codificada cae a las reglas generales', () => {
    assert.equal(scrollBehavior(ruta('/a', '#nada'), ruta('/a'), null), false);
    assert.deepStrictEqual(scrollBehavior(ruta('/a', '#%E0%A4%A'), ruta('/b'), null), { top: 0 });
  });

  it('no desplaza si solo cambia el hash y sube al cambiar de página', () => {
    assert.equal(scrollBehavior(ruta('/a', '#x'), ruta('/a'), null), false);
    assert.deepStrictEqual(scrollBehavior(ruta('/b'), ruta('/a'), null), { top: 0 });
  });
});
