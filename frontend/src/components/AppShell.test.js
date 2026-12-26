// Pruebas de AppShell: cabecera, pestañas con RouterLink, submenú, botón de tema.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-01

import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import { shell } from '../composables/usePage.js';
import AppShell from './AppShell.vue';

const store = new Map();
vi.stubGlobal('localStorage', { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) });

const datos = (page, activa) => ({
  Page: page, SiteName: 'Momentum y Scores', Title: 'Titulo', Sub: 'sub', Footer: 'pie',
  Home: { Label: 'Home', Href: 'index.html', Active: false }, About: { Label: 'About', Href: 'about.html', Active: false },
  Groups: [{ Label: 'Grupo', Links: [{ Label: 'Top', Href: 'index.html', Active: activa === 0 }, { Label: 'ETFs', Href: 'etfq.html', Active: activa === 1 }] }],
});

async function montar() {
  const router = createRouter({ history: createMemoryHistory(), routes: [{ path: '/:x(.*)*', component: { template: '<i/>' } }] });
  await router.push('/index.html');
  const w = mount(AppShell, { global: { plugins: [router] }, slots: { default: '<p id="contenido">hola</p>' } });
  await flushPromises();
  return w;
}

describe('AppShell', () => {
  beforeEach(() => {
    store.clear();
    document.documentElement.dataset.theme = 'light';
  });

  it('pinta la cáscara del backend y el contenido', async () => {
    shell.value = datos('index', 0);
    const w = await montar();
    expect(w.find('h1').text()).toBe('Momentum y Scores');
    expect(w.find('h2.section').text()).toBe('Titulo');
    expect(w.find('footer').text()).toBe('pie');
    expect(w.find('#contenido').exists()).toBe(true);
    const enlaces = w.findAll('.subnav a');
    expect(enlaces[0].classes()).toContain('active');
    expect(enlaces[0].attributes('aria-current')).toBe('page');
    expect(enlaces[1].attributes('href')).toBe('/etfq.html');
    expect(w.find('a.tab').classes()).toContain('active');
  });

  it('un grupo de varias páginas es una sola pestaña, con submenú solo cuando está activo', async () => {
    shell.value = datos('index', 0);
    const w = await montar();
    expect(w.findAll('a.tab')).toHaveLength(1);
    expect(w.find('a.tab').text()).toBe('Grupo');
    expect(w.find('a.tab').attributes('href')).toBe('/index.html');
    shell.value = datos('about', null);
    await flushPromises();
    expect(w.find('.subnav').exists()).toBe(false);
  });

  it('el botón de tema alterna claro / oscuro y lo recuerda', async () => {
    shell.value = datos('index', 0);
    const w = await montar();
    const btn = w.find('#theme');
    expect(btn.text()).toContain('Oscuro');
    await btn.trigger('click');
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(store.get('theme')).toBe('dark');
    expect(btn.text()).toContain('Claro');
    await btn.trigger('click');
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(btn.text()).toContain('Oscuro');
  });
});
