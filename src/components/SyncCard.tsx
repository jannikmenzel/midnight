import { useEffect, useState } from "react";
import { api, errorMessage, type SyncMode } from "../lib/api";
import { relativeTime } from "../lib/format";
import { t } from "../lib/i18n";
import { doneMessage, loadSyncInfo, setSyncInfo, syncNow, useSyncStatus } from "../lib/sync";
import { Badge, Button, Card, CardBody, ErrorNote, Field, Input, useToast } from "./ui";

export function SyncCard() {
  const toast = useToast();
  const { info, running, conflict, error } = useSyncStatus();
  const [url, setUrl] = useState("");
  const [user, setUser] = useState("");
  const [password, setPassword] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!info) loadSyncInfo();
  }, []);

  useEffect(() => {
    if (!info) return;
    setUrl(info.url);
    setUser(info.user);
  }, [info?.url, info?.user]);

  if (!info)
    return error ? (
      <Card title={t("Sync")}>
        <CardBody>
          <ErrorNote message={error} />
        </CardBody>
      </Card>
    ) : null;
  const dirty = url.trim().replace(/\/+$/, "") !== info.url || user.trim() !== info.user || password !== "";

  const save = async () => {
    setSaving(true);
    try {
      setSyncInfo(await api.saveSyncSettings({ url, user, password: password || null }));
      setPassword("");
      toast.success(t("Saved"));
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const run = async (mode: SyncMode) => {
    const outcome = await syncNow(mode);
    const done = outcome && doneMessage(outcome);
    if (done) toast.success(done);
  };

  return (
    <Card
      title={t("Sync")}
      actions={
        conflict ? (
          <Badge tone="warn">{t("Conflict")}</Badge>
        ) : (
          info.synced_at && <Badge>{t("Synced {time}", { time: relativeTime(info.synced_at) })}</Badge>
        )
      }
    >
      <CardBody>
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <Field label={t("Folder address")} className="md:col-span-2">
            <Input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              inputMode="url"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
            />
          </Field>
          <Field label={t("User")}>
            <Input value={user} onChange={(e) => setUser(e.target.value)} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
          </Field>
          <Field label={t("Password")}>
            <Input type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder={info.has_password ? t("Saved") : ""} />
          </Field>
        </div>
        {error && <ErrorNote message={error} />}
        <div className="flex flex-wrap gap-2">
          {dirty && (
            <Button variant="primary" loading={saving} onClick={save}>
              {t("Save")}
            </Button>
          )}
          <Button loading={running} disabled={!info.configured || dirty} onClick={() => run("auto")}>
            {t("Sync now")}
          </Button>
        </div>
      </CardBody>
    </Card>
  );
}
