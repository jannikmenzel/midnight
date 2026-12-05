import "./lib/i18n";
import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { MomentProvider, ToastProvider, dismissSplash, trackKeyboard } from "@mid/ui";
import App from "./App";
import MenuBarPanel from "./components/MenuBarPanel";
import "./styles.css";

trackKeyboard();

const isPanel = getCurrentWindow().label === "menubar";
if (isPanel) {
  document.documentElement.classList.add("menubar-panel");
  dismissSplash(true);
}

const render = () =>
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      {isPanel ? (
        <MenuBarPanel />
      ) : (
        <ToastProvider>
          <MomentProvider>
            <App />
          </MomentProvider>
        </ToastProvider>
      )}
    </React.StrictMode>,
  );

Promise.race([document.fonts.load('1em "Hedvig Letters Serif"'), new Promise((resolve) => setTimeout(resolve, 400))])
  .catch(() => {})
  .then(render);
