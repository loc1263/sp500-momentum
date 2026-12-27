// Pruebas de GrafoView: carga el JSON, entrega al dibujo (simulado) los filtros del panel, muestra el detalle con su evidencia y limpia al salir.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-04

import { beforeEach, describe, esperar, expect, fn, it, montar as montarTag, poner, simularJSON, texto } from '../pruebas.js';
import { GrafoView } from './GrafoView.js';

const grafo = { actualizar: fn(), destruir: fn() };
let crearGrafo;

const DATOS = {
  nodos: [{ id: 'A', s: 'chips', tk: 'A', n: 'A Corp', us: true }, { id: 'B', s: 'nube', tk: 'B', n: 'B Corp', us: true }],
  enlaces: [], umbral: 5, umbralizadas: [], cuello: { dependientes: 3, sin_alternativa: 2, fraccion: 0.5 },
  fuentes: [{ id: 'k', txt: '10-K', activa: true, color: '#111' }, { id: 'm', txt: 'Memoria', activa: false, color: '#222' }],
};

const detalle = (extra = {}) => ({
  nombre: 'A Corp', tk: 'A', us: true, sector: 'chips', proveedores: [], clientes: ['B'], invierte: [], recibe: [], rivales: [], acuerdos: [], cuello: null, evidencias: [], ...extra,
});

async function montar(datos = DATOS) {
  simularJSON((url) => (url === 'grafo/grafo.json' ? datos : null));
  return montarTag('vista-grafo');
}

const q = (w, sel) => w.querySelector(sel);
const qq = (w, sel) => [...w.querySelectorAll(sel)];

beforeEach(() => {
  // Primero se desmonta lo de la prueba anterior para que su limpieza no cuente en esta.
  document.body.replaceChildren();
  crearGrafo = GrafoView.crearGrafo = fn(() => grafo);
  grafo.actualizar.mockClear();
  grafo.destruir.mockClear();
});

describe('GrafoView', () => {
  it('avisa si no baja el JSON y no crea el grafo', async () => {
    const w = await montar(null);
    expect(texto(q(w, '#grafo-estado'))).toContain('No se pudo cargar grafo/grafo.json');
    expect(crearGrafo).not.toHaveBeenCalled();
  });

  it('crea el grafo y arma el panel con tipos, fuentes activas, sectores y la nota del cuello', async () => {
    const w = await montar();
    expect(crearGrafo).toHaveBeenCalledWith(q(w, '#grafo-c'), DATOS, expect.any(Object));
    expect(texto(q(w, '#grafo-estado'))).toBe('');
    expect(qq(w, '#grafo-tipos input')).toHaveLength(4);
    expect(qq(w, '#grafo-fuentes input').map((i) => i.checked)).toEqual([true, false]);
    expect(qq(w, '#grafo-sectores input')).toHaveLength(2);
    expect(texto(q(w, '#grafo-cuellonota'))).toContain('al menos 3 clientes');
    expect(texto(q(w, '#grafo-umbralv'))).toBe('5');
  });

  it('cada cambio del panel llega al dibujo con los valores completos', async () => {
    const w = await montar();
    await poner(q(w, 'input[value=burbujas]'), true);
    expect(grafo.actualizar).toHaveBeenLastCalledWith({
      vista: 'burbujas', tipos: ['suministra', 'invierte', 'acuerdo', 'compite'], fuentes: ['k'], sectores: ['chips', 'nube'], umbral: 5, marcar: true,
    });
    await poner(q(w, '#grafo-marcar'), false);
    await poner(q(w, '#grafo-umbral'), '9');
    expect(grafo.actualizar).toHaveBeenLastCalledWith(expect.objectContaining({ umbral: 9, marcar: false }));
    await poner(qq(w, '#grafo-fuentes input')[1], true);
    expect(grafo.actualizar).toHaveBeenLastCalledWith(expect.objectContaining({ fuentes: ['k', 'm'] }));
  });

  it('el detalle muestra relaciones, cuello y evidencia con enlace seguro', async () => {
    const w = await montar();
    expect(texto(q(w, '#grafo-detalle'))).toContain('Pasa el cursor');
    const onDetalle = crearGrafo.mock.calls[0][2].onDetalle;
    const frase = 'x'.repeat(300);
    onDetalle(detalle({
      us: false, cuello: { dep: 3, sinAlt: 2 },
      evidencias: [
        { de: 'A', a: 'B', flecha: true, tipo: 'suministra', fuente: '10-K', confianza: 8, doc: { url: 'https://sec.gov/x', doc: 'Acme', form: '10-K', fecha: '2026', frase } },
        { de: 'A', a: 'C', flecha: false, tipo: 'acuerdo', fuente: 'Memoria', confianza: null, doc: null },
      ],
    }));
    await esperar();
    const d = q(w, '#grafo-detalle');
    expect(d.textContent).toContain('A Corp (A) · no cotiza en EE. UU.');
    expect(d.textContent).toContain('Clientes: B');
    expect(d.textContent).toContain('Proveedores: —');
    expect(d.textContent).toContain('Cuello de botella: 3 clientes visibles, 2 sin proveedor');
    expect(d.textContent).toContain('A → B (suministra, 10-K, confianza 8)');
    expect(d.textContent).toContain('A – C (acuerdo, Memoria)');
    expect(d.textContent).toContain('sin documento de respaldo');
    expect(d.textContent).toContain(`“${'x'.repeat(260)}…”`);
    expect(d.querySelector('a').getAttribute('href')).toBe('https://sec.gov/x');

    onDetalle(null);
    await esperar();
    expect(texto(q(w, '#grafo-detalle'))).toContain('Pasa el cursor');
  });

  it('al desmontar cancela el dibujo', async () => {
    const w = await montar();
    w.remove();
    expect(grafo.destruir).toHaveBeenCalledTimes(1);
  });

  it('si se desmonta antes de que baje el JSON no crea el grafo', async () => {
    let entregar;
    simularJSON((url) => (url === 'grafo/grafo.json' ? new Promise((r) => (entregar = () => r(DATOS))) : null));
    const w = await montarTag('vista-grafo');
    w.remove();
    entregar();
    await esperar();
    expect(crearGrafo).not.toHaveBeenCalled();
  });
});
