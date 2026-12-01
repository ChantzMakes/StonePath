// M2 redesign step 3 acceptance, in a real browser against the dev bridge:
// import the generated fixture block (stonepath-model/tests/fixtures), check
// its size and units, pick the pocket floor in the view, put another face on
// top with "Pick top face", and undo it.
//
// The fixtures are written by `STONEPATH_WRITE_FIXTURES=1 cargo test -p
// stonepath-model --features step write_fixtures`. The STEP case runs only
// when the bridge was built with the `step` feature: start it first with
// `cargo run --manifest-path app/src-tauri/Cargo.toml --features "dev-bridge step"
// --bin stonepath-bridge` (Playwright reuses a running bridge); otherwise it skips.

import { expect, test, type Page } from "@playwright/test";
import { fileURLToPath } from "node:url";

const FIX = (name: string) => fileURLToPath(new URL(`../../stonepath-model/tests/fixtures/${name}`, import.meta.url));
const CORE = "/@fs/" + new URL("../../stonepath-core/tests/", import.meta.url).pathname.replace(/^\/+/, "");

// The fixture, in model coordinates: an 80 × 50 × 20 block with its bottom at
// Z 0; the lower pocket floor is 20..40 × 18..32 at Z 10 (area 280 mm²).
const SIZE = { x: 80, y: 50, z: 20 };
const FLOOR_AREA = 20 * 14;

async function open(page: Page) {
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__stonepath?.store);
  await page.evaluate(async (url) => {
    const p = await (await fetch(url)).json();
    (window as any).__stonepath.store.getState().load(p, null);
  }, `${CORE}fixtures/m1_plate.stonepath.json`);
}

/** File ▸ Import model… with `file`; answers the units question if asked. */
async function importModel(page: Page, file: string): Promise<string | null> {
  await page.getByRole("button", { name: "File" }).click();
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("menuitem", { name: /Import model/ }).click();
  await (await chooser).setFiles(FIX(file));
  if (/\.(stl|obj)$/.test(file)) await page.getByRole("button", { name: "Millimetres" }).click();
  // Done when the model is in the project, or an error toast shows.
  const done = await page.waitForFunction(
    (name) => {
      const s = (window as any).__stonepath.store.getState();
      if (s.project.models?.some((m: any) => m.name === name)) return "ok";
      const t = document.getElementById("toast");
      return t?.classList.contains("error") && t.textContent?.includes(name) ? t.textContent : null;
    },
    file,
    { timeout: 60_000 },
  );
  const r = await done.jsonValue();
  return r === "ok" ? null : (r as string);
}

const state = (page: Page) =>
  page.evaluate(() => {
    const s = (window as any).__stonepath.store.getState();
    return { models: s.project.models, setup: s.project.setups[0], picks: s.modelPicks };
  });

/** Click a setup-coordinate point in the view. */
async function clickAt(page: Page, p: { x: number; y: number; z: number }, modifiers: ("Shift" | "Control")[] = []) {
  await page.evaluate(() => (window as any).__stonepath.view.redraw());
  const at = await page.evaluate((q) => (window as any).__stonepath.view.toClient(q), p);
  expect(at).not.toBeNull();
  // `page.mouse.click` has no modifiers option: hold the keys.
  for (const k of modifiers) await page.keyboard.down(k);
  await page.mouse.click(at.x, at.y);
  for (const k of modifiers) await page.keyboard.up(k);
}

async function setView(page: Page, v: "top" | "front") {
  await page.evaluate((v) => (window as any).__stonepath.view.view(v), v);
}

/** Area of a picked face, from the loaded display mesh. */
const faceArea = (page: Page, model: number, face: number) =>
  page.evaluate(
    async ([model, face]) => {
      const { faceInfo } = await import("/src/models/mesh.ts");
      const e = (window as any).__stonepath.models.getState().entries[model];
      return faceInfo(e.mesh, face).area;
    },
    [model, face],
  );

/** The model's drawn transform in the view. */
const drawnMatrix = (page: Page, model: number) =>
  page.evaluate(async (id) => {
    const { pickingForTests } = await import("/src/viewport/Viewport.tsx");
    const o = pickingForTests.registry.models.get(id);
    o.mesh.updateWorldMatrix(true, false);
    return Array.from(o.mesh.matrixWorld.elements as number[]);
  }, model);

const near = (a: number[], b: number[]) => a.every((v, i) => Math.abs(v - b[i]) < 1e-6);

async function machineInSetup(page: Page, name: string) {
  await page.getByRole("treeitem", { name: /Setup 1/ }).first().click();
  await page.locator("select[id$=\"-model-choice\"]").selectOption({ label: name });
  await expect.poll(async () => (await state(page)).setup.placement?.model_id ?? null).not.toBeNull();
}

