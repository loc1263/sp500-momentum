// Pruebas de Buscador: atajos «/» y Ctrl+K, carga diferida de índices, navegación con teclado, ir al resultado y cierre.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { shell } from '../controllers/pagina.js';
import { olvidarJSON } from '../lib/fetch-json.js';
import { router } from '../lib/router.js';
import { beforeEach, clic, describe, esperar, expect, fn, it, montar as crear, simularJSON } from '../pruebas.js';
import './Buscador.js';

const respuestas = {
  'data/panel-empresas.json': { Body: { filas: [{ simbolo: 'AAA', nombre: 'Alfa Corp', sector: 'Tech' }, { simbolo: 'ALF', nombre: 'Alfonso SA', sector: 'Salud' }] } },
  'data/panel-carteras.json': { Body: { gestores: [{ slug: 'ana', persona: 'Ana Alfaro', nombre: 'Fondo Ana' }] } },
};

const pedir = fn();

async function montar() {
  await router.replace('/');
  return crear('buscador-global');
}

const tecla = (key, extra = {}, objetivo = document.body) => objetivo.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...extra }));
const dialogo = () => document.querySelector('[role=dialog]');
const entrada = () => document.querySelector('input[role=combobox]');
const escribir = async (texto) => {
  entrada().value = texto;
  entrada().dispatchEvent(new Event('input', { bubbles: true }));
  await esperar();
};
const opciones = () => [...document.querySelectorAll('[role=option]')].map((o) => o.textContent.trim().replace(/\s+/g, ' '));

beforeEach(() => {
  pedir.mockReset();
  pedir.mockImplementation((ruta) => respuestas[ruta] ?? null);
  simularJSON(pedir);
  shell.value = { Groups: [{ Label: 'Panel', Links: [{ Label: 'Alfa sección', Href: 'quant.html' }] }] };
  document.body.innerHTML = '';
});

describe('Buscador', () => {
  it('abre con el botón, baja los índices una sola vez y enfoca la entrada', async () => {
    const w = await montar();
    expect(dialogo()).toBeNull();
    await clic(w.querySelector('button.buscar'));
    expect(dialogo()).not.toBeNull();
    expect(document.activeElement).toBe(entrada());
    tecla('Escape');
    // Sin la memoria de fetchJSON, un segundo pedido del componente llegaría a la red.
    olvidarJSON();
    await clic(w.querySelector('button.buscar'));
    expect(pedir).toHaveBeenCalledTimes(2);
    w.remove();
  });

  it('abre con Ctrl+K y con «/» salvo que se esté escribiendo', async () => {
    const w = await montar();
    tecla('k', { ctrlKey: true });
    await esperar();
    expect(dialogo()).not.toBeNull();
    tecla('Escape');
    await esperar();
    expect(dialogo()).toBeNull();

    const campo = document.body.appendChild(document.createElement('input'));
    tecla('/', {}, campo);
    await esperar();
    expect(dialogo()).toBeNull();
    tecla('/', { ctrlKey: true });
    expect(dialogo()).toBeNull();
    tecla('/');
    await esperar();
    expect(dialogo()).not.toBeNull();
    w.remove();
  });

  it('busca en secciones, empresas y gestores con sus grupos', async () => {
    const w = await montar();
    tecla('/');
    await esperar();
    await escribir('alf');
    expect(document.querySelectorAll('.bus-grupo')).toHaveLength(3);
    expect(opciones().some((o) => o.startsWith('Alfa sección'))).toBe(true);
    expect(opciones().some((o) => o.startsWith('AAA'))).toBe(true);
    expect(opciones().some((o) => o.startsWith('Ana Alfaro'))).toBe(true);
    await escribir('zzzz');
    expect(document.querySelector('.bus-vacio').textContent).toContain('Sin resultados para «zzzz»');
    w.remove();
  });

  it('las flechas recorren los resultados y Enter navega al activo', async () => {
    const w = await montar();
    tecla('/');
    await esperar();
    await escribir('alf');
    const n = opciones().length;
    const actual = () => [...document.querySelectorAll('[role=option]')].findIndex((o) => o.classList.contains('act'));
    expect(actual()).toBe(0);
    tecla('ArrowUp', {}, entrada());
    await esperar();
    expect(actual()).toBe(n - 1);
    tecla('ArrowDown', {}, entrada());
    await esperar();
    expect(actual()).toBe(0);
    tecla('Enter', {}, entrada());
    await esperar();
    expect(router.ruta.value.path).toBe('/quant.html');
    expect(dialogo()).toBeNull();
    w.remove();
  });

  it('un clic en el resultado navega y un clic en el fondo cierra', async () => {
    const w = await montar();
    tecla('/');
    await esperar();
    await escribir('alfa sec');
    document.querySelector('[role=option]').click();
    await esperar();
    expect(router.ruta.value.path).toBe('/quant.html');

    tecla('/');
    await esperar();
    document.querySelector('.bus-fondo').dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    await esperar();
    expect(dialogo()).toBeNull();
    w.remove();
  });

  it('con otras teclas no hace nada y mover el mouse cambia el activo', async () => {
    const w = await montar();
    tecla('/');
    await esperar();
    await escribir('alf');
    const ev = new KeyboardEvent('keydown', { key: 'a', cancelable: true });
    entrada().dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
    document.querySelectorAll('[role=option]')[1].dispatchEvent(new MouseEvent('mousemove', { bubbles: true }));
    await esperar();
    expect(document.querySelectorAll('[role=option]')[1].classList.contains('act')).toBe(true);
    w.remove();
  });

  it('si los índices no bajan vuelve a intentarlo en la próxima apertura', async () => {
    pedir.mockImplementation(() => null);
    const w = await montar();
    tecla('/');
    await esperar();
    tecla('Escape');
    tecla('/');
    await esperar();
    expect(pedir).toHaveBeenCalledTimes(4);
    w.remove();
  });

  it('al desmontar quita los atajos', async () => {
    const w = await montar();
    w.remove();
    tecla('/');
    await esperar();
    expect(dialogo()).toBeNull();
  });
});
