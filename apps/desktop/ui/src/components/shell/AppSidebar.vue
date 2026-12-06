<script setup lang="ts">
import { RouterLink } from 'vue-router';
import type { PermissionHealth } from '../../composables/useHealth';
import { t } from '../../i18n';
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
  <aside class="flex w-sidebar shrink-0 flex-col border-r border-line bg-surface">
    <div class="flex h-header shrink-0 items-center px-5 text-body font-semibold text-text">
      {{ t('app.title') }}
    </div>

    <nav :aria-label="t('app.navLabel')" class="flex flex-1 flex-col gap-5 overflow-y-auto px-3 py-3">
      <div v-for="group in NAV_GROUPS" :key="group.key" class="flex flex-col gap-0.5">
        <h2 :id="`nav-${group.key}`" class="px-2 pb-1 text-caption font-medium text-subtle">
          {{ t(group.labelKey) }}
        </h2>
        <ul :aria-labelledby="`nav-${group.key}`" class="flex flex-col gap-0.5">
          <li v-for="item in group.items" :key="item.name">
            <RouterLink v-slot="{ href, navigate, isActive, isExactActive }" :to="item.to" custom>
              <a
                :href="href"
                :data-nav="item.name"
                :aria-current="(item.exact ? isExactActive : isActive) ? 'page' : undefined"
                class="flex h-8 items-center gap-2.5 rounded-control px-2 text-body transition-colors"
                :class="
                  (item.exact ? isExactActive : isActive)
                    ? 'bg-surface-3 font-medium text-text'
                    : 'text-muted hover:bg-surface-2 hover:text-text'
                "
                @click="navigate"
              >
                <component
                  :is="item.icon"
                  class="size-4 shrink-0"
                  :class="(item.exact ? isExactActive : isActive) ? 'text-accent' : ''"
                  :stroke-width="1.75"
                  aria-hidden="true"
                />
                <span class="min-w-0 flex-1 truncate">{{ t(item.labelKey) }}</span>
                <span
                  v-if="item.pendingBadge && pendingCount !== null && pendingCount > 0"
                  data-testid="approve-badge"
                  class="min-w-5 rounded-full bg-pending-soft px-1.5 text-center text-caption font-semibold text-pending tabular-nums"
                  :aria-label="t('app.approveBadge', { count: pendingCount })"
                  :title="t('app.approveBadge', { count: pendingCount })"
                >
                  {{ pendingCount }}
                </span>
              </a>
            </RouterLink>
          </li>
        </ul>
      </div>
    </nav>

    <footer class="flex shrink-0 flex-col gap-3 border-t border-line px-5 py-4">
      <PermissionDot :status="permission" />
      <LanguageSwitch class="self-start" />
    </footer>
  </aside>
</template>
