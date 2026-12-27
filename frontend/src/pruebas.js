// Pruebas en el navegador (topwx web --probar): registro y ejecución, comparaciones, funciones simuladas y utilidades para manejar componentes.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { olvidarJSON } from './lib/fetch-json.js';

const LIMITE_MS = 10_000;
// El original: una prueba puede reemplazar setTimeout.
const programar = window.setTimeout.bind(window);

// ---- Registro y ejecución ----

const crearGrupo = (nombre, padre) => ({ nombre, padre, pruebas: [], antes: [], despues: [], antesDeTodo: [], despuesDeTodo: [] });
const raiz = crearGrupo('', null);
let grupo = raiz;

export function describe(nombre, cuerpo) {
  const g = crearGrupo(nombre, grupo);
  grupo.pruebas.push(g);
  grupo = g;
  cuerpo();
  grupo = g.padre;
}
export const it = (nombre, cuerpo) => grupo.pruebas.push({ nombre, cuerpo });
export const beforeEach = (f) => grupo.antes.push(f);
export const afterEach = (f) => grupo.despues.push(f);
export const beforeAll = (f) => grupo.antesDeTodo.push(f);
export const afterAll = (f) => grupo.despuesDeTodo.push(f);

const conLimite = (promesa) => {
  let reloj;
  const limite = new Promise((_, no) => (reloj = programar(() => no(new Error(`superó ${LIMITE_MS / 1000} s`)), LIMITE_MS)));
  return Promise.race([promesa, limite]).finally(() => clearTimeout(reloj));
};

// Errores que nadie captura (en un evento, un repintado o una promesa): hacen fallar la prueba en curso.
const sueltos = [];
window.addEventListener('error', (e) => sueltos.push(e.error ?? new Error(e.message)));
window.addEventListener('unhandledrejection', (e) => sueltos.push(e.reason));

async function correrPrueba(p, cadena) {
  const errores = [];
  const intentar = async (f) => {
    try {
      await conLimite((async () => f())());
    } catch (e) {
      errores.push(e);
    }
  };
  sueltos.length = 0;
  for (const g of cadena) for (const f of g.antes) await intentar(f);
  if (!errores.length) await intentar(p.cuerpo);
  for (const g of [...cadena].reverse()) for (const f of g.despues) await intentar(f);
  // El navegador avisa de las promesas sin capturar en una tarea posterior.
  await esperar(2);
  return [...errores, ...sueltos].map((e) => String(e?.stack ?? e));
}

async function correrGrupo(g, cadena, resultados) {
  const camino = [...cadena, g];
  for (const f of g.antesDeTodo) await f();
  for (const p of g.pruebas) {
    if (p.pruebas) await correrGrupo(p, camino, resultados);
    else resultados.push({ nombre: [...camino.map((x) => x.nombre), p.nombre].filter(Boolean).join(' › '), errores: await correrPrueba(p, camino) });
  }
  for (const f of g.despuesDeTodo) await f();
}

// La llama la página de pruebas después de importar un archivo.
export async function correr() {
  const resultados = [];
  await correrGrupo(raiz, [], resultados);
  return resultados;
}

// ---- Comparaciones ----

const COMODIN = Symbol('comodín');
const comodin = (nombre, cumple) => ({ [COMODIN]: cumple, toString: () => nombre });
const esObjeto = (x) => x !== null && typeof x === 'object';
const claves = (o) => Object.keys(o).filter((k) => o[k] !== undefined);

function igual(a, b) {
  if (esObjeto(b) && b[COMODIN]) return b[COMODIN](a);
  if (Object.is(a, b)) return true;
  if (!esObjeto(a) || !esObjeto(b) || a instanceof Node || b instanceof Node) return false;
  if (Object.prototype.toString.call(a) !== Object.prototype.toString.call(b)) return false;
  if (a instanceof Date) return a.getTime() === b.getTime();
  if (a instanceof Error) return a.message === b.message;
  if (a instanceof Map || a instanceof Set) return igual([...a], [...b]);
  if (Array.isArray(a)) return a.length === b.length && a.every((x, i) => igual(x, b[i]));
  const ka = claves(a);
  return ka.length === claves(b).length && ka.every((k) => Object.hasOwn(b, k) && igual(a[k], b[k]));
}
const contieneCampos = (a, b) =>
  esObjeto(b) && !b[COMODIN] && !Array.isArray(b) ? esObjeto(a) && Object.keys(b).every((k) => contieneCampos(a[k], b[k])) : Array.isArray(b) ? Array.isArray(a) && a.length === b.length && b.every((x, i) => contieneCampos(a[i], x)) : igual(a, b);

function mostrar(x) {
  if (typeof x === 'function') return x.name || 'función';
  if (x instanceof Element) return x.outerHTML.slice(0, 300);
  if (esObjeto(x) && x[COMODIN]) return String(x);
  try {
    const t = JSON.stringify(x, (_, v) => (v instanceof Map || v instanceof Set ? [...v] : v === undefined ? 'undefined' : esObjeto(v) && v[COMODIN] ? String(v) : v));
    return (t ?? String(x)).slice(0, 600);
  } catch {
    return String(x);
  }
}

function lanza(f, esperado) {
  try {
    f();
  } catch (e) {
    return esperado === undefined || (esperado instanceof RegExp ? esperado.test(e.message) : String(e.message).includes(esperado));
  }
  return false;
}

