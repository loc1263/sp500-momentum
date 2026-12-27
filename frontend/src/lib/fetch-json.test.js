// Pruebas de fetchJSON: ruta bajo la base, memoria de las respuestas y reintento tras un fallo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import assert from 'node:assert/strict';
import { describe, it, mock } from 'node:test';
import { fetchJSON } from './fetch-json.js';

const respuesta = (datos) => async () => ({ ok: true, json: async () => datos });

describe('fetchJSON', () => {
  it('pide la ruta bajo la base y recuerda la respuesta', async () => {
    globalThis.fetch = mock.fn(respuesta({ a: 1 }));
    assert.deepStrictEqual(await fetchJSON('data/ok.json'), { a: 1 });
    assert.deepStrictEqual(await fetchJSON('data/ok.json'), { a: 1 });
    assert.deepStrictEqual(fetch.mock.calls.map((c) => c.arguments), [['/data/ok.json']]);
  });

  it('da null si falla y lo vuelve a pedir en el siguiente intento', async () => {
    const fallos = {
      'data/404.json': async () => ({ ok: false }),
      'data/red.json': async () => {
        throw new Error('sin red');
      },
    };
    for (const [url, falla] of Object.entries(fallos)) {
      globalThis.fetch = mock.fn(falla);
      assert.equal(await fetchJSON(url), null);
      globalThis.fetch = mock.fn(respuesta([1]));
      assert.deepStrictEqual(await fetchJSON(url), [1]);
    }
  });
});
