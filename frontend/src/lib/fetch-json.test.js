// Pruebas de fetchJSON: ruta bajo la base, memoria de las respuestas y reintento tras un fallo.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { afterEach, describe, expect, fijarGlobal, fn, it, restaurarGlobales } from '../pruebas.js';
import { fetchJSON } from './fetch-json.js';

const responder = (f) => {
  const pedir = fn(f);
  fijarGlobal('fetch', pedir);
  return pedir;
};
const respuesta = (datos) => async () => ({ ok: true, json: async () => datos });

afterEach(restaurarGlobales);

describe('fetchJSON', () => {
  it('pide la ruta bajo la base y recuerda la respuesta', async () => {
    const pedir = responder(respuesta({ a: 1 }));
    expect(await fetchJSON('data/ok.json')).toEqual({ a: 1 });
    expect(await fetchJSON('data/ok.json')).toEqual({ a: 1 });
    expect(pedir.mock.calls).toEqual([['/data/ok.json']]);
  });

  it('da null si falla y lo vuelve a pedir en el siguiente intento', async () => {
    const fallos = {
      'data/404.json': async () => ({ ok: false }),
      'data/red.json': async () => {
        throw new Error('sin red');
      },
    };
    for (const [url, falla] of Object.entries(fallos)) {
      responder(falla);
      expect(await fetchJSON(url)).toBeNull();
      responder(respuesta([1]));
      expect(await fetchJSON(url)).toEqual([1]);
    }
  });
});
