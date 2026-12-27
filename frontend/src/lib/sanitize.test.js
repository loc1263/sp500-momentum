// Pruebas del saneado de HTML: conserva el marcado legítimo de los gráficos y celdas y elimina lo ejecutable.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { afterEach, describe, expect, fijarGlobal, fn, it, restaurarGlobales } from '../pruebas.js';
import { htmlLimpio } from './sanitize.js';

const agregados = [];
// Inserta el marcado de modo que se ejecute todo lo que traiga activo, incluidos los <script>, y da tiempo a los eventos de carga.
async function insertar(marcado) {
  const caja = document.body.appendChild(document.createElement('div'));
  agregados.push(caja);
  caja.append(document.createRange().createContextualFragment(marcado));
  await new Promise((r) => setTimeout(r, 100));
  return caja;
}

afterEach(() => {
  agregados.splice(0).forEach((c) => c.remove());
  restaurarGlobales();
});

describe('htmlLimpio', () => {
  it('conserva un SVG con sus atributos, estilos y textos', () => {
    const svg = '<svg class="dv-svg" viewBox="0 0 10 10" role="img"><rect x="1" style="fill:#abc"><title>A &amp; B</title></rect><text x="2">Hola <tspan class="n">x</tspan></text></svg>';
    expect(htmlLimpio(svg)).toBe(svg);
  });

  it('conserva el marcado de las celdas', () => {
    const celda = 'AAPL <span class="pos">+5,0 %</span>, MSFT <span class="neg">-1,0 %</span>';
    expect(htmlLimpio(celda)).toBe(celda);
  });

  it('elimina scripts, objetos incrustados e imágenes con manejadores', async () => {
    // Control: sin sanear, este método de inserción sí ejecuta código.
    fijarGlobal('x', 0);
    await insertar('<script>window.x=1</script>');
    expect(window.x).toBe(1);
    window.x = 0;
    const sucio = 'a<script>window.x=1</script><img src=x onerror="window.x=1"><iframe src="//x"></iframe><svg><foreignObject><div>x</div></foreignObject></svg>b';
    const limpio = htmlLimpio(sucio);
    expect(limpio).toBe('a<svg></svg>b');
    await insertar(limpio);
    expect(window.x).toBe(0);
  });

  it('quita manejadores de eventos y esquemas peligrosos', async () => {
    const manejador = fn();
    const alerta = fn();
    fijarGlobal('x', manejador);
    fijarGlobal('alert', alerta);
    const out = htmlLimpio('<a href="javascript:alert(1)" onclick="x()">e</a><a href="https://sec.gov/x" target="_blank">ok</a><svg onload="x()"><a xlink:href="data:text/html,x">z</a></svg>');
    expect(out).not.toMatch(/javascript:|onclick|onload|data:/i);
    expect(out).toContain('href="https://sec.gov/x"');
    const caja = await insertar(out);
    // Los enlaces http se frenan para no salir de la página.
    caja.addEventListener('click', (e) => e.target.closest('a')?.getAttribute('href')?.startsWith('https:') && e.preventDefault());
    for (const el of caja.querySelectorAll('*')) el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    await new Promise((r) => setTimeout(r, 100));
    expect(manejador).not.toHaveBeenCalled();
    expect(alerta).not.toHaveBeenCalled();
  });

  it('quita estilos con expresiones y devuelve vacío sin entrada', () => {
    expect(htmlLimpio('<span style="width:expression(alert(1))">x</span>')).toBe('<span>x</span>');
    expect(htmlLimpio('')).toBe('');
    expect(htmlLimpio(null)).toBe('');
  });
});
