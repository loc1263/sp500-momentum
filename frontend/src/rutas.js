// Vista de cada página: el componente se baja al abrirla por primera vez.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

// página → [tag del componente, carga del módulo que lo registra]
export const VISTAS = {
  index: ['vista-index', () => import('./views/IndexView.js')],
  about: ['vista-about', () => import('./views/AboutView.js')],
  etfq: ['vista-etfq', () => import('./views/EtfqView.js')],
  quant: ['vista-quant', () => import('./views/QuantView.js')],
  evaluador: ['vista-evaluador', () => import('./views/EvaluadorView.js')],
  visor: ['vista-visor', () => import('./views/VisorView.js')],
  empresa: ['vista-empresa', () => import('./views/EmpresaView.js')],
  desviacion: ['vista-desviacion', () => import('./views/DesviacionView.js')],
  sector: ['vista-sector', () => import('./views/SectorView.js')],
  panel: ['vista-panel', () => import('./views/PanelView.js')],
  'panel-screening': ['vista-panel-screening', () => import('./views/PanelScreeningView.js')],
  'panel-riesgo': ['vista-panel-riesgo', () => import('./views/PanelRiesgoView.js')],
  'panel-empresas': ['vista-panel-empresas', () => import('./views/PanelEmpresasView.js')],
  'panel-carteras': ['vista-panel-carteras', () => import('./views/PanelCarterasView.js')],
  'panel-ficha': ['vista-panel-ficha', () => import('./views/PanelFichaView.js')],
  'panel-cartera': ['vista-panel-cartera', () => import('./views/PanelCarteraView.js')],
};
const NO_ENCONTRADA = ['vista-no-encontrada', () => import('./views/NotFoundView.js')];

// La raíz abre la página de inicio, la primera del menú; index.html es la dirección de Momentum.
export const vistaDe = (path) => {
  const nombre = path === '/' ? 'evaluador' : path.match(/^\/([^/]+)\.html$/)?.[1];
  return Object.hasOwn(VISTAS, nombre ?? '') ? VISTAS[nombre] : NO_ENCONTRADA;
};

export async function cargarVista(path) {
  const [tag, cargar] = vistaDe(path);
  await cargar();
  return tag;
}
