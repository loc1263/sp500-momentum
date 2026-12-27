// Pruebas de bunny.js: no se instala con «reducir movimiento», pasea, huye del cursor, se queda quieto arrinconado y saluda al hacer clic.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { afterEach, beforeEach, describe, expect, fijarGlobal, it, restaurarGlobales } from '../pruebas.js';
import { instalarConejito } from './bunny.js';

let cuadros;
let reloj;
// El tiempo de cada cuadro avanza sobre el anterior.
const siguiente = (ms = 1000) => cuadros.at(-1)((reloj += ms));
const x = () => Number(/translateX\(([\d.]+)px\)/.exec(document.querySelector('.bunny').style.transform)[1]);

beforeEach(() => {
  cuadros = [];
  reloj = performance.now();
  fijarGlobal('requestAnimationFrame', (cb) => cuadros.push(cb));
  fijarGlobal('matchMedia', () => ({ matches: false }));
});

afterEach(() => {
  restaurarGlobales();
  document.body.innerHTML = '';
});

describe('instalarConejito', () => {
  it('no hace nada con «reducir movimiento»', () => {
    fijarGlobal('matchMedia', () => ({ matches: true }));
    instalarConejito();
    expect(document.querySelector('.bunny')).toBeNull();
  });

  it('pasea hacia la derecha mirando a ese lado', () => {
    instalarConejito();
    siguiente();
    expect(x()).toBeCloseTo(4);
    expect(document.querySelector('.turn').style.transform).toBe('scaleX(-1)');
    expect(document.querySelector('.hop').classList.contains('moving')).toBe(true);
  });

  it('da la vuelta al llegar al borde derecho', () => {
    instalarConejito();
    for (let i = 0; i < 400; i++) siguiente();
    expect(x()).toBeLessThan(window.innerWidth - 40);
    expect(x()).toBeGreaterThan(0);
    expect(document.querySelector('.turn').style.transform).toBe('scaleX(1)');
  });

  it('huye del cursor cercano', () => {
    instalarConejito();
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 10, clientY: window.innerHeight - 20 }));
    siguiente();
    expect(x()).toBeCloseTo(9.5);
  });

  it('arrinconado contra el borde izquierdo se queda quieto', () => {
    instalarConejito();
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 30, clientY: window.innerHeight - 20 }));
    siguiente();
    expect(x()).toBe(0);
  });

  it('con el cursor encima no huye', () => {
    instalarConejito();
    const cuerpo = document.querySelector('.body');
    cuerpo.dispatchEvent(new MouseEvent('mouseenter'));
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 10, clientY: window.innerHeight - 20 }));
    siguiente();
    expect(x()).toBeCloseTo(4);
    cuerpo.dispatchEvent(new MouseEvent('mouseleave'));
    siguiente();
    expect(x()).toBeGreaterThan(4);
  });

  it('saluda al hacer clic, se detiene y retira el cartel', () => {
    const pendientes = new Map();
    const cancelar = window.clearTimeout.bind(window);
    let id = 0;
    fijarGlobal('setTimeout', (f, ms) => (pendientes.set(--id, { f, ms }), id));
    fijarGlobal('clearTimeout', (n) => pendientes.delete(n) || cancelar(n));
    instalarConejito();
    const cuerpo = document.querySelector('.body');
    cuerpo.click();
    cuerpo.click();
    expect(document.querySelectorAll('.sign')).toHaveLength(1);
    expect(document.querySelector('.sign').textContent).toContain('Hola');
    siguiente();
    expect(x()).toBe(0);
    expect([...pendientes.values()].map((p) => p.ms)).toEqual([2500]);
    pendientes.forEach((p) => p.f());
    expect(document.querySelector('.sign')).toBeNull();
    siguiente();
    expect(x()).toBeGreaterThan(0);
  });
});
