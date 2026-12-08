<script setup lang="ts">
import { X } from 'lucide-vue-next';
import { onMounted, onUnmounted } from 'vue';
import type { RunDetail } from '../../api/runs';
import { formatPath, formatTime } from '../../format';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import Button from '../ui/Button.vue';
import EntryStateBadge from './EntryStateBadge.vue';
import RunStatusBadge from './RunStatusBadge.vue';

defineProps<{ loading: boolean; error: string | null; detail: RunDetail | null }>();

const emit = defineEmits<{ close: []; undo: [detail: RunDetail] }>();

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    emit('close');
  }
}
onMounted(() => window.addEventListener('keydown', onKey));
onUnmounted(() => window.removeEventListener('keydown', onKey));
</script>

<template>
  <!-- The inspector: a pane beside the runs list, not over it. -->
  <aside
    role="complementary"
    class="flex h-full w-inspector shrink-0 flex-col border-l border-line bg-surface"
    :aria-label="t('runs.detail.title')"
    data-part="inspector"
  >
    <div class="flex h-11 shrink-0 items-center justify-between border-b border-line pr-2 pl-4">
      <h2 class="text-body font-semibold text-text">{{ t('runs.detail.title') }}</h2>
      <Button variant="ghost" size="sm" :aria-label="t('runs.detail.close')" @click="emit('close')">
        <X class="size-4" :stroke-width="1.75" aria-hidden="true" />
        <span class="sr-only">{{ t('runs.detail.close') }}</span>
      </Button>
    </div>

    <div v-if="loading" class="px-4 py-8 text-body text-muted">{{ t('runs.detail.loading') }}</div>
    <div
      v-else-if="error"
      role="alert"
      class="m-4 rounded-control border border-danger-line bg-danger-soft p-3 text-body text-danger"
    >
      {{ error }}
    </div>

    <div v-else-if="detail" class="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto p-4 text-body">
      <div class="flex items-start justify-between gap-3">
        <div class="min-w-0">
          <div class="text-caption text-muted">{{ t('runs.detail.id') }}</div>
          <div class="mt-0.5 break-all font-mono text-caption text-text select-text">{{ detail.id }}</div>
        </div>
        <Button
          variant="secondary"
          size="sm"
          :disabled="detail.undone"
          :title="detail.undone ? t('runs.undoneDisabledTitle') : undefined"
          @click="emit('undo', detail)"
        >
          {{ t('runs.undoButton') }}
        </Button>
      </div>

      <dl class="grid grid-cols-2 gap-3 rounded-control bg-surface-2 p-3 text-caption tabular-nums">
        <div>
          <dt class="text-muted">{{ t('runs.detail.pendingTrash') }}</dt>
          <dd class="mt-0.5 text-body font-medium text-pending">{{ formatSize(detail.pending_trash) }}</dd>
        </div>
        <div>
          <dt class="text-muted">{{ t('runs.detail.freed') }}</dt>
          <dd class="mt-0.5 text-body font-medium text-text">{{ formatSize(detail.freed) }}</dd>
        </div>
        <div>
          <dt class="text-muted">{{ t('runs.detail.status') }}</dt>
          <dd class="mt-1"><RunStatusBadge :status="detail.status" /></dd>
        </div>
        <div>
          <dt class="text-muted">{{ t('runs.detail.approvedBy') }}</dt>
          <dd class="mt-0.5 font-mono text-text">
            {{
              detail.approved_by === 'policy'
                ? t('runs.approvedByPolicy')
                : (detail.approved_by ?? t('runs.approvedUnknown'))
            }}
          </dd>
        </div>
      </dl>

      <div class="space-y-1.5 text-caption tabular-nums">
        <div>
          <span class="text-muted">{{ t('runs.detail.startedAt') }}: </span>
          <span class="text-text">{{ formatTime(detail.started_at) }}</span>
        </div>
        <div v-if="detail.finished_at">
          <span class="text-muted">{{ t('runs.detail.finishedAt') }}: </span>
          <span class="text-text">{{ formatTime(detail.finished_at) }}</span>
        </div>
        <div>
          <div class="text-muted">{{ t('runs.detail.planHash') }}</div>
          <div class="mt-0.5 break-all font-mono text-caption text-text select-text">{{ detail.plan_hash }}</div>
        </div>
      </div>

      <div>
        <div class="text-caption font-medium text-muted">
          {{ t('runs.detail.entriesTitle') }} ({{ detail.entries.length }})
        </div>
        <div v-if="detail.entries.length === 0" class="mt-2 rounded-control bg-surface-2 px-3 py-2 text-caption text-muted">
          {{ t('runs.detail.noEntries') }}
        </div>
        <ul v-else class="mt-2 divide-y divide-line rounded-control border border-line">
          <li v-for="entry in detail.entries" :key="`${entry.item_id}-${entry.path}`" class="p-3 text-caption">
            <div class="break-all font-mono text-text select-text">{{ formatPath(entry.path) }}</div>
            <div class="mt-1.5"><EntryStateBadge :entry="entry" /></div>
          </li>
        </ul>
      </div>
    </div>
  </aside>
</template>
