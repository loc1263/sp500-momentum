// Evita que las columnas de una o varias tablas se corran al paginar, filtrar u ordenar: el ancho de cada una solo crece.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

const celdas = (t) => [...(t.tHead?.rows[0]?.cells ?? [])];

export class ColumnasEstables {
  // tablas() da las <table> del componente; al cambiar clave() se olvidan los anchos.
  constructor(host, tablas, clave = () => '') {
    Object.assign(this, { tablas, clave, anchos: new Map() });
    host.addController(this);
  }

  hostUpdated() {
    const lista = [...this.tablas()].filter(Boolean);
    const clave = this.clave();
    if (this.previa !== undefined && clave !== this.previa) {
      this.anchos.clear();
      for (const t of lista) for (const th of celdas(t)) th.style.minWidth = '';
    }
    this.previa = clave;
    for (const t of lista) this.ajustar(t);
  }

  ajustar(t) {
    const ths = celdas(t);
    const visto = this.anchos.get(t) ?? [];
    // Se mide con ancho automático para no fijar el reparto del espacio sobrante.
    t.style.width = 'auto';
    ths.forEach((th, i) => {
      const w = th.offsetWidth;
      if (w > (visto[i] ?? 0)) visto[i] = w;
    });
    t.style.width = '';
    ths.forEach((th, i) => {
      if (visto[i]) th.style.minWidth = `${visto[i]}px`;
    });
    this.anchos.set(t, visto);
  }
}
