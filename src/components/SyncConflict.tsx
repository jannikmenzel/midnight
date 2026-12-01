import { useEffect, useState } from "react";
import type { SyncMode } from "../lib/api";
import { t } from "../lib/i18n";
import { doneMessage, syncError, syncNow, useSyncStatus } from "../lib/sync";
import { Button, Dialog, useToast } from "./ui";

export function SyncConflict() {
  const toast = useToast();
  const { conflict, running } = useSyncStatus();
  const [dismissed, setDismissed] = useState(false);

  useEffect(() => {
    if (conflict) setDismissed(false);
  }, [conflict]);

  const choose = async (mode: SyncMode) => {
    const outcome = await syncNow(mode);
    const done = outcome && doneMessage(outcome);
    if (done) toast.success(done);
    else if (!outcome) toast.error(syncError() ?? t("Sync failed"));
  };

  return (
    <Dialog
      open={conflict && !dismissed}
      onClose={() => setDismissed(true)}
      title={t("Sync conflict")}
      footer={
        <>
          <Button className="max-md:flex-1" disabled={running} onClick={() => choose("keep_local")}>
            {t("This device")}
          </Button>
          <Button variant="primary" className="max-md:flex-1" disabled={running} onClick={() => choose("keep_remote")}>
            {t("Server")}
          </Button>
        </>
      }
    >
      <p className="text-body text-fg/70">{t("Which version do you want to keep?")}</p>
    </Dialog>
  );
}
