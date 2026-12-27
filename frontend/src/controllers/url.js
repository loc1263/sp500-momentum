// Estado de la vista en la dirección (?clave=valor): se puede compartir y recargar. Se usa replace, así «atrás» vuelve a la página anterior.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

import { router } from '../lib/router.js';

// cambios: { clave: valor | null }; null quita el parámetro. Conserva el hash y los demás parámetros.
export function fijarQuery(cambios) {
  const { query: actual, hash } = router.ruta.value;
  const query = { ...actual };
  let hay = false;
  for (const [k, v] of Object.entries(cambios)) {
    if (v === null || v === undefined) {
      if (k in query) {
        delete query[k];
        hay = true;
      }
    } else if (query[k] !== v) {
      query[k] = v;
      hay = true;
    }
  }
  if (hay) router.replace({ query, hash });
}

// Valor de texto atado a un parámetro; con el valor por defecto el parámetro no aparece. Asignar .value repinta el componente.
export class ParamUrl {
  #valor;

  constructor(host, clave, defecto = '') {
    Object.assign(this, { host, clave, defecto });
    this.#valor = router.ruta.value.query[clave] ?? defecto;
  }

  get value() {
    return this.#valor;
  }

  set value(v) {
    if (v === this.#valor) return;
    this.#valor = v;
    fijarQuery({ [this.clave]: v === this.defecto ? null : v });
    this.host.requestUpdate();
  }
}
