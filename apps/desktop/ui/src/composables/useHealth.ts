import { computed, ref } from 'vue';
import { getDoctor, type Doctor } from '../api/system';

/**
 * Whether kitx9-sweep can read the disk, as the doctor reports it. `unknown`
 * means nothing has checked yet, or the doctor could not run; the UI never
 * guesses `ok`.
 */
export type PermissionHealth = 'ok' | 'missing' | 'unknown';

const permission = ref<PermissionHealth>('unknown');

/** Same rule as the engine's overview: a failing permission or state check is `missing`. */
export function permissionOf(doctor: Doctor): PermissionHealth {
  const status = (code: string) => doctor.checks.find((c) => c.code === code)?.status;
  const fda = status('full_disk_access');
  const state = status('state_dir_writable');
  if (fda === 'fail' || state === 'fail') {
    return 'missing';
  }
  if (fda === 'warn') {
    return 'unknown';
  }
  return 'ok';
}

export function useHealth() {
  /** Runs the doctor, updates the permission dot and returns the report. Throws when the doctor fails. */
  async function loadDoctor(): Promise<Doctor> {
    try {
      const doctor = await getDoctor();
      permission.value = permissionOf(doctor);
      return doctor;
    } catch (err) {
      permission.value = 'unknown';
      throw err;
    }
  }

  /** For the dot only: never throws. */
  async function refresh(): Promise<void> {
    try {
      await loadDoctor();
    } catch {
      // The dot already reads "not checked".
    }
  }

  return {
    permission: computed(() => permission.value),
    refresh,
    loadDoctor,
  };
}
