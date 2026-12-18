<!-- Momentum residual (Home): una tabla por cartera, una debajo de la otra, cada una con qué entra y sale, peso por sector y seguimiento. -->
<!-- Autor: Luis Oyanader C + Claude -->
<!-- Fecha: 2026-12-01 -->
<script setup>
import DataTable from '../components/DataTable.vue';
import PageGate from '../components/PageGate.vue';
import { usePage } from '../composables/usePage.js';
import { filasACSV } from '../lib/csv.js';
import { descargarCSV } from '../lib/panel.js';

const { page, state } = usePage('index');
// Tarjetas en móvil: #, Ticker (título), Señal, Señal / riesgo, Peso y Precio a la vista; el resto al expandir.
const tarjetasPosiciones = ['p', 't', '', '', 'p', 'p', '', '', 'p', 'p'];
const etiquetasPosiciones = ['#', 'Ticker', 'Empresa', 'Sector', 'Señal residual', 'Señal / riesgo', 'Retorno 12-2', 'Vol. anual', 'Peso', 'Precio (US$)'];

// Los valores bajan sin formato (fracciones: 0.05 es 5 %).
const encabezadosCSV = ['#', 'Ticker', 'Empresa', 'Sector', 'Señal residual (fracción)', 'Señal / riesgo', 'Retorno 12-2 (fracción)', 'Vol. anual (fracción)', 'Peso (fracción)', 'Precio (US$)'];
const bajar = (c) => descargarCSV(`momentum_${c.PickCount}_acciones_${page.value.Body.AsOf}.csv`, filasACSV(encabezadosCSV, c.Picks));
</script>

<template>
  <PageGate :page="page" :state="state">
    <p class="range overview">
      <strong>Señal al cierre del</strong> {{ page.Body.AsOf }} ·
      <strong>Operación al cierre del</strong> {{ page.Body.Exec }} ·
      <strong>Acciones con señal</strong> {{ page.Body.WithSignal }} de {{ page.Body.Index }} en el índice ·
      <strong>Próxima señal</strong> {{ page.Body.Next }}
    </p>
    <p class="sub">
      Retorno de los meses t-{{ page.Body.Formation }} a t-{{ page.Body.Skip + 1 }} sobre los residuos de una regresión de {{ page.Body.Regression }} meses contra mercado, tamaño y valor.
      Se ordenan las acciones por <template v-if="page.Body.RiskAdjusted">señal en unidades de riesgo residual (residuo acumulado ÷ la desviación de los residuos)</template><template v-else>señal residual</template>
      y cada cartera toma las mejores. Peso proporcional al inverso de la volatilidad de {{ page.Body.VolDays }} ruedas.
    </p>

    <section v-for="c in page.Body.Carteras" :key="c.Key" :data-case="c.Key">
      <h2>Cartera de {{ c.PickCount }} acciones</h2>
      <p class="sub">
        Tope de {{ c.StockCap }} por acción y {{ c.SectorCap }} por sector, con a lo sumo {{ c.SectorQuota }} acciones por sector (si un sector se llena, entran las siguientes de otros sectores).
      </p>
      <p v-if="c.Cash" class="muted">Caja: {{ c.Cash }} (los topes no permiten invertir todo).</p>
      <p v-if="c.Changes" class="changes"><strong>Cambios vs. {{ c.Changes.Previous }}:</strong>
        <template v-if="c.Changes.None"> ninguno, la cartera se mantiene.</template>
        <template v-else> entran <span class="pos">{{ c.Changes.Entered }}</span> · salen <span class="neg">{{ c.Changes.Exited }}</span> · se mantienen {{ c.Changes.Kept }}</template></p>
      <p v-else-if="c.FirstRun" class="muted">Primera cartera guardada: todavía no hay una anterior para comparar.</p>
      <p class="actions"><button type="button" class="btn" :data-csv="c.Key" @click="bajar(c)">Descargar CSV</button></p>
      <DataTable :rows="c.Picks" :page-size="25" :tarjetas="tarjetasPosiciones" :etiquetas="etiquetasPosiciones">
        <template #head>
          <th>#</th><th>Ticker</th><th>Empresa</th><th>Sector</th><th class="r">Señal residual</th><th class="r">Señal / riesgo</th><th class="r">Retorno 12-2</th><th class="r">Vol. anual</th><th class="r">Peso</th><th class="r">Precio (US$)</th>
        </template>
      </DataTable>

      <h3>Peso por sector ({{ c.PickCount }} acciones)</h3>
      <DataTable :rows="c.Sectors">
        <template #head>
          <th>Sector</th><th class="r">Acciones</th><th class="r">Peso</th>
        </template>
      </DataTable>

      <template v-if="c.Tracking?.length > 0">
        <h3>Seguimiento de carteras anteriores ({{ c.PickCount }} acciones)</h3>
        <p class="sub">Cómo le fue a cada cartera guardada, comprada al cierre siguiente a su señal y mantenida hasta la señal siguiente, contra el SPY. No incluye costos.</p>
        <DataTable :rows="c.Tracking">
          <template #head>
            <th>Señal</th><th>Compra</th><th>Hasta</th><th class="r">Días</th><th>Estado</th><th class="r">Acciones</th><th class="r">Cartera</th><th class="r">SPY</th><th class="r">Diferencia</th>
          </template>
        </DataTable>
      </template>
    </section>
  </PageGate>
</template>
