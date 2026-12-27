// Pruebas de la navegación SPA con los enlaces del backend: qué hrefs son páginas del sitio y qué clics interceptan.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { afterEach, beforeEach, describe, expect, fn, it } from '../pruebas.js';
import { destino } from './destino.js';
import { instalarEnlaces } from './links.js';

describe('destino', () => {
  it('convierte hrefs relativos de páginas en destinos del router', () => {
    expect(destino('visor.html')).toEqual({ path: '/visor.html', hash: '' });
    expect(destino('empresa.html#AAPL')).toEqual({ path: '/empresa.html', hash: '#AAPL' });
  });

  it('ignora externos, descargas, anclas sueltas y páginas desconocidas', () => {
    for (const h of ['https://stockanalysis.com/', 'javascript:alert(1)', '//otro.com/visor.html', 'evaluador.xlsx', '#', '', 'otra.html', 'a/visor.html']) {
      expect(destino(h)).toBeNull();
    }
  });
});

describe('instalarEnlaces', () => {
  let router;
  let quitar;
  let caja;
  // Va después del listener del sitio: anota si lo interceptó y evita que el navegador siga el enlace.
  let interceptado;
  const frenar = (e) => {
    interceptado = e.defaultPrevented;
    e.preventDefault();
  };
  beforeEach(() => {
    router = { push: fn() };
    quitar = instalarEnlaces(router);
    window.addEventListener('click', frenar);
    caja = document.createElement('div');
    document.body.append(caja);
  });
  afterEach(() => {
    quitar();
    window.removeEventListener('click', frenar);
    caja.remove();
  });

  const pulsar = (html, init = {}) => {
    caja.innerHTML = html;
    interceptado = null;
    (caja.querySelector('b') ?? caja.firstElementChild).dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, button: 0, ...init }));
    return interceptado;
  };
  const interno = '<a href="empresa.html#AAPL"><b>AAPL</b></a>';

  it('un clic sobre un enlace del sitio navega sin recargar (también desde un hijo)', () => {
    expect(pulsar(interno)).toBe(true);
    expect(router.push.mock.calls).toEqual([[{ path: '/empresa.html', hash: '#AAPL' }]]);
  });

  it('deja pasar externos, nueva pestaña, descargas y clics con modificadores', () => {
    for (const html of ['<a href="https://x.com/">x</a>', '<a href="visor.html" target="_blank">x</a>', '<a href="visor.html" download>x</a>', '<p>sin enlace</p>']) {
      expect(pulsar(html)).toBe(false);
    }
    for (const tecla of ['ctrlKey', 'metaKey', 'shiftKey', 'altKey']) expect(pulsar(interno, { [tecla]: true })).toBe(false);
    expect(pulsar(interno, { button: 1 })).toBe(false);
    expect(router.push).not.toHaveBeenCalled();
  });

  it('respeta los clics que otro ya atendió', () => {
    caja.addEventListener('click', (e) => e.preventDefault(), { once: true });
    pulsar(interno);
    expect(router.push).not.toHaveBeenCalled();
  });

  it('al desinstalar quita el listener', () => {
    quitar();
    expect(pulsar(interno)).toBe(false);
    expect(router.push).not.toHaveBeenCalled();
  });
});
