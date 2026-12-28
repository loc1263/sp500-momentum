// Pruebas de las rutas: una vista por página, cada una carga su módulo y registra su tag, y comodín a «no encontrada».
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { PAGES } from './pages.js';
import { describe, expect, it } from './pruebas.js';
import { VISTAS, cargarVista, vistaDe } from './rutas.js';

describe('rutas', () => {
  it('declara la raíz, una vista por página y el comodín', () => {
    expect(Object.keys(VISTAS)).toEqual(PAGES);
    expect(vistaDe('/')).toBe(VISTAS.evaluador);
    for (const p of PAGES) expect(vistaDe(`/${p}.html`)).toBe(VISTAS[p]);
  });

  it('cada ruta carga su vista y registra su tag', async () => {
    for (const path of ['/', ...PAGES.map((p) => `/${p}.html`), '/nada/que/ver']) {
      const tag = await cargarVista(path);
      expect(tag).toBe(vistaDe(path)[0]);
      expect(customElements.get(tag)).toBeTruthy();
    }
  });

  it('resuelve direcciones conocidas y desconocidas', () => {
    expect(vistaDe('/quant.html')[0]).toBe('vista-quant');
    for (const path of ['/nada/que/ver', '/otra.html', '/constructor.html', '/__proto__.html']) expect(vistaDe(path)[0]).toBe('vista-no-encontrada');
  });
});
