// Estado compartido mínimo: un valor observable y el controlador que vuelve a pintar un componente Lit cuando cambia.
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-27

export function crearEstado(inicial) {
  let actual = inicial;
  const oyentes = new Set();
  return {
    get value() {
      return actual;
    },
    set value(v) {
      if (Object.is(v, actual)) return;
      actual = v;
      for (const f of [...oyentes]) f(v);
    },
    // Devuelve la función que cancela la suscripción.
    suscribir(f) {
      oyentes.add(f);
      return () => oyentes.delete(f);
    },
  };
}

export class Observa {
  constructor(host, ...estados) {
    this.host = host;
    this.estados = estados;
    host.addController(this);
  }

  hostConnected() {
    this.quitar = this.estados.map((e) => e.suscribir(() => this.host.requestUpdate()));
    this.host.requestUpdate();
  }

  hostDisconnected() {
    for (const f of this.quitar) f();
  }
}