const COMPARACIONES = {
  toBe: (a, b) => Object.is(a, b),
  toEqual: igual,
  toMatchObject: contieneCampos,
  toBeNull: (a) => a === null,
  toBeUndefined: (a) => a === undefined,
  toBeTruthy: (a) => !!a,
  toContain: (a, b) => (typeof a === 'string' ? a.includes(b) : [...a].includes(b)),
  toHaveLength: (a, n) => a.length === n,
  toMatch: (a, re) => (typeof re === 'string' ? a.includes(re) : re.test(a)),
  toBeCloseTo: (a, b, digitos = 2) => Math.abs(a - b) < 10 ** -digitos / 2,
  toBeGreaterThan: (a, b) => a > b,
  toBeGreaterThanOrEqual: (a, b) => a >= b,
  toBeLessThan: (a, b) => a < b,
  toThrow: lanza,
  toHaveBeenCalled: (f) => f.mock.calls.length > 0,
  toHaveBeenCalledTimes: (f, n) => f.mock.calls.length === n,
  toHaveBeenCalledWith: (f, ...args) => f.mock.calls.some((c) => igual(c, args)),
  toHaveBeenLastCalledWith: (f, ...args) => igual(f.mock.calls.at(-1), args),
};

export function expect(valor) {
  const armar = (negado) =>
    Object.fromEntries(
      Object.entries(COMPARACIONES).map(([nombre, cumple]) => [
        nombre,
        (...args) => {
          if (cumple(valor, ...args) !== negado) return;
          throw new Error(`se esperaba ${mostrar(valor?.mock?.calls ?? valor)} ${negado ? 'not.' : ''}${nombre} ${args.map(mostrar).join(', ')}`);
        },
      ]),
    );
  return { ...armar(false), not: armar(true) };
}
expect.any = (tipo) => comodin(`any(${tipo.name})`, (a) => a instanceof tipo || typeof a === tipo.name.toLowerCase());
expect.objectContaining = (o) => comodin(`objectContaining(${mostrar(o)})`, (a) => contieneCampos(a, o));
expect.arrayContaining = (l) => comodin(`arrayContaining(${mostrar(l)})`, (a) => l.every((x) => a.some((y) => igual(y, x))));

// ---- Simulaciones ----

// Función que registra sus llamadas en f.mock.calls.
export function fn(implementacion) {
  const original = implementacion;
  const f = function (...args) {
    f.mock.calls.push(args);
    return implementacion?.apply(this, args);
  };
  f.mock = { calls: [] };
  f.mockImplementation = (i) => ((implementacion = i), f);
  f.mockResolvedValue = (v) => f.mockImplementation(async () => v);
  f.mockClear = () => ((f.mock.calls = []), f);
  f.mockReset = () => ((implementacion = original), f.mockClear());
  return f;
}

export function spyOn(objeto, nombre) {
  const d = Object.getOwnPropertyDescriptor(objeto, nombre);
  const original = objeto[nombre];
  const f = fn(original);
  Object.defineProperty(objeto, nombre, { value: f, configurable: true, writable: true });
  f.mockRestore = () => (d ? Object.defineProperty(objeto, nombre, d) : delete objeto[nombre]);
  return f;
}

// Variables globales reemplazadas durante una prueba (no sirve con window, document ni location, que el navegador no deja cambiar).
const originales = new Map();
export function fijarGlobal(nombre, valor) {
  if (!originales.has(nombre)) originales.set(nombre, Object.getOwnPropertyDescriptor(window, nombre));
  Object.defineProperty(window, nombre, { value: valor, configurable: true, writable: true, enumerable: true });
}
export function restaurarGlobales() {
  for (const [nombre, d] of originales) {
    if (d) Object.defineProperty(window, nombre, d);
    else delete window[nombre];
  }
  originales.clear();
}

// Los JSON del sitio salen de datos(ruta), p. ej. 'data/index.json'; null equivale a que no exista. Vacía lo que fetchJSON recordaba.
export function simularJSON(datos) {
  olvidarJSON();
  window.fetch = async (url) => {
    const d = await datos(String(url).replace(/^\//, ''));
    return { ok: d !== null && d !== undefined, json: async () => structuredClone(d) };
  };
}

// ---- Componentes ----

// Espera promesas pendientes y los repintados de Lit que desencadenan.
export async function esperar(vueltas = 3) {
  for (let i = 0; i < vueltas; i++) await new Promise((r) => programar(r));
}

// Espera hasta que condicion() se cumpla.
export async function hasta(condicion, limite = 3000) {
  const fin = performance.now() + limite;
  while (!condicion()) {
    if (performance.now() > fin) throw new Error(`no se cumplió en ${limite} ms: ${condicion}`);
    await new Promise((r) => programar(r, 10));
  }
}

// Crea el componente con sus propiedades y lo agrega a <body>. Para desmontar: el.remove().
export async function montar(tag, props = {}) {
  const el = Object.assign(document.createElement(tag), props);
  document.body.append(el);
  await esperar();
  return el;
}

export const texto = (el) => (el?.textContent ?? '').trim();

export async function clic(el, init = {}) {
  el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, button: 0, ...init }));
  await esperar();
}

export async function tecla(el, key, init = {}) {
  const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init });
  el.dispatchEvent(e);
  await esperar();
  return e;
}

// Escribe en un control (texto, select, casilla o radio) y avisa como el navegador: input y luego change.
export async function poner(el, valor) {
  if (el.type === 'checkbox' || el.type === 'radio') el.checked = valor;
  else el.value = valor;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  el.dispatchEvent(new Event('change', { bubbles: true }));
  await esperar();
}
