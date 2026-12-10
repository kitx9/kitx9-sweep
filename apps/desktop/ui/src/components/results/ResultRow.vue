<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import { ChevronRight, Clock, Lock } from 'lucide-vue-next';
import type { ConsumerItem } from '../../api/consumer';
import { isCheckFirst, isLocked } from '../../composables/useCleanFlow';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import { formatEstimate } from '../../format';
import RiskLabel from '../RiskLabel.vue';
import Button from '../ui/Button.vue';
import { itemTitle } from './format';
import { isProjectBuild, isRecentProject, lastUsedText, projectParts, recentText } from './project';

const props = defineProps<{ item: ConsumerItem; included: boolean }>();
const emit = defineEmits<{ toggle: [included: boolean] }>();

const boxId = useId();
const pathsId = useId();

/** An item the clean cannot take: its box is off and cannot be ticked. */
const locked = computed(() => isLocked(props.item));
const checkFirst = computed(() => isCheckFirst(props.item));
/** A project build folder is named by its project, not by its rule. */
const project = computed(() => (isProjectBuild(props.item) ? projectParts(props.item.path) : null));
const title = computed(() =>
  project.value ? `${project.value.name} ${project.value.kind}` : itemTitle(props.item),
);
/** Left out for being recent, and the user has not ticked it. */
const recent = computed(() => !locked.value && !props.included && isRecentProject(props.item));
/** The project's folder and when it was last used. */
const projectLine = computed(() =>
  project.value
    ? [formatPath(project.value.folder), lastUsedText(props.item)].filter(Boolean).join(' · ')
    : '',
);
/** Why it is locked. The engine's own reason wins over the Terminal note. */
const exclusion = computed(() => {
  if (!props.item.plannable) return props.item.exclusion?.message || t('results.list.locked');
  return t('results.list.needsTerminal');
});
/** The item's path, shortened to `~`. A list, so more paths can join it. */
const paths = computed(() => [formatPath(props.item.path)]);

const showPaths = ref(false);
const pathsLabel = computed(() =>
  t(showPaths.value ? 'results.list.hidePaths' : 'results.list.showPaths', { title: title.value }),
);
</script>

<template>
  <li
    :data-item-id="item.id"
    :data-locked="locked ? 'true' : undefined"
    class="border-t border-line transition-colors duration-150 ease-native"
    :class="locked ? '' : 'hover:bg-surface-2'"
  >
    <div class="grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-3 px-card py-2.5">
      <input
        :id="boxId"
        type="checkbox"
        class="mt-0.5"
        :checked="included"
        :disabled="locked"
        @change="emit('toggle', !included)"
      />
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
          <label
            :for="boxId"
            class="text-body font-medium"
            :class="locked || recent ? 'text-muted' : 'text-text'"
          >
            <template v-if="project">
              <span class="font-semibold" data-testid="project-name">{{ project.name }}</span>
              {{ ' ' }}
              <span
                class="rounded-control bg-surface-3 px-1.5 font-mono text-caption font-normal text-muted"
                data-testid="project-kind"
              >{{ project.kind }}</span>
            </template>
            <template v-else>{{ title }}</template>
          </label>
          <RiskLabel
            :risk="item.risk"
            variant="inline"
            :data-testid="checkFirst ? 'check-first' : 'risk-label'"
          />
        </div>
        <p v-if="locked" class="mt-0.5 flex items-start gap-1.5 text-caption text-muted" data-testid="exclusion">
          <Lock class="mt-px size-3.5 shrink-0" :stroke-width="1.75" aria-hidden="true" />
          <span>{{ exclusion }}</span>
        </p>
        <p v-else-if="recent" class="mt-0.5 flex items-start gap-1.5 text-caption text-muted" data-testid="recent-project">
          <Clock class="mt-px size-3.5 shrink-0" :stroke-width="1.75" aria-hidden="true" />
          <span>{{ recentText(item) }}</span>
        </p>
        <p v-else-if="project" class="mt-0.5 text-caption break-all text-muted" data-testid="project-line">
          {{ projectLine }}
        </p>
        <p v-else-if="item.consequence" class="mt-0.5 text-caption text-muted" data-testid="consequence">
          {{ item.consequence }}
        </p>
      </div>
      <div class="flex items-center gap-1">
        <span class="text-body font-medium" :class="included ? 'text-text' : 'text-muted'">
          {{ formatEstimate(item.bytes_reclaimable) }}
        </span>
        <Button
          size="sm"
          variant="ghost"
          :aria-label="pathsLabel"
          :aria-expanded="showPaths"
          :aria-controls="pathsId"
          @click="showPaths = !showPaths"
        >
          <ChevronRight
            class="size-3.5 transition-transform duration-200 ease-native"
            :class="showPaths ? 'rotate-90' : ''"
            :stroke-width="1.75"
            aria-hidden="true"
          />
        </Button>
      </div>
    </div>
    <Transition name="kx-collapse">
      <ul v-show="showPaths" :id="pathsId" class="list-none px-card pb-2.5">
        <li v-for="path in paths" :key="path" class="ml-[26px] font-mono text-caption break-all text-muted">
          {{ path }}
        </li>
      </ul>
    </Transition>
  </li>
</template>
