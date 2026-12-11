import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/studio.css";
import { App } from "./App";

import "./Aqua.css"
import {applyTheme} from './theme'
applyTheme()
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>
);
