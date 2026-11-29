// Writes src/theme/stonesender/tokens.css from tokens.json.
// Run with `npm run tokens` (Node runs TypeScript directly).
import { readFileSync, writeFileSync } from "node:fs";
import { tokensCss } from "../src/theme/tokens.ts";

const dir = new URL("../src/theme/stonesender/", import.meta.url);
const tokens = JSON.parse(readFileSync(new URL("tokens.json", dir), "utf8"));
writeFileSync(new URL("tokens.css", dir), tokensCss(tokens));
console.log("wrote src/theme/stonesender/tokens.css");
