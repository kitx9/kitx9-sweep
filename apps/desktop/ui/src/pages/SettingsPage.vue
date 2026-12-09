<script setup lang="ts">
import { ref } from 'vue';
import { RouterLink } from 'vue-router';
import { ChevronRight } from 'lucide-vue-next';
import AutoApproveSection from '../components/settings/AutoApproveSection.vue';
import { ADVANCED_ITEMS } from '../components/shell/nav';
import Card from '../components/ui/Card.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';

// Developer tools (for agents and the command line) are closed by default and
// sit below the end-user settings. The auto-approve settings load from the
// engine, so they mount the first time it opens and then stay mounted:
// collapsing the section keeps what was changed in it.
const advancedOpen = ref(false);
const advancedMounted = ref(false);

function toggleAdvanced(): void {
  advancedOpen.value = !advancedOpen.value;
  advancedMounted.value = true;
}
</script>

<template>
  <div class="h-full min-h-0 overflow-y-auto p-page" data-page="settings">
    <div class="mx-auto flex max-w-[720px] flex-col gap-6">
      <PageHeader :title="t('settings.title')" :subtitle="t('settings.subtitle')" />
      <section class="flex min-w-0 flex-col gap-1.5" data-section="advanced">
        <!-- The heading and its explanation are one disclosure button, laid
             out like the heading of a Card. -->
        <h2 class="min-w-0 text-body font-semibold">
          <button
            type="button"
            class="flex w-full min-w-0 items-start justify-between gap-3 rounded-control px-1 py-0.5 text-left"
            :aria-expanded="advancedOpen"
            aria-controls="settings-advanced"
            data-testid="advanced-toggle"
            @click="toggleAdvanced"
          >
            <span class="min-w-0">
              <span class="block text-text">{{ t('settings.developer.title') }}</span>
              <span class="mt-0.5 block text-caption font-normal text-muted" data-testid="advanced-hint">
                {{ t('settings.developer.hint') }}
              </span>
            </span>
            <ChevronRight
              class="mt-0.5 size-4 shrink-0 text-muted transition-transform duration-200 ease-native"
              :class="advancedOpen ? 'rotate-90' : ''"
              :stroke-width="1.75"
              aria-hidden="true"
            />
          </button>
        </h2>
        <Transition name="kx-collapse">
          <div
            v-show="advancedOpen"
            id="settings-advanced"
            class="flex min-w-0 flex-col gap-6"
            data-testid="advanced-body"
          >
            <Card flush>
              <ul class="divide-y divide-line">
                <li v-for="item in ADVANCED_ITEMS" :key="item.name">
                  <RouterLink
                    :to="item.to"
                    class="flex items-center gap-2 px-card py-2.5 text-body text-text transition-colors duration-150 ease-native hover:bg-surface-2"
                    :data-advanced="item.name"
                  >
                    <component
                      :is="item.icon"
                      class="size-4 shrink-0 text-accent"
                      :stroke-width="1.5"
                      aria-hidden="true"
                    />
                    <span class="min-w-0 flex-1">{{ t(item.labelKey) }}</span>
                    <ChevronRight class="size-4 shrink-0 text-subtle" :stroke-width="1.75" aria-hidden="true" />
                  </RouterLink>
                </li>
              </ul>
            </Card>
            <AutoApproveSection v-if="advancedMounted" />
          </div>
        </Transition>
      </section>
    </div>
  </div>
</template>
