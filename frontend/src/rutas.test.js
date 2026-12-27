// Pruebas de las rutas: una vista por página, módulos que registran su tag y comodín a «no encontrada». No carga las vistas.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it } from 'node:test';
import { PAGES } from './pages.js';
import { VISTAS, vistaDe } from './rutas.js';

const leer = (ruta) => readFileSync(join(import.meta.dirname, ruta), 'utf8');
// tag → módulo, tal como aparecen en el texto de rutas.js.
const modulos = new Map([...leer('rutas.js').matchAll(/\['([\w-]+)', \(\) => import\('([^']+)'\)\]/g)].map((m) => [m[1], m[2]]));

describe('rutas', () => {
  it('declara la raíz, una vista por página y el comodín', () => {
    assert.deepStrictEqual(Object.keys(VISTAS), PAGES);
    assert.equal(vistaDe('/'), VISTAS.index);
    for (const p of PAGES) assert.equal(vistaDe(`/${p}.html`), VISTAS[p]);
  });

  it('cada ruta apunta a un módulo de views que registra su tag', () => {
    const tags = [...Object.values(VISTAS), vistaDe('/nada/que/ver')].map(([tag]) => tag);
    assert.deepStrictEqual([...modulos.keys()].sort(), [...tags].sort());
    for (const [tag, modulo] of modulos) {
      assert.match(modulo, /^\.\/views\/\w+\.js$/);
      assert.ok(leer(modulo).includes(`definir('${tag}', `), `${modulo} no registra ${tag}`);
    }
  });

  it('resuelve direcciones conocidas y desconocidas', () => {
    assert.equal(vistaDe('/quant.html')[0], 'vista-quant');
    for (const path of ['/nada/que/ver', '/otra.html', '/constructor.html', '/__proto__.html']) {
      assert.equal(vistaDe(path)[0], 'vista-no-encontrada', path);
    }
  });
});
