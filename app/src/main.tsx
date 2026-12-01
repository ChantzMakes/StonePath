// App entry: theme, fonts, then the shell (or, in dev builds only, the
// component gallery at /gallery).

import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/space-grotesk/500.css";
import "@fontsource/space-grotesk/600.css";
import "@fontsource/space-grotesk/700.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "./theme/stonesender/tokens.css";
import "./theme/stonesender/components/bundle.css";
import "./theme/stonepath.css";
import "./legacy.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { installModelLoading } from "./models/importer";
import { installAutoGenerate } from "./project/generate";
import { Shell } from "./shell/Shell";
import { applyTheme, useShell } from "./shell/store";

applyTheme(useShell.getState().theme);
const root = createRoot(document.getElementById("root")!);

async function start() {
  if (import.meta.env.DEV && location.pathname.replace(/\/$/, "") === "/gallery") {
    const { Gallery } = await import("./gallery/Gallery");
    document.title = "Components — StonePath";
    root.render(
      <StrictMode>
        <Gallery />
      </StrictMode>,
    );
    return;
  }
  const startLegacy = async () => {
    const legacy = await import("./legacy");
    legacy.startLegacy().catch(legacy.legacyStartFailed);
  };
  installAutoGenerate();
  installModelLoading();
  root.render(
    <StrictMode>
      <Shell onReady={() => void startLegacy()} />
    </StrictMode>,
  );
}

void start();
