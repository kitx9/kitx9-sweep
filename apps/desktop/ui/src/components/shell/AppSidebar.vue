<script setup lang="ts">
import { RouterLink } from 'vue-router';
import type { PermissionHealth } from '../../composables/useHealth';
import { t, tp } from '../../i18n';
import LanguageSwitch from './LanguageSwitch.vue';
import { NAV_GROUPS } from './nav';
import PermissionDot from './PermissionDot.vue';

defineProps<{
  /** Plans waiting for approval; `null` when unknown (no badge). */
  pendingCount: number | null;
  permission: PermissionHealth;
}>();
</script>

<template>
  <!-- A source list: translucent where the OS draws a material behind it
       (`bg-sidebar` is then transparent), solid otherwise. -->
  <aside class="flex w-sidebar shrink-0 flex-col border-r border-line bg-sidebar select-none">
    <!-- Toolbar height: the traffic lights sit here on macOS, so the name only
         shows on the other systems. The strip drags the window. -->
    <div data-tauri-drag-region class="flex h-toolbar shrink-0 items-center px-5">
      <span data-tauri-drag-region class="text-body font-semibold text-text mac:hidden">
        {{ t('app.title') }}
      </span>
    </div>

    <nav :aria-label="t('app.navLabel')" class="flex flex-1 flex-col gap-4 overflow-y-auto px-2.5 pb-3">
      <div v-for="group in NAV_GROUPS" :key="group.key" class="flex flex-col gap-px">
        <h2 :id="`nav-${group.key}`" class="px-2.5 pb-1 text-caption font-semibold text-subtle">
          {{ t(group.labelKey) }}
        </h2>
        <ul :aria-labelledby="`nav-${group.key}`" class="flex flex-col gap-px">
          <li v-for="item in group.items" :key="item.name">
            <RouterLink v-slot="{ href, navigate, isActive, isExactActive }" :to="item.to" custom>
              <a
                :href="href"
                :data-nav="item.name"
                :aria-current="(item.exact ? isExactActive : isActive) ? 'page' : undefined"
                class="flex h-7 cursor-default items-center gap-2 rounded-control px-2.5 text-body text-text transition-colors duration-150 ease-native"
                :class="
                  (item.exact ? isExactActive : isActive)
                    ? 'bg-sidebar-active'
                    : 'hover:bg-sidebar-hover'
                "
                @click="navigate"
              >
                <component
                  :is="item.icon"
                  class="size-4 shrink-0 text-accent"
                  :stroke-width="1.5"
                  aria-hidden="true"
                />
                <span class="min-w-0 flex-1 truncate">{{ t(item.labelKey) }}</span>
                <span
                  v-if="item.pendingBadge && pendingCount !== null && pendingCount > 0"
                  data-testid="approve-badge"
                  class="min-w-5 rounded-full bg-pending-soft px-1.5 text-center text-caption font-semibold text-pending tabular-nums"
                  :aria-label="tp('app.approveBadge', pendingCount)"
                  :title="tp('app.approveBadge', pendingCount)"
                >
                  {{ pendingCount }}
                </span>
              </a>
            </RouterLink>
          </li>
        </ul>
      </div>
    </nav>

    <footer class="flex shrink-0 flex-col gap-3 px-5 py-4">
      <PermissionDot :status="permission" />
      <LanguageSwitch class="self-start" />
    </footer>
  </aside>
</template>
