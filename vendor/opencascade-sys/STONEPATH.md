# opencascade-sys 0.3.0, vendored and patched

Copied unchanged from crates.io (LGPL-2.1, https://github.com/bschwind/opencascade-rs)
except for these changes. First, in `include/*.hxx`:

    new opencascade::handle<X>(...)   →   new Handle_X(...)

With MSVC (`_MSC_VER >= 1800`) OCCT 7.8 defines `Handle_X` as a class derived from
`opencascade::handle<X>` rather than as a typedef (`Standard_Handle.hxx`), so returning
`std::unique_ptr<Handle_X>` built from `new opencascade::handle<X>` fails with C2440.
`Handle_X` has converting constructors from both a handle and a raw pointer, so the
patched form compiles with every compiler.

Second, three overloaded OCCT methods that take a handle,
`BRepLib_ToolTriangulatedShape::ComputeNormals`, `BRepOffsetAPI_MakePipeShell::SetLaw` and
`ShapeAnalysis_FreeBounds::ConnectEdgesToWires`:
with `Handle_X` a distinct class no overload matches the signature cxx asks for. Each gets
a C++ wrapper (in its `include/*.hxx`) that the bridge
binds, and an inherent `impl` keeps the original Rust name, so the `opencascade` crate is
unchanged. And `DynamicType` (unused here) returns an owned `Handle_Standard_Type`: as a
reference it would bind to a temporary on MSVC.
`handle_try_deref` (`include/bindings_common.hxx`) gains an overload for `Handle_X`, and
`GCE2d_MakeSegment_point_point` takes `.Value()`, since `Handle_X`'s template constructors
cannot see through a conversion operator.
`build.rs` also links `advapi32` on Windows: the static OCCT libraries call the registry and
process-token APIs (`OSD_File`, `OSD_Process`, `OSD_signal`).

Both workspaces point at this copy through `[patch.crates-io]` (decision D53).
Drop it once an upstream release fixes MSVC.
