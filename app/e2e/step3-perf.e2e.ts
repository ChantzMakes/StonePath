// M2 redesign step 3 performance target: a 1-million-triangle mesh orbits
// at 60 fps. Runs on the machine's own GPU (Chromium's default headless
// WebGL is software, SwiftShader, which says nothing about real graphics).
// The mesh is made in the page (a wavy 709 × 709 grid, every triangle its
// own face, as a curved STL imports), then orbited with the middle mouse
// button through the real controls while frames are timed.

import { chromium, expect, test } from "@playwright/test";

const GPU_ARGS = ["--enable-gpu", "--use-angle=d3d11", "--ignore-gpu-blocklist"];

test("a 1M-triangle mesh orbits at 60 fps", async () => {
  const browser = await chromium.launch({ args: GPU_ARGS });
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  try {
    await page.goto("http://localhost:5173/");
    await page.waitForFunction(() => !!(window as any).__stonepath?.store);
    const renderer = await page.evaluate(() => {
      const gl = document.createElement("canvas").getContext("webgl2")!;
      const ext = gl.getExtension("WEBGL_debug_renderer_info");
      return String(ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER));
    });
    console.log(`renderer: ${renderer}`);
    test.skip(/SwiftShader/i.test(renderer), "No GPU: Chromium fell back to software WebGL");

    const triangles = await page.evaluate(async () => {
      const N = 709; // grid points per side: 2 × 708² = 1,002,528 triangles
      const S = 0.25; // mm between grid points
      const z = (i: number, j: number) => 2 * Math.sin(i * 0.05) * Math.cos(j * 0.04);
      const nt = 2 * (N - 1) * (N - 1);
      const nv = nt * 3;
      const buf = new ArrayBuffer(24 + 4 * (nv * 6 + nt * 4));
      new Uint8Array(buf, 0, 4).set([83, 80, 77, 49]); // "SPM1"
      new Uint32Array(buf, 4, 5).set([nv, nt, 0, nt, 0]);
      const pos = new Float32Array(buf, 24, nv * 3);
      const nor = new Float32Array(buf, 24 + nv * 12, nv * 3);
      const idx = new Uint32Array(buf, 24 + nv * 24, nt * 3);
      const face = new Uint32Array(buf, 24 + nv * 24 + nt * 12, nt);
      let t = 0;
      const put = (a: number[], b: number[], c: number[]) => {
        const ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2];
        const vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
        let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
        const l = Math.hypot(nx, ny, nz) || 1;
        nx /= l; ny /= l; nz /= l;
        [a, b, c].forEach((p, k) => {
          const v = t * 3 + k;
          pos.set(p, v * 3);
          nor.set([nx, ny, nz], v * 3);
          idx[v] = v;
        });
        face[t] = t;
        t++;
      };
      const P = (i: number, j: number) => [i * S, j * S, z(i, j)];
      for (let i = 0; i + 1 < N; i++)
        for (let j = 0; j + 1 < N; j++) {
          put(P(i, j), P(i + 1, j), P(i + 1, j + 1));
          put(P(i, j), P(i + 1, j + 1), P(i, j + 1));
        }
      const { decodeMesh } = await import("/src/models/mesh.ts");
      const { addModel } = await import("/src/project/commands.ts");
      const w = window as any;
      const mesh = decodeMesh(buf);
      const L = (N - 1) * S;
      const ref = {
        name: "terrain-1M.stl", path: "terrain-1M.stl", hash: "perf", kind: "Mesh", units: "mm", units_assumed: true,
        bbox: { min: { x: 0, y: 0, z: -2 }, max: { x: L, y: L, z: 2 } }, visible: true,
      };
      w.__stonepath.models.getState().set(1, { state: "ready", path: ref.path, mesh, hash: ref.hash });
      w.__stonepath.store.getState().exec("Import terrain", (p: any) => addModel(p, ref).project);
      return nt;
    });
    expect(triangles).toBeGreaterThanOrEqual(1_000_000);

    // Wait until the viewport has the model (its BVH is built), then frame it.
    await page.waitForFunction(async () => {
      const { pickingForTests } = await import("/src/viewport/Viewport.tsx");
      return pickingForTests.registry.models.size === 1;
    }, null, { timeout: 60_000 });
    await page.evaluate(() => (window as any).__stonepath.view.view("iso"));
    await page.waitForTimeout(500);

    // Orbit with the middle button for about 3 s, timing frames.
    const box = (await page.locator(".sp-viewport-inner canvas").boundingBox())!;
    const cx = box.x + box.width / 2;
    const cy = box.y + box.height / 2;
    await page.evaluate(async () => {
      const { pickingForTests } = await import("/src/viewport/Viewport.tsx");
      const w = window as any;
      w.__perf = { dts: [] as number[], frames0: pickingForTests.registry.gl!.info.render.frame, on: true };
      let last = performance.now();
      const tick = (now: number) => {
        w.__perf.dts.push(now - last);
        last = now;
        if (w.__perf.on) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
    const t0 = Date.now();
    await page.mouse.move(cx, cy);
    await page.mouse.down({ button: "middle" });
    let dir = 1;
    while (Date.now() - t0 < 3000) {
      await page.mouse.move(cx + dir * 200, cy + dir * 40, { steps: 40 });
      dir = -dir;
    }
    await page.mouse.up({ button: "middle" });
    const r = await page.evaluate(async () => {
      const { pickingForTests } = await import("/src/viewport/Viewport.tsx");
      const w = window as any;
      w.__perf.on = false;
      const dts = (w.__perf.dts as number[]).slice(5).sort((a, b) => a - b);
      const sum = dts.reduce((a, b) => a + b, 0);
      return {
        frames: dts.length,
        rendered: pickingForTests.registry.gl!.info.render.frame - w.__perf.frames0,
        seconds: sum / 1000,
        p50: dts[Math.floor(dts.length * 0.5)],
        p95: dts[Math.floor(dts.length * 0.95)],
        max: dts[dts.length - 1],
      };
    });
    const fps = r.frames / r.seconds;
    console.log(
      `1,002,528 triangles: ${r.frames} frames in ${r.seconds.toFixed(2)} s (${fps.toFixed(1)} fps), ${r.rendered} rendered; ` +
        `frame p50 ${r.p50.toFixed(1)} ms, p95 ${r.p95.toFixed(1)} ms, max ${r.max.toFixed(1)} ms`,
    );
    // 60 fps: the 95th percentile frame within one 60 Hz interval (+10 % for timer jitter).
    expect(r.rendered).toBeGreaterThan(r.frames * 0.5);
    expect(r.p95).toBeLessThanOrEqual(18.4);
  } finally {
    await browser.close();
  }
});
