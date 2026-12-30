import { invoke as raw } from "@tauri-apps/api/core";
import { ordered } from "./order";

export const invoke = ordered(raw);
