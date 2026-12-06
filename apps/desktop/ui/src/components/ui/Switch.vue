<script setup lang="ts">
const props = withDefaults(
  defineProps<{
    modelValue: boolean;
    /** Accessible name when no visible `<label for>` names the switch. */
    label?: string;
    disabled?: boolean;
  }>(),
  { label: undefined, disabled: false },
);

const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();

function toggle(): void {
  if (!props.disabled) {
    emit('update:modelValue', !props.modelValue);
  }
}
</script>

<template>
  <!-- An on/off toggle in the system style: the track fills with the accent
       and the knob slides across. Space and Enter toggle it, as on any button. -->
  <button
    type="button"
    role="switch"
    :aria-checked="modelValue ? 'true' : 'false'"
    :aria-label="label"
    :disabled="disabled"
    :data-state="modelValue ? 'on' : 'off'"
    class="relative inline-flex h-[22px] w-[38px] shrink-0 items-center rounded-full border transition-colors duration-200 ease-native disabled:opacity-50"
    :class="modelValue ? 'border-accent bg-accent' : 'border-line-strong bg-surface-3'"
    @click="toggle"
  >
    <span
      aria-hidden="true"
      class="block size-[18px] rounded-full bg-knob shadow-knob transition-transform duration-200 ease-native-out"
      :class="modelValue ? 'translate-x-[17px]' : 'translate-x-px'"
    />
  </button>
</template>
