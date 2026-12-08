<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import { cleanSelected, type CleanResult, type ConsumerItem } from '../../api/consumer';
import { formatApiError } from '../../api/errors';
import { isCheckFirst, useCleanFlow } from '../../composables/useCleanFlow';
import { t, tp } from '../../i18n';
import { formatDecimalBytes } from '../cleaned/format';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';
import { itemTitle } from './format';

/** The items the user ticked. The sheet cleans exactly these. */
const props = defineProps<{ items: ConsumerItem[] }>();
const emit = defineEmits<{ cancel: []; done: [] }>();

const { setPhase, setResult } = useCleanFlow();
const router = useRouter();

/** Risky items: the user has to confirm they looked at them. */
const checkFirst = computed(() => props.items.filter(isCheckFirst));
const bytes = computed(() => props.items.reduce((sum, item) => sum + item.bytes_reclaimable, 0));
const title = computed(() => tp('results.confirm.title', props.items.length, { size: formatDecimalBytes(bytes.value) }));

const checked = ref(false);
const submitting = ref(false);
const error = ref<string | null>(null);
const canConfirm = computed(() => !submitting.value && (checkFirst.value.length === 0 || checked.value));

async function confirm(): Promise<void> {
  if (!canConfirm.value) {
    return;
  }
  submitting.value = true;
  error.value = null;
  setPhase('cleaning');
  let result: CleanResult;
  try {
    result = await cleanSelected(
      props.items.map((item) => item.id),
      checked.value,
    );
  } catch (err) {
    // The user is still on the results, so they can change the selection and try again.
    error.value = formatApiError(err, t('results.confirm.failed'));
    setPhase('results');
    submitting.value = false;
    return;
  }
  submitting.value = false;
  setResult(result);
  setPhase('cleaned');
  emit('done');
  await router.push('/cleaned');
}
</script>

<template>
  <Sheet :title="title" :dismissible="!submitting" @close="emit('cancel')">
    <p>{{ t('results.confirm.body') }}</p>
    <div v-if="checkFirst.length > 0" class="mt-3 space-y-2" data-testid="check-first">
      <p class="text-body font-medium text-text">{{ t('results.confirm.checkFirstTitle') }}</p>
      <p class="text-caption text-muted">{{ t('results.confirm.checkFirstBody') }}</p>
      <ul class="list-none rounded-control bg-surface-2 px-3 py-2">
        <li v-for="item in checkFirst" :key="item.id" class="flex justify-between gap-3">
          <span class="min-w-0 truncate">{{ itemTitle(item) }}</span>
          <span class="shrink-0 text-muted">~{{ formatDecimalBytes(item.bytes_reclaimable) }}</span>
        </li>
      </ul>
      <label class="flex items-start gap-2">
        <input v-model="checked" type="checkbox" class="mt-0.5" :disabled="submitting" />
        <span>{{ t('results.confirm.checked') }}</span>
      </label>
    </div>
    <p
      v-if="error"
      role="alert"
      class="mt-3 rounded-control bg-danger-soft px-3 py-2 text-danger"
      data-testid="confirm-error"
    >
      {{ error }}
    </p>
    <template #actions>
      <Button variant="secondary" :disabled="submitting" @click="emit('cancel')">
        {{ t('results.confirm.cancel') }}
      </Button>
      <Button variant="primary" :disabled="!canConfirm" :loading="submitting" @click="confirm">
        {{ submitting ? t('results.confirm.cleaning') : t('results.confirm.clean') }}
      </Button>
    </template>
  </Sheet>
</template>
