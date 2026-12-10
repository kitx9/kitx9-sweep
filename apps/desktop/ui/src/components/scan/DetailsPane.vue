<script setup lang="ts">
import { ChevronRight } from 'lucide-vue-next';
import { computed, ref, useId, watch } from 'vue';
import { formatEstimate } from '../../format';
import { t, tp } from '../../i18n';
import RevealButton from '../reveal/RevealButton.vue';
import RiskLabel from '../RiskLabel.vue';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import { describeNode, type TreemapNode } from './treemap';

const props = defineProps<{
  /** The inspected item or group; `null` before anything is inspected. */
  node: TreemapNode | null;
}>();

const emit = defineEmits<{
  /** "Include in clean" was changed. */
  toggle: [id: string, included: boolean];
  /** "Look inside" was pressed for a group. */
  open: [id: string];
}>();

const view = computed(() =>
  props.node
    ? { ...describeNode(props.node), size: formatEstimate(Math.max(0, props.node.sizeBytes)) }
    : null,
);

/** Paths shown before the rest are folded away. */
const VISIBLE_PATHS = 3;
const foldedId = useId();
const expanded = ref(false);
// Every newly inspected node starts with its paths folded.
watch(
  () => props.node?.id,
  () => {
    expanded.value = false;
  },
);

const note = computed(() => props.node?.note ?? (view.value?.locked ? t('results.list.locked') : null));

function onToggle(event: Event): void {
  if (props.node) {
    emit('toggle', props.node.id, (event.target as HTMLInputElement).checked);
  }
}
</script>

<template>
  <aside
    class="flex flex-col gap-4 self-start rounded-card border border-line bg-surface p-card"
    :aria-label="t('details.label')"
  >
    <template v-if="node && view">
      <header class="flex flex-col gap-0.5">
        <h2 class="text-section font-semibold text-text">{{ node.label }}</h2>
        <p class="text-caption text-muted">{{ tp('scan.itemCount', view.itemCount) }}</p>
      </header>

      <p class="text-figure font-semibold text-text" data-part="size">{{ view.size }}</p>
      <div v-if="node.risk" class="flex self-start" data-part="risk">
        <RiskLabel :risk="node.risk" />
      </div>
      <p v-if="node.consequence" class="text-body text-muted" data-part="consequence">
        {{ node.consequence }}
      </p>

      <Button v-if="view.canOpen" size="sm" class="self-start" @click="emit('open', node.id)">
        {{ t('details.lookInside') }}
        <ChevronRight class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
      </Button>

      <dl
        v-if="node.project"
        class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-caption"
        data-part="facts"
      >
        <template v-if="node.project.lastUsed">
          <dt class="text-muted">{{ t('details.lastUsed') }}</dt>
          <dd class="text-text" data-fact="last-used">{{ node.project.lastUsed }}</dd>
        </template>
        <dt class="text-muted">{{ t('details.project') }}</dt>
        <dd class="wrap-anywhere text-text" data-fact="project">{{ node.project.folder }}</dd>
        <dt class="text-muted">{{ t('details.path') }}</dt>
        <dd class="wrap-anywhere font-mono text-text" data-fact="path">{{ view.paths[0] }}</dd>
      </dl>

      <div v-else-if="view.paths.length > 0" class="flex flex-col gap-1.5">
        <h3 class="text-caption font-medium text-subtle">{{ t('details.paths') }}</h3>
        <ul class="flex list-none flex-col gap-1" data-part="paths">
          <li
            v-for="path in view.paths.slice(0, VISIBLE_PATHS)"
            :key="path"
            class="wrap-anywhere font-mono text-caption text-muted"
          >
            {{ path }}
          </li>
        </ul>
        <template v-if="view.paths.length > VISIBLE_PATHS">
          <Transition name="kx-collapse">
            <ul
              v-show="expanded"
              :id="foldedId"
              class="max-h-40 flex list-none flex-col gap-1 overflow-y-auto"
              data-part="paths"
            >
              <li
                v-for="path in view.paths.slice(VISIBLE_PATHS)"
                :key="path"
                class="wrap-anywhere font-mono text-caption text-muted"
              >
                {{ path }}
              </li>
            </ul>
          </Transition>
          <button
            type="button"
            class="self-start rounded-control text-caption font-medium text-accent hover:bg-surface-3"
            :aria-expanded="expanded"
            :aria-controls="foldedId"
            data-part="paths-toggle"
            @click="expanded = !expanded"
          >
            {{
              expanded
                ? t('details.fewerPaths')
                : tp('details.morePaths', view.paths.length - VISIBLE_PATHS)
            }}
          </button>
        </template>
      </div>

      <RevealButton v-if="node.revealPath" :path="node.revealPath" />

      <label class="flex items-start gap-2.5 border-t border-line pt-3">
        <input
          type="checkbox"
          class="mt-px"
          :checked="view.excluded !== 'excluded'"
          :indeterminate="view.excluded === 'partly'"
          :disabled="view.locked"
          data-part="include"
          @change="onToggle"
        />
        <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span class="text-body font-medium text-text">{{ t('details.include') }}</span>
          <Badge v-if="view.risky && !node.risk" data-part="check-first">{{ t('details.checkFirst') }}</Badge>
        </span>
      </label>
      <p v-if="note" class="text-caption text-muted" data-part="left-out">{{ note }}</p>
    </template>

    <p v-else class="text-body text-subtle">{{ t('details.empty') }}</p>
  </aside>
</template>
