<script setup lang="ts">
// Results: the List lives in ResultsView; the page passes in the Map.
import ResultsMap from '../components/results/ResultsMap.vue';
import ResultsView from '../components/results/ResultsView.vue';
</script>

<template>
  <ResultsView>
    <template #map>
      <ResultsMap />
    </template>
  </ResultsView>
</template>
