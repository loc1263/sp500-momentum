// Detalle elegido en el hash de la dirección (empresa.html#AAPL, panel-cartera.html#warren-buffett): baja su archivo cada vez que el hash
// cambia y descarta la respuesta si cambió mientras bajaba.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { fetchJSON } from '../lib/fetch-json.js';
import { router } from '../lib/router.js';

export class Detalle {
  datos = null;
  adicionales = [];
  cargado = false;

  // claveDe(hash) da la clave; rutaDe(clave), la ruta del JSON; extra son otros archivos que se piden junto con él; alCargar() corre al
  // llegar los datos, antes de repintar.
  constructor(host, { claveDe, rutaDe, extra = [], alCargar }) {
    this.host = host;
    this.opciones = { claveDe, rutaDe, extra, alCargar };
    host.addController(this);
  }

  hostConnected() {
    let hash = router.ruta.value.hash;
    this.quitar = router.ruta.suscribir((r) => {
      if (r.hash === hash) return;
      hash = r.hash;
      this.cargar();
    });
    this.cargar();
  }

  hostDisconnected() {
    this.quitar();
    this.pedido = null;
  }

  async cargar() {
    const { claveDe, rutaDe, extra, alCargar } = this.opciones;
    const pedido = (this.pedido = {});
    const clave = claveDe(router.ruta.value.hash);
    this.cargado = false;
    this.host.requestUpdate();
    const [d, ...otros] = clave ? await Promise.all([fetchJSON(rutaDe(clave)), ...extra.map((r) => fetchJSON(r))]) : [null];
    if (pedido !== this.pedido) return;
    this.datos = d;
    this.adicionales = otros;
    this.cargado = true;
    alCargar?.();
    this.host.requestUpdate();
  }
}
