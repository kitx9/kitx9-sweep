<script setup lang="ts">
import { X } from 'lucide-vue-next';
import { onMounted, onUnmounted } from 'vue';
import type { RunDetail } from '../../api/runs';
import { formatPath, formatTime } from '../../format';
import { formatBytes, t } from '../../i18n';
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
  <div class="fixed inset-0 z-40 flex justify-end bg-scrim" @click.self="emit('close')">
    <aside
      role="complementary"
      class="flex h-full w-[28rem] max-w-full flex-col border-l border-line bg-surface shadow-lg"
      :aria-label="t('runs.detail.title')"
    >
      <div class="flex items-center justify-between border-b border-line px-5 py-4">
        <h2 class="text-base font-semibold text-text">{{ t('runs.detail.title') }}</h2>
        <Button variant="ghost" size="sm" :aria-label="t('runs.detail.close')" @click="emit('close')">
          <X class="h-4 w-4" aria-hidden="true" />
          <span class="sr-only">{{ t('runs.detail.close') }}</span>
        </Button>
      </div>

      <div v-if="loading" class="px-5 py-8 text-sm text-muted">{{ t('runs.detail.loading') }}</div>
      <div
        v-else-if="error"
        role="alert"
        class="m-5 rounded-control border border-danger-line bg-danger-soft p-3 text-sm text-danger"
      >
        {{ error }}
      </div>

      <div v-else-if="detail" class="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-5 py-5 text-body">
        <div class="flex items-start justify-between gap-3">
          <div class="min-w-0">
            <div class="text-xs text-muted">{{ t('runs.detail.id') }}</div>
            <div class="mt-0.5 break-all font-mono text-xs text-text">{{ detail.id }}</div>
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

        <dl class="grid grid-cols-2 gap-3 rounded-control bg-surface-2 p-3 text-xs tabular-nums">
          <div>
            <dt class="text-muted">{{ t('runs.detail.pendingTrash') }}</dt>
            <dd class="mt-0.5 text-sm font-medium text-pending">{{ formatBytes(detail.pending_trash) }}</dd>
          </div>
          <div>
            <dt class="text-muted">{{ t('runs.detail.freed') }}</dt>
            <dd class="mt-0.5 text-sm font-medium text-text">{{ formatBytes(detail.freed) }}</dd>
          </div>
          <div>
            <dt class="text-muted">{{ t('runs.detail.status') }}</dt>
            <dd class="mt-1"><RunStatusBadge :status="detail.status" /></dd>
          </div>
          <div>
            <dt class="text-muted">{{ t('runs.detail.approvedBy') }}</dt>
            <dd class="mt-0.5 font-mono text-text">{{
                detail.approved_by === 'policy'
                  ? t('runs.approvedByPolicy')
                  : (detail.approved_by ?? t('runs.approvedUnknown'))
              }}</dd>
          </div>
        </dl>

        <div class="space-y-1.5 text-xs tabular-nums">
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
            <div class="mt-0.5 break-all font-mono text-[11px] text-text">{{ detail.plan_hash }}</div>
          </div>
        </div>

        <div>
          <div class="text-xs font-medium text-muted">
            {{ t('runs.detail.entriesTitle') }} ({{ detail.entries.length }})
          </div>
          <div v-if="detail.entries.length === 0" class="mt-2 rounded-control bg-surface-2 px-3 py-2 text-xs text-muted">
            {{ t('runs.detail.noEntries') }}
          </div>
          <ul v-else class="mt-2 divide-y divide-line rounded-control border border-line">
            <li v-for="entry in detail.entries" :key="`${entry.item_id}-${entry.path}`" class="p-3 text-xs">
              <div class="break-all font-mono text-text">{{ formatPath(entry.path) }}</div>
              <div class="mt-1.5"><EntryStateBadge :entry="entry" /></div>
            </li>
          </ul>
        </div>
      </div>
    </aside>
  </div>
</template>
