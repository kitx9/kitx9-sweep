<script setup lang="ts">
import { RotateCcw, X } from 'lucide-vue-next';
import { computed, ref } from 'vue';
import { formatApiError } from '../../api/errors';
import { undoRun } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { formatSize } from '../../format';
import { t, tp } from '../../i18n';
import Button from '../ui/Button.vue';

// Shown on any page but Cleaned while the last clean is still in the Trash,
// so the user can undo it after moving on.
const flow = useCleanFlow();
const undoing = ref(false);
const failure = ref<string | null>(null);

const result = computed(() => flow.state.result);
const report = computed(() => flow.state.undoReport);

async function onUndo(): Promise<void> {
  const r = result.value;
  if (!r || undoing.value) return;
  undoing.value = true;
  failure.value = null;
  try {
    flow.setUndoReport(await undoRun(r.run_id));
  } catch (err) {
    failure.value = formatApiError(err, t('error.unknown'));
  } finally {
    undoing.value = false;
  }
}
</script>

<template>
  <div
    v-if="result && flow.state.undoBanner"
    class="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line bg-surface-2 px-page py-2 text-body"
    role="status"
    aria-live="polite"
    data-part="undo-banner"
  >
    <template v-if="report">
      <p class="m-0 min-w-0 flex-1 text-text" data-part="undo-banner-restored">
        {{
          report.restored_count > 0
            ? tp('cleaned.undoResult.restored', report.restored_count)
            : t('cleaned.undoResult.nothing')
        }}
      </p>
    </template>
    <template v-else>
      <p class="m-0 min-w-0 flex-1 text-text" data-part="undo-banner-text">
        {{ t('cleaned.banner.text', { size: formatSize(result.moved_bytes) }) }}
        <span class="text-muted">{{ t('cleaned.banner.hint') }}</span>
      </p>
      <Button variant="secondary" size="sm" :loading="undoing" :disabled="undoing" data-action="banner-undo" @click="onUndo">
        <RotateCcw v-if="!undoing" class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
        {{ undoing ? t('cleaned.actions.undoing') : t('cleaned.actions.undo') }}
      </Button>
    </template>
    <p v-if="failure" role="alert" class="m-0 basis-full text-caption text-danger" data-part="undo-banner-error">
      {{ failure }}
    </p>
    <button
      type="button"
      class="rounded-control p-1 text-muted hover:bg-surface-3"
      :aria-label="t('cleaned.banner.dismiss')"
      data-action="banner-dismiss"
      @click="flow.closeUndoBanner()"
    >
      <X class="size-4" :stroke-width="1.75" aria-hidden="true" />
    </button>
  </div>
</template>
