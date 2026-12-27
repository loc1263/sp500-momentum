// Pruebas de la navegación SPA con los enlaces del backend: qué hrefs son páginas del sitio y qué clics interceptan.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import assert from 'node:assert/strict';
import { afterEach, beforeEach, describe, it, mock } from 'node:test';
import { destino } from './destino.js';
import { instalarEnlaces } from './links.js';

describe('destino', () => {
  it('convierte hrefs relativos de páginas en destinos del router', () => {
    assert.deepStrictEqual(destino('visor.html'), { path: '/visor.html', hash: '' });
    assert.deepStrictEqual(destino('empresa.html#AAPL'), { path: '/empresa.html', hash: '#AAPL' });
  });

  it('ignora externos, descargas, anclas sueltas y páginas desconocidas', () => {
    for (const h of ['https://stockanalysis.com/', 'javascript:alert(1)', '//otro.com/visor.html', 'evaluador.xlsx', '#', '', 'otra.html', 'a/visor.html']) {
      assert.equal(destino(h), null, h);
    }
  });
});

describe('instalarEnlaces', () => {
  const oyentes = new Map();
  globalThis.document = {
    addEventListener: (tipo, f) => oyentes.set(tipo, f),
    removeEventListener: (tipo, f) => oyentes.get(tipo) === f && oyentes.delete(tipo),
  };

  let router;
  let quitar;
  beforeEach(() => {
    router = { push: mock.fn() };
    quitar = instalarEnlaces(router);
  });
  afterEach(() => quitar());

  const enlace = (atributos) => ({
    target: atributos.target ?? '',
    getAttribute: (n) => atributos[n] ?? null,
    hasAttribute: (n) => n in atributos,
  });
  // `a` es el ancestro <a href> del elemento pulsado.
  const clic = (a, init = {}) => {
    const ev = {
      button: 0,
      defaultPrevented: false,
      target: { closest: (sel) => (sel === 'a[href]' ? a : null) },
      preventDefault() {
        this.defaultPrevented = true;
      },
      ...init,
    };
    oyentes.get('click')(ev);
    return ev;
  };
  const interno = enlace({ href: 'empresa.html#AAPL' });

  it('un clic sobre un enlace del sitio navega sin recargar (también desde un hijo)', () => {
    const ev = clic(interno);
    assert.deepStrictEqual(router.push.mock.calls.map((c) => c.arguments), [[{ path: '/empresa.html', hash: '#AAPL' }]]);
    assert.equal(ev.defaultPrevented, true);
  });

  it('deja pasar externos, nueva pestaña, descargas y clics con modificadores', () => {
    clic(enlace({ href: 'https://x.com/' }));
    clic(enlace({ href: 'visor.html', target: '_blank' }));
    clic(enlace({ href: 'visor.html', download: '' }));
    for (const tecla of ['ctrlKey', 'metaKey', 'shiftKey', 'altKey']) clic(interno, { [tecla]: true });
    clic(interno, { button: 1 });
    clic(interno, { defaultPrevented: true });
    clic(null);
    assert.equal(router.push.mock.callCount(), 0);
  });

  it('al desinstalar quita el listener', () => {
    quitar();
    assert.equal(oyentes.has('click'), false);
  });
});
