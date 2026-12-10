<script setup lang="ts">
import { RouterLink, useRoute } from 'vue-router';
import type { PermissionHealth } from '../../composables/useHealth';
import { t } from '../../i18n';
import { NAV_GROUPS, type NavItem } from './nav';
import PermissionChip from './PermissionChip.vue';
import ShellIcon from './ShellIcon.vue';

defineProps<{
  permission: PermissionHealth;
}>();

defineEmits<{ 'open-access': [] }>();

const route = useRoute();

/** An item is current on its own page and on the pages that belong to it. */
function isCurrent(item: NavItem): boolean {
  return route.name === item.name || item.alsoCurrent?.includes(String(route.name)) === true;
}
</script>

<template>
  <!-- A source list: translucent where the OS draws a material behind it
       (`bg-sidebar` is then transparent), solid otherwise. -->
  <aside
    class="flex w-sidebar shrink-0 flex-col border-r border-line bg-sidebar select-none"
    data-part="sidebar"
  >
    <!-- Toolbar height: the window buttons sit here on macOS, so the name
         only shows on the other systems. The strip drags the window. -->
    <div data-tauri-drag-region class="flex h-toolbar shrink-0 items-center px-[18px]">
      <span data-tauri-drag-region class="text-body font-semibold text-text mac:hidden">
        {{ t('app.title') }}
      </span>
    </div>

    <nav :aria-label="t('app.navLabel')" class="flex min-h-0 flex-1 flex-col overflow-y-auto px-2.5">
      <div v-for="(group, index) in NAV_GROUPS" :key="group.labelKey" :class="index > 0 ? 'mt-3' : ''">
        <h2
          :id="group.labelKey"
          class="px-2 pb-[3px] text-caption font-semibold text-subtle"
          data-part="nav-group"
        >
          {{ t(group.labelKey) }}
        </h2>
        <ul :aria-labelledby="group.labelKey" class="flex flex-col gap-px">
          <li v-for="item in group.items" :key="item.name">
            <RouterLink v-slot="{ href, navigate }" :to="item.to" custom>
              <a
                :href="href"
                :data-nav="item.name"
                :aria-current="isCurrent(item) ? 'page' : undefined"
                class="flex h-7 cursor-default items-center gap-2 rounded-control px-2 text-body text-text transition-colors duration-150 ease-native focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus"
                :class="isCurrent(item) ? 'bg-sidebar-active' : 'hover:bg-sidebar-hover'"
                @click="navigate"
              >
                <ShellIcon :name="item.icon" class="size-4 shrink-0 text-accent" />
                <span class="min-w-0 flex-1 truncate">{{ t(item.labelKey) }}</span>
              </a>
            </RouterLink>
          </li>
        </ul>
      </div>
    </nav>

    <footer class="shrink-0 px-2.5 pt-2 pb-3" data-part="sidebar-footer">
      <PermissionChip :status="permission" @open="$emit('open-access')" />
    </footer>
  </aside>
</template>
