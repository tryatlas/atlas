// Persisted provider+model preference for chats on the user's own provider keys
// (`provider-model-pills.tsx`): remembered globally, and seeds the next one.

export interface NativeModelPref {
  provider: string;
  model: string;
}

const KEY = "atlas:agent-model-pref";

/** Last provider+model the user picked for the native agent, or null. */
export function loadNativeModelPref(): NativeModelPref | null {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return null;
    const v = JSON.parse(raw) as NativeModelPref;
    if (
      v &&
      typeof v.provider === "string" &&
      typeof v.model === "string" &&
      v.provider &&
      v.model
    ) {
      return v;
    }
  } catch {
    // corrupt / unavailable storage — treat as a miss
  }
  return null;
}

/** Persist the user's provider+model selection (best-effort). */
export function saveNativeModelPref(pref: NativeModelPref): void {
  try {
    if (pref.provider && pref.model) {
      localStorage.setItem(KEY, JSON.stringify(pref));
    }
  } catch {
    // storage full / unavailable — best-effort
  }
}
