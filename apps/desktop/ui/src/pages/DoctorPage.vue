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
import { t, tp } from '../i18n';

const { loadDoctor } = useHealth();

const doctor = ref<Doctor | null>(null);
const loading = ref(false);
const error = ref<string | null>(null);

const attention = computed(
  () => doctor.value?.checks.filter((check) => check.status !== 'ok').length ?? 0,
);

const envRows = computed(() => {
  const d = doctor.value;
  if (!d) {
    return [];
  }
  return [
    { label: t('doctor.environment.version'), value: d.version },
    { label: t('doctor.environment.os'), value: t(`doctor.os.${d.os}`) },
    { label: t('doctor.environment.lang'), value: d.lang },
    { label: t('doctor.environment.langSource'), value: t(`doctor.langSource.${d.lang_source}`) },
  ];
});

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
        class="text-body font-medium tabular-nums"
        :class="attention === 0 ? 'text-ok' : 'text-pending'"
        data-testid="doctor-summary"
      >
        {{ attention === 0 ? t('doctor.summary.allOk') : tp('doctor.summary.attention', attention) }}
      </p>

      <Card flush>
        <div class="divide-y divide-line">
          <CheckCard v-for="check in doctor.checks" :key="check.code" :check="check" />
        </div>
      </Card>

      <Card :title="t('doctor.environment.title')" flush>
        <!-- Label on the left, value on the right, one row each. -->
        <dl class="divide-y divide-line tabular-nums" data-testid="doctor-env">
          <div v-for="row in envRows" :key="row.label" class="flex items-center justify-between gap-4 px-card py-2.5">
            <dt class="text-text">{{ row.label }}</dt>
            <dd class="text-muted">{{ row.value }}</dd>
          </div>
        </dl>
        <div class="divide-y divide-line border-t border-line">
          <CopyField :label="t('doctor.environment.stateDir')" :value="doctor.state_dir" />
          <CopyField :label="t('doctor.environment.configDir')" :value="doctor.config_dir" />
        </div>
      </Card>
    </template>
  </div>
</template>
