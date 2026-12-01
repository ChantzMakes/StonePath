// M2 redesign step 4 acceptance, in a real browser against the dev bridge:
// machining the fixture block from the model.
//
// - STL (always): Find features finds the stepped pocket (2 floors), the two
//   through holes and the outline; Create operation opens a filled-in form
//   with nothing invented; the Geometry tab's slot picks only faces and adds
//   a face with Shift; each op's eye hides its paths, selecting an op shows
//   only its paths and All paths shows them all; Simulate ▸ Compare with
//   model finds no gouges.
// - STEP (bridge built with `step`, else skipped): Replace model… with a
//   re-export whose faces are renumbered finds the pocket floor again by its
//   signature; with one whose pocket was deleted, the pocket shows Error
//   with what to do.
//
// Start a STEP bridge first with `cargo run --manifest-path
// app/src-tauri/Cargo.toml --features "dev-bridge step" --bin
// stonepath-bridge` (Playwright reuses a running bridge).

import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const FIX = (name: string) => fileURLToPath(new URL(`../../stonepath-model/tests/fixtures/${name}`, import.meta.url));

/** The step 4 project (block placed top up, top at Z 0) with no operations
 *  yet and its model read from `file`. */
async function open(page: Page, file: string) {
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__stonepath?.store);
  const p = JSON.parse(readFileSync(FIX("step4_block.stonepath.json"), "utf8"));
  p.setups[0].operations = [];
  Object.assign(p.models[0], { name: file, path: FIX(file), kind: file.endsWith(".stl") ? "Mesh" : "Brep" });
  await page.evaluate((p) => (window as any).__stonepath.store.getState().load(p, null), p);
  // Loaded, or failed (a bridge without STEP).
  const h = await page.waitForFunction(
    () => {
      const e = (window as any).__stonepath.models.getState().entries[1];
      return e && e.state !== "loading" ? (e.error ?? "ready") : null;
    },
    null,
    { timeout: 60_000 },
  );
  return (await h.jsonValue()) as string;
}

const project = (page: Page) => page.evaluate(() => (window as any).__stonepath.store.getState().project);
const ops = async (page: Page) => (await project(page)).setups[0].operations;

/** Plain values a user would type for blank fields. */
const TYPE: Record<string, string> = {
  max_stepdown: "2",
  stepover: "2.4",
  finishing_stepover: "0.3",
  ramp_size: "4",
  ramp_angle: "3",
  min_ramp_dia: "1",
  lead_size: "1",
  q: "4",
};

/** Fill every blank field of the open form and press Add operation. */
async function fillAndAdd(page: Page) {
  const form = page.locator(".sp-insp form.sp-form");
  for (let round = 0; round < 4; round++) {
    const blanks = await form.locator(".ss-field input.ss-input").evaluateAll((els) =>
      els.filter((e) => (e as HTMLInputElement).value.trim() === "").map((e) => e.closest(".ss-field")!.getAttribute("data-key")!),
    );
    if (!blanks.length) break;
    for (const k of blanks) await form.locator(`[data-key="${k}"] input`).fill(TYPE[k] ?? "1");
  }
  const before = (await ops(page)).length;
  await form.getByRole("button", { name: "Add operation" }).click();
  await expect.poll(async () => (await ops(page)).length).toBe(before + 1);
  return (await ops(page))[before];
}

