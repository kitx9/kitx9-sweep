import { getCurrentInstance, onBeforeUnmount, shallowRef } from 'vue';
import { useRoute } from 'vue-router';

/**
 * The slot in the window toolbar where the current screen puts its actions.
 * AppWindow sets it while mounted; `PageHeader` and `ToolbarActions` teleport
 * there. Without the shell (a page mounted alone, as in tests) it stays `null`
 * and the page keeps its actions inline.
 */
export const toolbarActions = shallowRef<HTMLElement | null>(null);

/** What a screen shows in the toolbar instead of its route title. */
export interface ToolbarText {
  title?: string;
  /** One short line under the title (a status, not a description). */
  subtitle?: string;
}

interface ToolbarOverride {
  /** The route the screen was mounted for. */
  route: string;
  read: () => ToolbarText;
}

const override = shallowRef<ToolbarOverride | null>(null);

/**
 * Lets the current screen set the toolbar title and subtitle. `read` is
 * reactive: the toolbar follows it while the screen is mounted. The text is
 * tied to the route the screen opened on, so a screen still fading out never
 * names the next one.
 */
export function useToolbarText(read: () => ToolbarText): void {
  const route = useRoute();
  const entry: ToolbarOverride = { route: String(route?.name ?? ''), read };
  override.value = entry;
  if (getCurrentInstance()) {
    onBeforeUnmount(() => {
      if (override.value === entry) {
        override.value = null;
      }
    });
  }
}

/** The text the current screen asked for on `routeName`, if any. */
export function toolbarTextFor(routeName: string): ToolbarText {
  const current = override.value;
  return current && current.route === routeName ? current.read() : {};
}
