// Viewport colours: every one is a design token (a CSS variable on <html>),
// read when drawn and again when the theme changes, so the view follows
// Dark and Light. Nothing here hard-codes a colour.

import * as THREE from "three";
import type { MoveKind } from "../model";

/** Token per move kind. Non-cutting moves are dashed `line-strong`, cutting
 *  moves `ink-muted`; entries (plunge, ramp) and leads get the state colours
 *  so they stand out. The legend names each kind, so colour is never the
 *  only cue. */
export const KIND_TOKENS: Record<MoveKind, string> = {
  Rapid: "line-strong",
  Retract: "line-strong",
  Plunge: "hold",
  Ramp: "hold",
  LeadIn: "run",
  Feed: "ink-muted",
  LeadOut: "run",
  Dwell: "ink",
};

export const TOKENS = {
  background: "surface-sunken",
  model: "ink-muted",
  modelEdge: "line",
  hover: "brand-soft",
  selected: "brand",
  stock: "line-strong",
  profile: "ink",
  pathSelected: "brand",
  moveMark: "ink",
  tool: "brand",
  simTop: "ink-muted",
  simDeep: "brand",
  simWall: "line-strong",
  /** Simulate ▸ Compare with model: stock left above the model, cuts below
   *  it, and cells that match. The legend names each (colour never alone). */
  leftover: "hold",
  gouge: "alarm",
  matches: "run",
} as const;

/** A design token's colour in the current theme. */
export function tokenColor(token: string): THREE.Color {
  const v = typeof document === "undefined" ? "" : getComputedStyle(document.documentElement).getPropertyValue(`--${token}`).trim();
  return new THREE.Color(v || "gray");
}

/** A token's CSS value, for canvas drawing. */
export function tokenCss(token: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(`--${token}`).trim() || "gray";
}
