# StonePath release notes

What changed in each version, for people using StonePath. The release workflow shows the
section for the version being released on its download page and in the app's update
dialog. Developer detail is in CHANGELOG.md.

## 0.1.0

The first release with installers.

- Draw toolpaths from DXF drawings: contour, pocket, adaptive clearing, drill, bore,
  slot, trace, engrave, chamfer and face.
- Import 3D models (STEP, STL, OBJ, 3MF), place them on the stock, and pick faces, holes
  and outlines to machine. Find features suggests operations for pockets, holes and the
  outline.
- Simulate the cut and compare the result with the model: leftover material and gouges
  are shown and counted.
- G-code for GRBL, including the StoneSender flavour with tool changes.
- StonePath now updates itself: it checks for a new version when it starts, and
  File ▸ Check for updates… checks by hand.
