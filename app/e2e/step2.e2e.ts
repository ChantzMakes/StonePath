// M2 redesign step 2 acceptance, in a real browser against the dev bridge.
// Fixtures load through the dev-only handle `window.__stonepath` (legacy.ts)
// and Vite's /@fs route (vite.config.ts allows ..).

import { expect, test, type Page } from "@playwright/test";

const CORE = "/@fs/" + new URL("../../stonepath-core/tests/", import.meta.url).pathname.replace(/^\/+/, "");

async function open(page: Page, fixture: string) {
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__stonepath?.store);
  await page.evaluate(async (url) => {
    const p = await (await fetch(url)).json();
    (window as any).__stonepath.store.getState().load(p, null);
  }, `${CORE}fixtures/${fixture}`);
}

/** Wait until no job runs and the setup on screen has output. */
async function idle(page: Page, timeout = 90_000) {
  await page.waitForFunction(
    () => {
      const s = (window as any).__stonepath.store.getState();
      return !s.job && !!s.output;
    },
    null,
    { timeout },
  );
}

test("M1 fixture generates and posts the golden G-code byte for byte", async ({ page }) => {
  await open(page, "m1_plate.stonepath.json");
  await page.getByRole("button", { name: /^Generate/ }).click();
  await idle(page);
  await expect(page.getByRole("treeitem", { name: /2\. Outline/ })).toContainText("Up to date");
  const same = await page.evaluate(async (url) => {
    const golden = (await (await fetch(url)).text()).replace(/\r\n/g, "\n");
    return (window as any).__stonepath.store.getState().output?.gcode === golden;
  }, `${CORE}golden/m1_plate.nc`);
  expect(same).toBe(true);
});

test("generating 5 operations keeps frames flowing, and cancel changes nothing", async ({ page }) => {
  await open(page, "m6_adaptive.stonepath.json");
  // Five operations: the adaptive and four copies, each with its own
  // stepdown (random per run) so none comes from the generator's cache.
  await page.evaluate(async () => {
    const { duplicateOps, editOp } = await import("/src/project/commands.ts");
    const st = (window as any).__stonepath.store;
    for (let i = 0; i < 4; i++) {
      const id = st.getState().project.setups[0].operations[0].id;
      st.getState().exec("Duplicate", (p: any) => duplicateOps(p, [id]).project);
    }
    const salt = Math.random() * 0.01;
    st.getState().project.setups[0].operations.forEach((op: any, i: number) => {
      const max_stepdown = op.passes.max_stepdown - i * 0.1 - salt;
      st.getState().exec("Edit", (p: any) => editOp(p, op.id, { ...op, passes: { ...op.passes, max_stepdown } }));
    });
  });

  // Frame times while all five generate.
  await page.evaluate(() => {
    const w = window as any;
    w.__frames = [];
    let last = performance.now();
    const tick = (t: number) => {
      w.__frames.push(t - last);
      last = t;
      if (!w.__stopFrames) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.getByRole("button", { name: /^Generate/ }).click();
  await expect(page.getByText(/Generating \d of 5/)).toBeVisible();
  await idle(page);
  const frames: number[] = await page.evaluate(() => {
    (window as any).__stopFrames = true;
    return (window as any).__frames.slice(1);
  });
  frames.sort((a, b) => a - b);
  const p95 = frames[Math.floor(frames.length * 0.95)];
  console.log(`${frames.length} frames while generating: p95 ${p95.toFixed(1)} ms, max ${frames.at(-1)!.toFixed(1)} ms`);
  expect(frames.length).toBeGreaterThan(30);
  expect(p95, `95th percentile frame time ${p95.toFixed(1)} ms`).toBeLessThan(50);
  expect(frames.at(-1)!, "no frame longer than 200 ms").toBeLessThan(200);

  // Edit, regenerate, cancel after the first operation: output and statuses stay as they were.
  const before = await page.evaluate(() => {
    const s = (window as any).__stonepath.store.getState();
    return JSON.stringify([s.output?.gcode, s.gen]);
  });
  await page.evaluate(async () => {
    const { editOp } = await import("/src/project/commands.ts");
    const st = (window as any).__stonepath.store;
    for (const op of st.getState().project.setups[0].operations)
      st.getState().exec("Edit", (p: any) => editOp(p, op.id, { ...op, passes: { ...op.passes, max_stepdown: op.passes.max_stepdown / 2 } }));
  });
  await page.getByRole("button", { name: /^Generate/ }).click();
  await expect(page.getByText(/Generating 2 of 5/)).toBeVisible({ timeout: 60_000 });
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByText(/cancelled/i)).toBeVisible({ timeout: 60_000 });
  const after = await page.evaluate(() => {
    const s = (window as any).__stonepath.store.getState();
    return JSON.stringify([s.output?.gcode, s.gen]);
  });
  expect(after).toBe(before);
});

test("a stepdown edit marks one operation; Ctrl+Z restores it", async ({ page }) => {
  await open(page, "m3_part.stonepath.json");
  await page.getByRole("button", { name: /^Generate/ }).click();
  await idle(page);
  await expect(page.getByRole("treeitem", { name: /1\. Face top/ })).toContainText("Up to date");
  await page.getByRole("treeitem", { name: /2\. Pocket/ }).click();
  await page.getByRole("tab", { name: "Passes" }).click();
  const stepdown = page.getByLabel("Max stepdown");
  await stepdown.fill(String(Number(await stepdown.inputValue()) / 2));
  await stepdown.press("Enter");
  await expect(page.getByRole("treeitem", { name: /2\. Pocket/ })).toContainText("Needs regenerating");
  for (const name of [/1\. Face/, /3\. Holes/, /4\. Outline/])
    await expect(page.getByRole("treeitem", { name })).toContainText("Up to date");
  // Ctrl+Z in a text field undoes typing; from the tree it undoes the edit.
  await page.getByRole("treeitem", { name: /2\. Pocket/ }).focus();
  await page.keyboard.press("Control+z");
  await expect(page.getByRole("treeitem", { name: /2\. Pocket/ })).toContainText("Up to date");
});