test("STL: imports at size, picks the pocket floor as one coplanar face, Pick top face undoes cleanly", async ({ page }) => {
  await open(page);
  expect(await importModel(page, "block.stl")).toBeNull();
  let s = await state(page);
  const m = s.models.find((x: any) => x.name === "block.stl");
  expect(m.units).toBe("mm");
  expect(m.units_assumed).toBe(true);
  for (const k of ["x", "y", "z"] as const) expect(Math.abs(m.bbox.max[k] - m.bbox.min[k] - SIZE[k])).toBeLessThanOrEqual(0.001);
  await expect(page.getByRole("treeitem", { name: /block\.stl/ })).toBeVisible();

  await machineInSetup(page, "block.stl");
  s = await state(page);
  // +Z up: the model top is at Z 0, so the floor (Z 10 of 20) is at Z −10.
  expect(s.setup.placement.model_box.max.z).toBe(0);
  expect(s.setup.stock.size.z).toBeCloseTo(SIZE.z, 6);

  // Pick the lower pocket floor from above.
  await setView(page, "top");
  await page.getByRole("button", { name: "Faces" }).click();
  await clickAt(page, { x: 30, y: 25, z: -10 });
  s = await state(page);
  expect(s.picks).toHaveLength(1);
  expect(s.picks[0].kind).toBe("face");
  expect(await faceArea(page, m.id, s.picks[0].id)).toBeCloseTo(FLOOR_AREA, 3);

  // Esc clears; Shift adds; Ctrl removes.
  await page.keyboard.press("Escape");
  expect((await state(page)).picks).toHaveLength(0);
  await clickAt(page, { x: 30, y: 25, z: -10 });
  await clickAt(page, { x: 5, y: 45, z: 0 }, ["Shift"]);
  expect((await state(page)).picks).toHaveLength(2);
  await clickAt(page, { x: 5, y: 45, z: 0 }, ["Control"]);
  expect((await state(page)).picks).toHaveLength(1);
  await page.keyboard.press("Escape");

  // Pick top face: the front face (−Y) goes on top.
  const before = await state(page);
  const matrixBefore = await drawnMatrix(page, m.id);
  await page.getByRole("button", { name: "Pick top face" }).click();
  await expect(page.locator(".sp-view-request")).toBeVisible();
  await setView(page, "front");
  await clickAt(page, { x: 40, y: 0, z: -12 });
  await expect.poll(async () => (await state(page)).setup.placement.orientation.type).toBe("Face");
  s = await state(page);
  expect(s.setup.stock.size.z).toBeCloseTo(SIZE.y, 6);
  expect(s.setup.placement.model_box.max.z).toBe(0);
  // The view draws the model with the new transform.
  expect(near(await drawnMatrix(page, m.id), s.setup.placement.transform)).toBe(true);
  // WCS follows the stock (top front-left corner).
  const wcs = await page.evaluate(async () => {
    const { wcsOrigin } = await import("/src/model.ts");
    return wcsOrigin((window as any).__stonepath.store.getState().project.setups[0]);
  });
  expect(wcs.z).toBeCloseTo(s.setup.stock.min_corner.z + s.setup.stock.size.z, 6);

  // One undo puts it all back.
  await page.keyboard.press("Control+z");
  s = await state(page);
  expect(JSON.stringify(s.setup)).toBe(JSON.stringify(before.setup));
  expect(near(await drawnMatrix(page, m.id), matrixBefore)).toBe(true);
});

test("STEP: the pocket floor is exactly one B-rep face", async ({ page }) => {
  await open(page);
  const err = await importModel(page, "block.step");
  test.skip(!!err && /without the `step` feature/.test(err), "The bridge was built without the step feature");
  expect(err).toBeNull();
  const s0 = await state(page);
  const m = s0.models.find((x: any) => x.name === "block.step");
  expect(m.kind).toBe("Brep");
  expect(m.units_assumed).toBe(false);
  for (const k of ["x", "y", "z"] as const) expect(Math.abs(m.bbox.max[k] - m.bbox.min[k] - SIZE[k])).toBeLessThanOrEqual(0.001);
  await machineInSetup(page, "block.step");
  await setView(page, "top");
  await page.getByRole("button", { name: "Faces" }).click();
  await clickAt(page, { x: 30, y: 25, z: -10 });
  const s = await state(page);
  expect(s.picks).toHaveLength(1);
  expect(await faceArea(page, m.id, s.picks[0].id)).toBeCloseTo(FLOOR_AREA, 2);
});
