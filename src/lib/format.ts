import { addDays, isoDate, lang, t } from "@mid/ui";

function decimalInput(n: number): string {
  const s = String(n);
  return lang() === "de" ? s.replace(".", ",") : s;
}

export function hours(seconds: number): string {
  return `${Math.floor(seconds / 3600)}:${String(Math.floor((seconds % 3600) / 60)).padStart(2, "0")}`;
}

export const HOURS = "HUR";

export function quantityInput(n: number, unit: string | null | undefined): string {
  if (unit !== HOURS) return decimalInput(n);
  const minutes = Math.round(Math.abs(n) * 60);
  return `${n < 0 ? "-" : ""}${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`;
}

export function parseQuantity(s: string): number {
  const clock = s.trim().match(/^(-?)(\d+):(\d{1,2})$/);
  if (clock) return (clock[1] ? -1 : 1) * (Number(clock[2]) + Number(clock[3]) / 60);
  return Number(s.replace(",", ".")) || 0;
}

const REPEAT_MONTHS: Record<string, number> = { monthly_date: 1, monthly_last_day: 1, quarterly: 3, semi_annual: 6, annual: 12 };

export function nextRepeatDate(frequency: string, from: string, intervalDays: number): string {
  const months = REPEAT_MONTHS[frequency];
  if (!months) return addDays(from, frequency === "weekly" ? 7 : frequency === "biweekly" ? 14 : Math.max(1, intervalDays || 30));
  const [y, m, d] = from.split("-").map(Number);
  const last = new Date(y, m - 1 + months + 1, 0, 12).getDate();
  return isoDate(new Date(y, m - 1 + months, frequency === "monthly_last_day" ? last : Math.min(d, last), 12));
}

export const STATUS_LABELS: Record<string, string> = {
  draft: t("Draft"),
  unpaid: t("Outstanding"),
  overdue: t("Overdue"),
  paid: t("Paid"),
  canceled: t("Canceled"),
  scheduled: t("Scheduled"),
  refunded: t("Refunded"),
};

export const FREQUENCY_LABELS: Record<string, string> = {
  weekly: t("Weekly"),
  biweekly: t("Every 2 weeks"),
  monthly_date: t("Monthly"),
  monthly_last_day: t("Monthly on the last day"),
  quarterly: t("Quarterly"),
  semi_annual: t("Every 6 months"),
  annual: t("Yearly"),
  custom: t("Every X days"),
};
