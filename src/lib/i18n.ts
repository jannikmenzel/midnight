import { registerMessages, setAppName } from "@mid/ui";
import { de } from "./i18n.de";

export const APP_NAME = "Midnight";

export type MessageKey = keyof typeof de;

setAppName(APP_NAME);
registerMessages(de);
