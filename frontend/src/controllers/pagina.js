// Datos de página: baja data/<página>.json (lo escribe topwx site) y deja la cáscara (título, pestañas, pie) en un estado compartido
// que lee AppShell. Estados: loading, error, missing (Body es el mensaje con el comando a correr) y ready.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { crearEstado } from '../lib/estado.js';
import { fetchJSON } from '../lib/fetch-json.js';
import { fijarMeta } from '../lib/meta.js';

// La cáscara de la página que se ve; se conserva mientras baja la siguiente para que el encabezado no parpadee.
export const shell = crearEstado(null);

export class Pagina {
  page = null;
  state = 'loading';

  constructor(host, nombre) {
    this.host = host;
    this.nombre = nombre;
    host.addController(this);
  }

  hostConnected() {
    this.vivo = true;
    this.cargar();
  }

  hostDisconnected() {
    this.vivo = false;
  }

  cargar = async () => {
    this.state = 'loading';
    this.host.requestUpdate();
    const d = await fetchJSON(`data/${this.nombre}.json`);
    if (!this.vivo) return;
    if (d) {
      this.page = d;
      fijarMeta({ titulo: d.DocTitle, descripcion: d.Sub });
    }
    this.state = !d ? 'error' : d.Page === 'missing' ? 'missing' : 'ready';
    shell.value = d;
    this.host.requestUpdate();
  };
}
