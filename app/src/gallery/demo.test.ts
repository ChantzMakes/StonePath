import { expect, it } from "vitest";
import { demoProject } from "./ProjectSections";

it("the gallery's demo project builds without form errors", () => {
  const p = demoProject();
  expect(p.setups[0].operations.map((o) => o.type)).toEqual(["Face", "Pocket2D", "Contour2D"]);
  expect(p.setups[0].wcs_origin).toBe("StockTopFrontLeft");
});
