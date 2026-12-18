<!-- Acerca de: qué es la aplicación, qué muestra cada sección, conceptos, datos y límites. -->
<!-- Autor: Luis Oyanader C + Claude -->
<!-- Fecha: 2026-12-01 -->
<script setup>
import PageGate from '../components/PageGate.vue';
import { usePage } from '../composables/usePage.js';

const { page, state } = usePage('about');
</script>

<template>
  <PageGate :page="page" :state="state">
    <div class="about">
      <h2>Qué es esta aplicación</h2>
      <p>Calcula una cartera de <strong>momentum residual</strong> sobre el S&amp;P 500: cada mes se eligen las acciones que más subieron entre 12 y 2 meses atrás una vez descontado lo que explican el mercado, el tamaño y el valor, ponderadas por el inverso de su volatilidad. Muestra la cartera de hoy, no una simulación del pasado.</p>
      <p class="muted">Herramienta de análisis personal y educativa. <strong>No es una recomendación de inversión.</strong></p>

      <h2>Qué muestra cada sección</h2>
      <div class="cards"><div v-for="(i, k) in page.Body.Sections" :key="k" class="item"><strong>{{ i.Name }}</strong><p>{{ i.Text }}</p></div></div>

      <h2>Conceptos clave</h2>
      <div class="cards"><div v-for="(i, k) in page.Body.Concepts" :key="k" class="item"><strong>{{ i.Name }}</strong><p>{{ i.Text }}</p></div></div>

      <h2>Datos</h2>
      <dl><template v-for="(i, k) in page.Body.Sources" :key="k"><dt>{{ i.Name }}</dt><dd>{{ i.Text }}</dd></template></dl>

      <details open>
        <summary>Límites a tener presentes</summary>
        <ul><li v-for="(l, k) in page.Body.Limits" :key="k">{{ l }}</li></ul>
      </details>
    </div>
  </PageGate>
</template>