async function findFeatures(page: Page, model: string) {
  await page.getByRole("treeitem", { name: new RegExp(model.replace(".", "\\.")) }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Find features…" }).click();
  return page.getByRole("dialog");
}

async function createFromFeature(page: Page, model: string, button: RegExp) {
  const d = await findFeatures(page, model);
  await d.getByRole("button", { name: button }).click();
  await expect(d).toBeHidden();
  // The selection is derived first, then the form opens.
  await expect(page.locator(".sp-insp form.sp-form").getByRole("button", { name: "Add operation" })).toBeVisible();
}

const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Click a setup-coordinate point in the view. */
async function clickAt(page: Page, p: { x: number; y: number; z: number }, modifiers: ("Shift" | "Control")[] = []) {
  await page.evaluate(() => (window as any).__stonepath.view.redraw());
  const at = await page.evaluate((q) => (window as any).__stonepath.view.toClient(q), p);
  for (const k of modifiers) await page.keyboard.down(k);
  await page.mouse.click(at.x, at.y);
  for (const k of modifiers) await page.keyboard.up(k);
}

test("STL: Find features, a pocket from its floor, slots, path visibility and Compare with model", async ({ page }) => {
  expect(await open(page, "block.stl")).toBe("ready");

  // Find features: suggestions only.
  const d = await findFeatures(page, "block.stl");
  await expect(d.getByText("Stepped pocket, 2 floors: Z −5.000 mm, Z −10.000 mm")).toBeVisible();
  await expect(d.getByText(/^2 holes Ø8\.000 mm \(2 through\), Z 0\.000 mm to −20\.000 · approximate \(mesh\)$/)).toBeVisible();
  await expect(d.getByText("Outline from above, 1 closed loop")).toBeVisible();
  await d.getByRole("button", { name: "Close" }).click();
  expect(await ops(page)).toHaveLength(0);

  // Create operation on the lower floor: the form shows the face, measures
  // the bottom from it, and leaves the machining values blank.
  await createFromFeature(page, "block.stl", /Pocket to floor 2 \(Z −10\.000 mm\)/);
  await expect(page.locator(".sp-insp .ss-chip").first()).toHaveText(/^Face \d+ · Z −10\.000 mm$/);
  await expect(page.locator('[data-key="depth_from"] select')).toHaveValue("Selection");
  await expect(page.locator('[data-key="stepover"] input')).toHaveValue("");
  const pocket = await fillAndAdd(page);
  expect(pocket.type).toBe("Pocket2D");
  expect(pocket.heights.bottom).toEqual({ from: "Selection", offset: 0 });
  expect(pocket.model_refs.map((r: any) => r.kind.type)).toEqual(["FaceArea"]);

  // Geometry tab: the slot limits picking to faces, says what to click, and
  // Shift+click adds the upper floor.
  await page.getByRole("tab", { name: "Geometry" }).click();
  await page.getByRole("button", { name: "Change in view" }).click();
  await expect(page.locator(".sp-view-request")).toContainText("Click the flat floor face");
  const view = () => page.evaluate(() => {
    const v = (window as any).__stonepath.viewState.getState();
    return { filter: v.filter, keep: !!v.request?.keep };
  });
  expect(await view()).toEqual({ filter: "faces", keep: true });
  await page.evaluate(() => (window as any).__stonepath.view.view("top"));
  await clickAt(page, { x: 15, y: 35, z: -5 }, ["Shift"]);
  await expect(page.locator(".sp-slot.is-active .ss-chip")).toHaveCount(2);
  await expect(page.locator(".sp-slot.is-active .ss-chip").nth(1)).toHaveText(/Z −5\.000 mm/);
  await page.keyboard.press("Escape");
  await expect(page.locator(".sp-slot.is-active")).toHaveCount(0);
  // Back to the lower floor only.
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await ops(page))[0].model_refs[0].ids.length).toBe(1);

  // A drill on both holes and a contour on the outline, the same way.
  await createFromFeature(page, "block.stl", /Drill 2 × Ø8\.000/);
  await expect(page.locator('[data-key="depth_from"] select')).toHaveValue("HoleBottom");
  const drill = await fillAndAdd(page);
  expect(drill.model_refs[0].holes).toHaveLength(2);
  await createFromFeature(page, "block.stl", /Contour the outline/);
  const contour = await fillAndAdd(page);
  expect(contour.model_refs[0].kind.type).toBe("Silhouette");
  expect(contour.heights.bottom).toEqual({ from: "ModelBottom", offset: 0 });

  // Nothing generated by itself; then generate.
  await expect(page.getByRole("treeitem", { name: /Needs regenerating/ }).first()).toBeVisible();
  await page.locator('button[title="Generate Setup 1 (Ctrl+G)"]').click();
  await expect.poll(async () => page.evaluate(() => (window as any).__stonepath.store.getState().output?.gcode?.length ?? 0), { timeout: 60_000 }).toBeGreaterThan(0);

  // Path visibility: the drill's eye hides its paths; selecting the pocket
  // shows only its paths; All paths shows the rest again.
  const visibleOps = () =>
    page.evaluate(async () => {
      const g = (window as any).__stonepathRegistry.content?.getObjectByName("toolpaths");
      const on = new Set<number>();
      g?.children.forEach((o: any) => o.visible && on.add(o.userData.opId));
      return [...on].sort();
    });
  const ids = (await ops(page)).map((o: any) => o.id);
  await page.getByRole("treeitem", { name: new RegExp(`2\\. ${esc(drill.name)}`) }).locator('button[title^="Hide the toolpaths"]').click();
  await page.getByRole("treeitem").first().click();
  await expect.poll(visibleOps).toEqual([ids[0], ids[2]].sort());
  await page.getByRole("treeitem", { name: new RegExp(`1\\. ${esc(pocket.name)}`) }).click();
  await expect.poll(visibleOps).toEqual([ids[0]]);
  await page.getByRole("checkbox", { name: "All paths" }).click();
  await expect.poll(visibleOps).toEqual([ids[0], ids[2]].sort());
  await page.getByRole("checkbox", { name: "All paths" }).click();

  // Simulate to the end and compare with the model: no gouges.
  await page.getByRole("treeitem").first().click();
  await page.locator(".sp-view-toolbar").getByRole("button", { name: "Simulate" }).click();
  await page.locator("#sim-bar").getByRole("button", { name: "⏭" }).click();
  await expect(page.locator("#sim-bar .sim-time")).toHaveText(/^(.+) \/ \1$/, { timeout: 60_000 });
  await page.locator("#sim-bar").getByRole("button", { name: "Compare with model" }).click();
  const legend = page.getByRole("group", { name: "Stock against the model" });
  await expect(legend).toBeVisible();
  await expect(legend).toContainText("Gouges: none");
  await expect(legend).toContainText(/Leftover: \d+ cells, up to/);
});

