import { act, renderHook } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, expect, test, vi } from "vitest";
import { loadSyncInfo, syncError, syncNow, useSyncStatus } from "./sync";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const info = { url: "http://nas:5005/sync/midnight", user: "sync", has_password: true, configured: true, synced_at: "2026-11-27T18:00:00Z" };

beforeEach(() => vi.mocked(invoke).mockReset());

test("a download reloads the app", async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ outcome: "downloaded", info });
  const reload = vi.fn();
  expect(await syncNow("auto", reload)).toBe("downloaded");
  expect(invoke).toHaveBeenCalledWith("sync_now", { mode: "auto" });
  expect(reload).toHaveBeenCalledOnce();
});

test("a conflict stays until one side is chosen", async () => {
  const { result } = renderHook(() => useSyncStatus());
  vi.mocked(invoke).mockResolvedValueOnce({ outcome: "conflict", info });
  await act(() => syncNow());
  expect(result.current.conflict).toBe(true);
  vi.mocked(invoke).mockResolvedValueOnce({ outcome: "uploaded", info });
  await act(() => syncNow("keep_local"));
  expect(invoke).toHaveBeenLastCalledWith("sync_now", { mode: "keep_local" });
  expect(result.current.conflict).toBe(false);
});

test("an unreachable server shows the error instead of throwing", async () => {
  const { result } = renderHook(() => useSyncStatus());
  vi.mocked(invoke).mockRejectedValueOnce("The server is not reachable");
  await act(async () => expect(await syncNow()).toBeNull());
  expect(result.current.error).toBe("The server is not reachable");
  expect(result.current.running).toBe(false);
});

test("a failing secure storage shows up as an error", async () => {
  vi.mocked(invoke).mockRejectedValueOnce("The secure storage of the system is not available");
  expect(await loadSyncInfo()).toBeNull();
  expect(syncError()).toBe("The secure storage of the system is not available");
});
