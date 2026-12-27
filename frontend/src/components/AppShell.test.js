// Pruebas de AppShell: cabecera, pestañas con enlaces, submenú, botón de tema.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { html } from '../../vendor/lit.js';
import { shell } from '../controllers/pagina.js';
import { router } from '../lib/router.js';
import { tema } from '../lib/tema.js';
import { afterEach, beforeEach, clic, describe, esperar, expect, it, montar as crear, texto } from '../pruebas.js';
import './AppShell.js';

const datos = (page, activa) => ({
  Page: page, SiteName: 'Momentum y Scores', Title: 'Titulo', Sub: 'sub', Footer: 'pie',
  Home: { Label: 'Home', Href: 'index.html', Active: false }, About: { Label: 'About', Href: 'about.html', Active: false },
  Groups: [{ Label: 'Grupo', Links: [{ Label: 'Top', Href: 'index.html', Active: activa === 0 }, { Label: 'ETFs', Href: 'etfq.html', Active: activa === 1 }] }],
});

async function montar() {
  await router.push('/index.html');
  return crear('app-shell', { contenido: html`<p id="contenido">hola</p>` });
}

const $ = (w, s) => w.querySelector(s);
const $$ = (w, s) => [...w.querySelectorAll(s)];

describe('AppShell', () => {
  beforeEach(() => {
    localStorage.removeItem('theme');
    document.body.innerHTML = '';
    document.documentElement.dataset.theme = 'light';
    tema.value = 'light';
  });
  afterEach(() => {
    document.body.innerHTML = '';
    localStorage.removeItem('theme');
  });

  it('pinta la cáscara del backend y el contenido', async () => {
    shell.value = datos('index', 0);
    const w = await montar();
    expect(texto($(w, 'h1'))).toBe('Momentum y Scores');
    expect(texto($(w, 'h2.section'))).toBe('Titulo');
    expect(texto($(w, 'footer'))).toBe('pie');
    expect($(w, '#contenido')).not.toBeNull();
    const enlaces = $$(w, '.subnav a');
    expect([...enlaces[0].classList]).toContain('active');
    expect(enlaces[0].getAttribute('aria-current')).toBe('page');
    expect(enlaces[1].getAttribute('href')).toBe('/etfq.html');
    expect([...$(w, 'a.tab').classList]).toContain('active');
  });

  it('un grupo de varias páginas es una sola pestaña, con submenú solo cuando está activo', async () => {
    shell.value = datos('index', 0);
    const w = await montar();
    expect($$(w, 'a.tab')).toHaveLength(1);
    expect(texto($(w, 'a.tab'))).toBe('Grupo');
    expect($(w, 'a.tab').getAttribute('href')).toBe('/index.html');
    shell.value = datos('about', null);
    await esperar();
    expect($(w, '.subnav')).toBeNull();
  });

  it('el botón de tema alterna claro / oscuro y lo recuerda', async () => {
    shell.value = datos('index', 0);
    const w = await montar();
    const btn = $(w, '#theme');
    expect(texto(btn)).toContain('Oscuro');
    await clic(btn);
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(localStorage.getItem('theme')).toBe('dark');
    expect(texto(btn)).toContain('Claro');
    await clic(btn);
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(texto(btn)).toContain('Oscuro');
  });
});
