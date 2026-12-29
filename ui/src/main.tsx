import {EncoderWindow} from "./Encoder"
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/studio.css";
import { App } from "./App";

import "./Aqua.css"
import "./multi.css"
import "./Studio13.css"
import {applyTheme} from './theme'
import {observeWindow} from './liquid/windowState'
applyTheme()
if(!("__BRUMA_ENCODER__" in window))observeWindow()
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {"__BRUMA_ENCODER__" in window ? <EncoderWindow/> : <App />}
  </StrictMode>
);
