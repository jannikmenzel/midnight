import { Badge } from "@mid/ui";
import { STATUS_LABELS } from "../lib/format";

type Tone = "neutral" | "pos" | "neg" | "warn" | "info";

const STATUS_TONES: Record<string, Tone> = {
  draft: "neutral",
  unpaid: "info",
  overdue: "neg",
  paid: "pos",
  canceled: "neutral",
  scheduled: "warn",
  refunded: "warn",
};

export function StatusBadge({ status }: { status: string }) {
  return <Badge tone={STATUS_TONES[status] ?? "neutral"}>{STATUS_LABELS[status] ?? status}</Badge>;
}