test("STEP: Replace model finds the renumbered floor, and a deleted pocket shows Error", async ({ page }) => {
  const loaded = await open(page, "block.step");
  test.skip(/without the `step` feature/.test(loaded), "The bridge was built without the step feature");
  expect(loaded).toBe("ready");
  await createFromFeature(page, "block.step", /Pocket to floor 2/);
  const pocket = await fillAndAdd(page);
  const face = pocket.model_refs[0].ids[0];

  const replace = async (file: string) => {
    await page.getByRole("treeitem", { name: /block\.step|block_/ }).first().click({ button: "right" });
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: "Replace model…" }).click();
    await (await chooser).setFiles(FIX(file));
    await expect.poll(async () => (await project(page)).models[0].name, { timeout: 60_000 }).toBe(file);
  };

  // A re-export with the faces numbered differently: found by signature.
  await replace("block_renumbered.step");
  let op = (await ops(page))[0];
  expect(op.model_refs[0].missing ?? null).toBeNull();
  expect(op.model_refs[0].ids[0]).not.toBe(face);
  await expect(page.getByRole("treeitem", { name: /Needs regenerating/ })).toBeVisible();

  // The pocket deleted from the part: Error, with what to do.
  await replace("block_no_pocket.step");
  op = (await ops(page))[0];
  const msg = "Pocket floor no longer found in block_no_pocket.step. Reselect the face.";
  expect(op.model_refs[0].missing).toBe(msg);
  await expect(page.getByRole("treeitem", { name: /Error/ })).toBeVisible();
  await page.getByRole("treeitem", { name: new RegExp(`1\\. ${esc(pocket.name)}`) }).click();
  await expect(page.locator(".sp-insp .sp-error").first()).toHaveText(msg);

  // One undo brings the renumbered file and the found floor back.
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await project(page)).models[0].name).toBe("block_renumbered.step");
  expect((await ops(page))[0].model_refs[0].missing ?? null).toBeNull();
});
