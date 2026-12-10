<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useId } from 'vue';
import { largestInside, type LargestInside } from '../../api/inside';
import { formatEstimate } from '../../format';
import { t } from '../../i18n';
import { Icon } from '../icons';
import RevealButton from '../reveal/RevealButton.vue';

/** How long an item is on screen before its folder is read. */
const LOOK_DELAY_MS = 150;

const props = defineProps<{
  /** The full path of a "Check first" item, as the scan reported it. */
  path: string;
}>();

/** `null` while the folder is being read. */
const found = ref<LargestInside | null>(null);
const failed = ref(false);
const headingId = useId();

async function read(): Promise<void> {
  try {
    const answer = await largestInside(props.path);
    if (answer?.entries) found.value = answer;
    else failed.value = true;
  } catch {
    failed.value = true;
  }
}

// The pane follows the pointer over the map and the arrow keys in the list, so
// the folder is only read once the item has been on screen for a moment. The
// parent keys this component by path: one read per mount is enough.
let timer: ReturnType<typeof setTimeout> | undefined;
onMounted(() => {
  timer = setTimeout(read, LOOK_DELAY_MS);
});
onBeforeUnmount(() => clearTimeout(timer));
</script>

<template>
  <!-- Says nothing for a single file, or an empty folder: there is no list to show. -->
  <section
    v-if="failed || !found || found.entries.length > 0 || !found.complete"
    class="flex flex-col text-caption"
    :aria-labelledby="headingId"
    :aria-busy="!found && !failed"
    data-part="largest"
  >
    <h3 :id="headingId" class="mb-1 font-semibold text-subtle">{{ t('details.largest') }}</h3>
    <p v-if="failed" class="text-subtle" data-part="largest-failed">{{ t('details.largestFailed') }}</p>
    <p v-else-if="!found" class="flex items-center gap-1.5 border-t border-line py-1.5 text-subtle" role="status">
      <Icon name="spinner" :size="12" spin />
      {{ t('details.largestLoading') }}
    </p>
    <template v-else>
      <ul class="kx-rise list-none">
        <li
          v-for="entry in found.entries"
          :key="entry.path"
          class="flex h-7 items-center gap-1.5 border-t border-line"
          data-part="largest-entry"
        >
          <span class="flex shrink-0 text-subtle">
            <Icon :name="entry.is_dir ? 'folder' : 'file-text'" :size="12" />
          </span>
          <span class="min-w-0 flex-1 truncate text-text" :title="entry.name" data-part="largest-name">
            {{ entry.name }}
          </span>
          <span class="shrink-0 text-muted tabular-nums" data-part="largest-size">
            {{ formatEstimate(entry.bytes) }}
          </span>
          <RevealButton class="shrink-0 self-center" variant="icon" :path="entry.path" :title="entry.name" />
        </li>
      </ul>
      <p v-if="!found.complete" class="border-t border-line pt-1.5 text-subtle" data-part="largest-partial">
        {{ t('details.largestPartial') }}
      </p>
    </template>
  </section>
</template>
