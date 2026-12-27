import { createRoot } from "react-dom/client";

import { applyAppearance, savedAppearance } from "./appearance";
import { App } from "./App";
import { isOnTopSaved, keepOnTop } from "./onTop";
import { hideText, isTextHidden } from "./privacy";
import "./style.css";

applyAppearance(savedAppearance()).catch(console.error);
// Before anything is listed, so no notification shows text by mistake.
hideText(isTextHidden()).catch(console.error);
if (isOnTopSaved()) keepOnTop(true).catch(console.error);

const root = document.getElementById("root");
if (root) createRoot(root).render(<App />);
