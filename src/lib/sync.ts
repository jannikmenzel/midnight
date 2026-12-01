import { useEffect, useSyncExternalStore } from "react";
import { api, errorMessage, type SyncInfo, type SyncMode, type SyncOutcome } from "./api";
import { t } from "./i18n";

export interface SyncStatus {
  info: SyncInfo | null;
  running: boolean;
  conflict: boolean;
  error: string | null;
}

const DONE: Partial<Record<SyncOutcome, string>> = {
  up_to_date: t("Everything is up to date"),
  uploaded: t("Changes uploaded"),
  downloaded: t("Changes downloaded"),
};

export function doneMessage(outcome: SyncOutcome): string | undefined {
  return DONE[outcome];
}

let status: SyncStatus = { info: null, running: false, conflict: false, error: null };
const listeners = new Set<() => void>();

function set(patch: Partial<SyncStatus>) {
  status = { ...status, ...patch };
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useSyncStatus(): SyncStatus {
  return useSyncExternalStore(subscribe, () => status);
}

export function setSyncInfo(info: SyncInfo) {
  set({ info, conflict: false, error: null });
}

export function syncError(): string | null {
  return status.error;
}

export async function loadSyncInfo(): Promise<SyncInfo | null> {
  try {
    const info = await api.syncSettings();
    set({ info, error: null });
    return info;
  } catch (e) {
    set({ error: errorMessage(e) });
    return null;
  }
}

export async function syncNow(mode: SyncMode = "auto", onDownloaded: () => void = () => window.location.reload()): Promise<SyncOutcome | null> {
  if (status.running) return null;
  set({ running: true, error: null });
  try {
    const report = await api.syncNow(mode);
    set({ info: report.info, conflict: report.outcome === "conflict" });
    if (report.outcome === "downloaded") onDownloaded();
    return report.outcome;
  } catch (e) {
    set({ error: errorMessage(e) });
    return null;
  } finally {
    set({ running: false });
  }
}

export function useAutoSync() {
  useEffect(() => {
    const run = async () => {
      if (status.info?.configured) await syncNow();
    };
    loadSyncInfo().then(run);
    const onVisibility = () => {
      if (document.visibilityState === "hidden") run();
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, []);
}
