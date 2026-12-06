<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { formatApiError } from '../api/errors';
import type { Doctor } from '../api/system';
import CheckCard from '../components/doctor/CheckCard.vue';
import CopyField from '../components/doctor/CopyField.vue';
import StateBlock from '../components/StateBlock.vue';
import Button from '../components/ui/Button.vue';
import Card from '../components/ui/Card.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { useHealth } from '../composables/useHealth';
import { t } from '../i18n';

const { loadDoctor } = useHealth();

const doctor = ref<Doctor | null>(null);
const loading = ref(false);
const error = ref<string | null>(null);

const attention = computed(
  () => doctor.value?.checks.filter((check) => check.status !== 'ok').length ?? 0,
);

async function load() {
  loading.value = true;
  error.value = null;
  try {
    doctor.value = await loadDoctor();
  } catch (err) {
    error.value = formatApiError(err, t('error.unknown'));
  } finally {
    loading.value = false;
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page">
    <PageHeader :title="t('doctor.title')" :subtitle="t('doctor.subtitle')">
      <template #actions>
        <Button variant="secondary" :disabled="loading" @click="load">
          {{ loading ? t('doctor.refreshing') : t('doctor.refresh') }}
        </Button>
      </template>
    </PageHeader>

    <StateBlock v-if="loading && !doctor" kind="loading" :message="t('doctor.loading')" />
    <StateBlock
      v-else-if="error && !doctor"
      kind="error"
      :title="t('doctor.errorTitle')"
      :message="error"
      :retry-label="t('doctor.retry')"
      @retry="load"
    />
    <template v-else-if="doctor">
      <p
        class="text-sm tabular-nums"
        :class="attention === 0 ? 'text-ok' : 'text-pending'"
        data-testid="doctor-summary"
      >
        {{ attention === 0 ? t('doctor.summary.allOk') : t('doctor.summary.attention', { count: attention }) }}
      </p>

      <div class="grid gap-3">
        <CheckCard v-for="check in doctor.checks" :key="check.code" :check="check" />
      </div>

      <Card :title="t('doctor.environment.title')">
        <dl class="grid gap-x-6 gap-y-3 text-sm tabular-nums sm:grid-cols-2" data-testid="doctor-env">
          <div>
            <dt class="text-xs text-muted">{{ t('doctor.environment.version') }}</dt>
            <dd class="mt-0.5 text-text">{{ doctor.version }}</dd>
          </div>
          <div>
            <dt class="text-xs text-muted">{{ t('doctor.environment.os') }}</dt>
            <dd class="mt-0.5 text-text">{{ t(`doctor.os.${doctor.os}`) }}</dd>
          </div>
          <div>
            <dt class="text-xs text-muted">{{ t('doctor.environment.lang') }}</dt>
            <dd class="mt-0.5 text-text">{{ doctor.lang }}</dd>
          </div>
          <div>
            <dt class="text-xs text-muted">{{ t('doctor.environment.langSource') }}</dt>
            <dd class="mt-0.5 text-text">{{ t(`doctor.langSource.${doctor.lang_source}`) }}</dd>
          </div>
        </dl>
        <div class="mt-3 divide-y divide-line border-t border-line">
          <CopyField :label="t('doctor.environment.stateDir')" :value="doctor.state_dir" />
          <CopyField :label="t('doctor.environment.configDir')" :value="doctor.config_dir" />
        </div>
      </Card>
    </template>
  </div>
</template>
