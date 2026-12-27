// Pruebas del router: direcciones bajo la base, navegación con carga diferida, query y hash, historial y comportamiento del scroll.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { fijarQuery } from '../controllers/url.js';
import { afterEach, beforeEach, describe, expect, fn, hasta, it, spyOn } from '../pruebas.js';
import { crearRouter, router as global, scrollBehavior } from './router.js';

const agregados = [];
const agregar = (id) => {
  const el = Object.assign(document.createElement('div'), { id });
  document.body.append(el);
  agregados.push(el);
  return el;
};

let desplazar;
let escuchar;
beforeEach(() => {
  window.history.replaceState(null, '', '/');
  desplazar = spyOn(window, 'scrollTo').mockImplementation(() => {});
  escuchar = spyOn(window, 'addEventListener');
});
afterEach(() => {
  // Los routers de una prueba no deben reaccionar en las siguientes.
  for (const [tipo, f] of escuchar.mock.calls) window.removeEventListener(tipo, f);
  escuchar.mockRestore();
  desplazar.mockRestore();
  agregados.splice(0).forEach((el) => el.remove());
  window.scrollTo(0, 0);
});

const cargador = () => fn(async (path) => `vista:${path}`);
const tarea = () => new Promise((ok) => setTimeout(ok));

describe('direcciones', () => {
  it('href antepone la base con subruta', () => {
    const r = crearRouter({ base: '/repo/' });
    expect(r.href('/quant.html')).toBe('/repo/quant.html');
    expect(r.href({ path: '/empresa.html', hash: 'AAPL' })).toBe('/repo/empresa.html#AAPL');
    expect(r.href({ path: '/', query: { a: '1' } })).toBe('/repo/?a=1');
  });

  it('con subruta, la ruta interna no lleva la base', async () => {
    window.history.replaceState(null, '', '/repo/quant.html?x=1#a');
    const r = crearRouter({ base: '/repo/' });
    await r.iniciar(cargador());
    const { path, query, hash } = r.ruta.value;
    expect({ path, query, hash }).toEqual({ path: '/quant.html', query: { x: '1' }, hash: '#a' });
    expect(r.vista.value).toBe('vista:/quant.html');
    await r.push('/about.html');
    expect(window.location.pathname).toBe('/repo/about.html');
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
    expect(r.ruta.value.path).toBe('/about.html');
    expect(r.vista.value).toBe('vista:/about.html');
    expect(window.location.pathname).toBe('/about.html');
  });

  it('cambiar la query con replace conserva el hash y no vuelve a cargar la vista', async () => {
    await global.push('/empresa.html#AAPL');
    fijarQuery({ q: 'x' });
    expect(global.ruta.value.fullPath).toBe('/empresa.html?q=x#AAPL');
    expect(window.location.hash).toBe('#AAPL');

    window.history.replaceState(null, '', '/empresa.html#MSFT');
    const r = crearRouter();
    const cargar = cargador();
    await r.iniciar(cargar);
    await r.replace({ query: { a: '1' }, hash: r.ruta.value.hash });
    expect(r.ruta.value.fullPath).toBe('/empresa.html?a=1#MSFT');
    expect(cargar.mock.calls.length).toBe(1);
  });

  it('popstate vuelve a la dirección y vista anteriores', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    await r.push('/quant.html');
    await r.push('/about.html');
    window.history.back();
    await hasta(() => r.vista.value === 'vista:/quant.html');
    expect(r.ruta.value.path).toBe('/quant.html');
    expect(r.vista.value).toBe('vista:/quant.html');
  });

  it('popstate sin estado (hash escrito a mano) crea una entrada nueva', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    window.history.pushState(null, '', '/#manual');
    window.dispatchEvent(new PopStateEvent('popstate', { state: null }));
    await tarea();
    expect(r.ruta.value.hash).toBe('#manual');
    expect(window.history.state).toEqual({ pos: 1 });
  });

  it('push de la misma dirección no agrega historial y vuelve a desplazar', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    await r.push('/quant.html#x');
    const estado = window.history.state;
    const ancla = agregar('x');
    ancla.scrollIntoView = fn();
    await r.push('/quant.html#x');
    await tarea();
    expect(window.history.state).toBe(estado);
    expect(ancla.scrollIntoView.mock.calls.length > 0).toBeTruthy();
  });

  it('si la vista no baja abre la dirección con una carga completa', async () => {
    const recargar = fn();
    const r = crearRouter({ base: '/repo/', recargar });
    await r.iniciar(async (path) => {
      if (path === '/quant.html') throw new Error('sin archivo');
      return `vista:${path}`;
    });
    await r.push('/quant.html');
    expect(recargar.mock.calls).toEqual([['/repo/quant.html']]);
  });

  it('guarda el scroll al salir de la página y lo recupera al iniciar', async () => {
    const r = crearRouter();
    await r.iniciar(cargador());
    agregar('alto').style.cssText = 'width:9000px;height:9000px';
    desplazar.mockRestore();
    window.scrollTo(3, 120);
    desplazar = spyOn(window, 'scrollTo').mockImplementation(() => {});
    window.dispatchEvent(new Event('pagehide'));
    expect(window.history.state).toEqual({ pos: 0, scroll: { left: 3, top: 120 } });
    await crearRouter().iniciar(cargador());
    await tarea();
    expect(desplazar.mock.calls.at(-1)).toEqual([3, 120]);
  });
});

describe('scrollBehavior', () => {
  const ruta = (path, hash = '') => ({ path, hash });

  it('conserva la posición guardada al volver atrás', () => {
    const guardada = { left: 0, top: 120 };
    expect(scrollBehavior(ruta('/a'), ruta('/b'), guardada)).toBe(guardada);
  });

  it('va al elemento del ancla si existe', () => {
    const el = agregar('AAPL');
    expect(scrollBehavior(ruta('/a', '#AAPL'), ruta('/b'), null).el).toBe(el);
  });

  it('con un ancla sin elemento o mal codificada cae a las reglas generales', () => {
    expect(scrollBehavior(ruta('/a', '#nada'), ruta('/a'), null)).toBe(false);
    expect(scrollBehavior(ruta('/a', '#%E0%A4%A'), ruta('/b'), null)).toEqual({ top: 0 });
  });

  it('no desplaza si solo cambia el hash y sube al cambiar de página', () => {
    expect(scrollBehavior(ruta('/a', '#x'), ruta('/a'), null)).toBe(false);
    expect(scrollBehavior(ruta('/b'), ruta('/a'), null)).toEqual({ top: 0 });
  });
});
