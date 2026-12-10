<script setup lang="ts">
import { ref } from 'vue';
import { RouterLink } from 'vue-router';
import { t } from '../../i18n';
import { Icon } from '../icons';
import { ADVANCED_ITEMS } from '../shell/nav';
import AutoApproveSection from './AutoApproveSection.vue';
import SettingsGroup from './SettingsGroup.vue';

// Developer tools are for agents and the command line: closed by default and
// below the end-user settings. The auto-approve settings load from the engine,
// so they mount the first time the group opens and then stay mounted:
// collapsing it keeps what was changed in them.
const open = ref(false);
const mounted = ref(false);

function toggle(): void {
  open.value = !open.value;
  mounted.value = true;
}

const ROW =
  'flex min-h-[38px] w-full min-w-0 items-center gap-2.5 text-left text-body text-text transition-colors duration-fade hover:bg-surface-2 focus-visible:-outline-offset-3';
</script>

<template>
  <div class="flex min-w-0 flex-col">
    <SettingsGroup :title="t('settings.advancedGroup')" data-section="advanced">
      <h3>
        <button
          type="button"
          :class="[ROW, 'px-3']"
          :aria-expanded="open"
          aria-controls="settings-advanced"
          aria-describedby="settings-advanced-hint"
          data-testid="advanced-toggle"
          @click="toggle"
        >
          <Icon name="terminal" class="shrink-0 text-subtle" />
          <span class="min-w-0 flex-1">{{ t('settings.developer.title') }}</span>
          <Icon
            name="chevron-right"
            :size="14"
            class="shrink-0 text-subtle transition-transform duration-spring ease-spring"
            :class="open ? 'rotate-90' : ''"
          />
        </button>
      </h3>
      <Transition name="kx-devtools">
        <div v-show="open" id="settings-advanced" class="kx-devtools grid" data-testid="advanced-body">
          <ul class="min-h-0 overflow-hidden">
            <li v-for="item in ADVANCED_ITEMS" :key="item.name" class="kx-devtools-row relative">
              <RouterLink :to="item.to" :class="[ROW, 'pr-3 pl-[38px]']" :data-advanced="item.name">
                <Icon :name="item.icon" class="shrink-0 text-accent" />
                <span class="min-w-0 flex-1">{{ t(item.labelKey) }}</span>
                <Icon name="chevron-right" :size="14" class="shrink-0 text-subtle" />
              </RouterLink>
            </li>
          </ul>
        </div>
      </Transition>
      <template #footnote>
        <p id="settings-advanced-hint" data-testid="advanced-hint">{{ t('settings.developer.hint') }}</p>
      </template>
    </SettingsGroup>
    <Transition name="kx-collapse">
      <div v-if="mounted" v-show="open" class="mt-[18px]">
        <AutoApproveSection />
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.kx-devtools {
  grid-template-rows: 1fr;
}
.kx-devtools-row::before {
  content: '';
  position: absolute;
  top: 0;
  right: 0;
  left: 12px;
  height: 0.5px;
  background: var(--kx-line);
}
/* The rows unfold from under the heading row. */
.kx-devtools-enter-active,
.kx-devtools-leave-active {
  transition:
    grid-template-rows var(--kx-duration-spring) var(--kx-spring),
    opacity var(--kx-duration-spring) var(--kx-spring);
}
.kx-devtools-enter-from,
.kx-devtools-leave-to {
  grid-template-rows: 0fr;
  opacity: 0;
}
</style>
