<script setup lang="ts">
import { computed } from 'vue';
import type { RunSummary } from '../../api/runs';
import { t, tp } from '../../i18n';
import { formatSize } from '../../format';
import StatTile from '../ui/StatTile.vue';

const props = defineProps<{ runs: RunSummary[] }>();

// Both numbers are sums and counts of what the engine reported per run.
const pending = computed(() => props.runs.reduce((sum, run) => sum + run.pending_trash, 0));
const undoable = computed(
  () => props.runs.filter((run) => !run.undone && run.pending_trash > 0).length,
);
</script>

<template>
  <div class="grid gap-4 sm:grid-cols-2" data-testid="runs-summary">
    <StatTile
      :label="t('runs.summary.pending')"
      :value="formatSize(pending)"
      :hint="t('runs.summary.pendingHint')"
      tone="pending"
    />
    <StatTile
      :label="t('runs.summary.undoable')"
      :value="String(undoable)"
      :hint="tp('runs.summary.undoableHint', runs.length, { total: runs.length })"
    />
  </div>
</template>
