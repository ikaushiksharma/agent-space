import { createRoot } from "react-dom/client";

import { applyAppearance, savedAppearance } from "./appearance";
import { App } from "./App";
import "./style.css";

applyAppearance(savedAppearance()).catch(console.error);

const root = document.getElementById("root");
if (root) createRoot(root).render(<App />);
