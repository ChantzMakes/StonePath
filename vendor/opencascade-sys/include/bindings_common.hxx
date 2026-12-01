#pragma once
#include "rust/cxx.h"
#include <NCollection_List.hxx>
#include <memory>

// Generic template constructor
template <typename T, typename... Args> std::unique_ptr<T> construct_unique(Args... args) {
  return std::unique_ptr<T>(new T(args...));
}

// Type casting
template <typename T, typename U> inline U upcast(T src) { return src; }
template <typename T, typename U> inline const U &upcast_ref(const T &src) { return src; }

// Generic List
template <typename T> std::unique_ptr<std::vector<T>> list_to_vector(const NCollection_List<T> &list) {
  return std::unique_ptr<std::vector<T>>(new std::vector<T>(list.begin(), list.end()));
}

template <typename T> const T &handle_try_deref(const opencascade::handle<T> &handle) {
  if (handle.IsNull()) {
    throw std::runtime_error("null handle dereference");
  }
  return *handle;
}

// StonePath patch: with MSVC `Handle_X` is a class derived from `opencascade::handle<X>`, and
// the template above cannot be deduced from cxx's `const X &(*)(const Handle_X &)`.
template <typename H, typename = typename std::enable_if<!std::is_same<
                          H, opencascade::handle<typename H::element_type>>::value>::type>
const typename H::element_type &handle_try_deref(const H &handle) {
  return handle_try_deref(static_cast<const opencascade::handle<typename H::element_type> &>(handle));
}
