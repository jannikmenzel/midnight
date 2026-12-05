import { useCallback, useEffect, useState } from "react";
import { Bell, Download } from "lucide-react";
import { relativeTime, maskText, Badge, Button, cx, Sheet, t, type UpdateState } from "@mid/ui";
import { api, type Activity } from "../lib/api";

const HEADINGS: Record<string, string> = {
  Added: t("New"),
  Changed: t("Changed"),
  Fixed: t("Fixed"),
  Removed: t("Removed"),
};

export function useNotifications() {
  const [open, setOpen] = useState(false);
  const [items, setItems] = useState<Activity[]>([]);
  const unread = items.filter((i) => !i.read).length;

  const load = useCallback(() => api.listActivities().then(setItems).catch(() => {}), []);

  useEffect(() => {
    load();
    const timer = setInterval(load, 30000);
    return () => clearInterval(timer);
  }, [load]);

  useEffect(() => {
    if (open) load();
  }, [open, load]);

  useEffect(() => {
    if (open && unread > 0) api.markActivitiesRead().then(load).catch(() => {});
  }, [open, unread, load]);

  const clear = () => api.clearActivities().then(() => setItems([])).catch(() => {});

  return { open, setOpen, items, unread, clear };
}

type NotificationsState = ReturnType<typeof useNotifications>;

export function NotificationsButton({ state, update }: { state: NotificationsState; update: UpdateState }) {
  const { open, setOpen, unread } = state;
  return (
    <button
      type="button"
      onClick={() => setOpen(!open)}
      aria-expanded={open}
      aria-label={unread ? t("Notifications ({n} new)", { n: unread }) : update.available ? t("Notifications (update available)") : t("Notifications")}
      title={t("Notifications")}
      className={cx("relative inline-flex size-8 items-center justify-center rounded-md hover:bg-hover hover:text-fg", open ? "bg-hover text-fg" : "text-fg/70")}
    >
      <Bell className="size-4" />
      {(unread > 0 || update.available) && <span className="absolute top-1.5 right-1.5 size-2 rounded-full bg-neg" />}
    </button>
  );
}

export function NotificationsPanel({ state, update }: { state: NotificationsState; update: UpdateState }) {
  const { open, setOpen, items, clear } = state;
  return (
    <Sheet
      open={open}
      onClose={() => setOpen(false)}
      title={t("Activity")}
      footer={
        items.length > 0 && (
          <Button size="sm" onClick={clear}>
            {t("Clear all")}
          </Button>
        )
      }
    >
      <ul className="-m-4">
        <UpdateItem update={update} />
        {items.length === 0 && !update.available && <li className="px-4 py-8 text-center text-body text-muted">{t("Nothing has happened yet.")}</li>}
        {items.map((a) => (
          <li key={a.id} className={cx("flex gap-3 border-b border-line px-4 py-2.5", !a.read && "bg-subtle")}>
            <span className={cx("mt-1.5 size-1.5 shrink-0 rounded-full", a.read ? "bg-line" : "bg-info")} />
            <span className="min-w-0 flex-1">
              <span className="block text-body" data-selectable>
                {maskText(a.message)}
              </span>
              <span className="text-2xs text-muted">{relativeTime(a.created_at)}</span>
            </span>
          </li>
        ))}
      </ul>
    </Sheet>
  );
}

function UpdateItem({ update }: { update: UpdateState }) {
  const release = update.available;
  if (!release) return null;
  return (
    <li className="flex gap-3 border-b border-line bg-subtle px-4 py-3">
      <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-info" />
      <div className="flex min-w-0 flex-1 flex-col gap-3">
        <span className="flex items-center gap-2 text-body font-medium">
          {t("Update available")}
          <Badge tone="info">{release.version}</Badge>
        </span>
        {release.notes.map((section, i) => (
          <section key={i} className="flex flex-col gap-1.5">
            {section.title && <h3 className="text-2xs font-semibold tracking-wide text-muted uppercase">{HEADINGS[section.title] ?? section.title}</h3>}
            <ul className="flex flex-col gap-1">
              {section.items.map((item, j) => (
                <li key={j} className="flex gap-2 text-body" data-selectable>
                  <span className="mt-2 size-1 shrink-0 rounded-full bg-muted" />
                  <span>{item}</span>
                </li>
              ))}
            </ul>
          </section>
        ))}
        <div>
          <Button size="sm" variant="primary" icon={<Download className="size-3.5" />} loading={update.installing} onClick={update.install}>
            {t("Update now")}
          </Button>
        </div>
      </div>
    </li>
  );
}
