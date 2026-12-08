<script setup lang="ts">
import type { RunSummary } from '../../api/runs';
import { formatTime } from '../../format';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import RunStatusBadge from './RunStatusBadge.vue';

defineProps<{ runs: RunSummary[]; activeId: string | null }>();

const emit = defineEmits<{ details: [run: RunSummary]; undo: [run: RunSummary] }>();
</script>

<template>
  <div class="overflow-x-auto rounded-card border border-line bg-surface">
    <table class="w-full border-collapse text-left text-body tabular-nums">
      <thead class="border-b border-line text-caption font-medium text-muted">
        <tr>
          <th class="px-4 py-2">{{ t('runs.columns.date') }}</th>
          <th class="px-3 py-2 text-right">{{ t('runs.columns.items') }}</th>
          <th class="px-3 py-2 text-right">{{ t('runs.columns.pendingTrash') }}</th>
          <th class="px-3 py-2 text-right">{{ t('runs.columns.freed') }}</th>
          <th class="px-3 py-2">{{ t('runs.columns.status') }}</th>
          <th class="px-4 py-2 text-right">{{ t('runs.columns.actions') }}</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-line">
        <tr
          v-for="run in runs"
          :key="run.id"
          class="transition-colors duration-150 ease-native"
          :class="activeId === run.id ? 'bg-accent-soft' : 'hover:bg-surface-2'"
          :aria-selected="activeId === run.id ? 'true' : undefined"
          @click="emit('details', run)"
        >
          <td class="px-4 py-2.5">
            <div data-testid="run-date-cell">{{ formatTime(run.started_at) }}</div>
            <div class="mt-0.5 font-mono text-caption text-muted">{{ run.id }}</div>
          </td>
          <td class="whitespace-nowrap px-3 py-2.5 text-right">{{ run.items }}</td>
          <td
            class="whitespace-nowrap px-3 py-2.5 text-right"
            :class="run.pending_trash > 0 ? 'text-pending' : 'text-muted'"
          >
            {{ formatSize(run.pending_trash) }}
          </td>
          <td class="whitespace-nowrap px-3 py-2.5 text-right">{{ formatSize(run.freed) }}</td>
          <td class="whitespace-nowrap px-3 py-2.5">
            <span class="inline-flex items-center gap-1.5">
              <RunStatusBadge :status="run.status" />
              <Badge v-if="run.approved_by === 'policy'" tone="accent" :title="t('runs.autoBadgeTitle')" data-testid="auto-badge">{{
                t('runs.autoBadge')
              }}</Badge>
            </span>
          </td>
          <td class="whitespace-nowrap px-4 py-2.5 text-right" @click.stop>
            <div class="inline-flex items-center gap-2">
              <Button
                variant="secondary"
                size="sm"
                :disabled="run.undone"
                :title="run.undone ? t('runs.undoneDisabledTitle') : undefined"
                @click="emit('undo', run)"
              >
                {{ t('runs.undoButton') }}
              </Button>
              <Button variant="ghost" size="sm" @click="emit('details', run)">
                {{ t('runs.detailsButton') }}
              </Button>
            </div>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
