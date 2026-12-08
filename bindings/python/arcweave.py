"""Zero-dependency Python ctypes bindings for the ArcWeave C-ABI (`arcweave-ffi`).

Build the native library first with:
    cargo build -p arcweave-ffi --release

Example:
    from arcweave import ArcWeave

    aw = ArcWeave()
    print("ArcWeave:", aw.version())
    print("Generators:", [g["id"] for g in aw.list_generators()])
"""

from __future__ import annotations

import ctypes
import json
import os
import sys
from pathlib import Path
from typing import Any, Mapping, Sequence


class ArcWeaveBuffer(ctypes.Structure):
    """Mirrors `ArcWeaveBuffer` in `crates/adapter-ffi/src/lib.rs`."""

    _fields_ = [
        ("ptr", ctypes.c_void_p),
        ("len", ctypes.c_size_t),
        ("error_code", ctypes.c_int32),
    ]


class ArcWeaveError(RuntimeError):
    """Raised when `arcweave-ffi` returns a non-zero `error_code`."""

    def __init__(self, error_code: int, message: str) -> None:
        super().__init__(f"ArcWeave FFI error ({error_code}): {message}")
        self.error_code = error_code


def _platform_lib_names() -> tuple[str, ...]:
    if sys.platform.startswith("win"):
        return ("arcweave_ffi.dll",)
    if sys.platform == "darwin":
        return ("libarcweave_ffi.dylib",)
    return ("libarcweave_ffi.so",)


def find_arcweave_ffi_library(lib_path: str | os.PathLike[str] | None = None) -> Path:
    """Locate the compiled `arcweave-ffi` shared library."""
    if lib_path is not None:
        candidate = Path(lib_path)
        if not candidate.is_file():
            raise FileNotFoundError(f"ArcWeave FFI library not found at '{candidate}'")
        return candidate

    env_path = os.environ.get("ARCWEAVE_FFI_LIB")
    if env_path:
        candidate = Path(env_path)
        if not candidate.is_file():
            raise FileNotFoundError(
                f"ARCWEAVE_FFI_LIB points to '{candidate}', which does not exist"
            )
        return candidate

    repo_root = Path(__file__).resolve().parents[2]
    names = _platform_lib_names()
    search_dirs = [
        repo_root / "target" / "release",
        repo_root / "target" / "debug",
        Path(__file__).resolve().parent,
        Path.cwd(),
    ]
    for directory in search_dirs:
        for name in names:
            candidate = directory / name
            if candidate.is_file():
                return candidate

    checked = ", ".join(str(d / n) for d in search_dirs for n in names)
    raise FileNotFoundError(
        "Could not locate the compiled arcweave-ffi library "
        f"(checked: {checked}). Build it with `cargo build -p arcweave-ffi --release` "
        "or set ARCWEAVE_FFI_LIB."
    )


def _to_c_bytes(data: bytes) -> tuple[ctypes.Array[ctypes.c_uint8], int]:
    if not data:
        return (ctypes.c_uint8 * 1)(0), 0
    buf = (ctypes.c_uint8 * len(data)).from_buffer_copy(data)
    return buf, len(data)


class ArcWeave:
    """High-level wrapper around the `arcweave-ffi` shared library."""

    def __init__(self, lib_path: str | os.PathLike[str] | None = None) -> None:
        self.lib_path = find_arcweave_ffi_library(lib_path)
        lib = ctypes.CDLL(str(self.lib_path))

        u8_ptr = ctypes.POINTER(ctypes.c_uint8)

        lib.arcweave_version.argtypes = []
        lib.arcweave_version.restype = ArcWeaveBuffer

        lib.arcweave_list_generators_json.argtypes = []
        lib.arcweave_list_generators_json.restype = ArcWeaveBuffer

        lib.arcweave_import_profile_json.argtypes = [u8_ptr, ctypes.c_size_t]
        lib.arcweave_import_profile_json.restype = ArcWeaveBuffer

        lib.arcweave_generate_gcode.argtypes = [
            u8_ptr,
            ctypes.c_size_t,
            u8_ptr,
            ctypes.c_size_t,
            u8_ptr,
            ctypes.c_size_t,
        ]
        lib.arcweave_generate_gcode.restype = ArcWeaveBuffer

        lib.arcweave_free_buffer.argtypes = [ArcWeaveBuffer]
        lib.arcweave_free_buffer.restype = None

        self._lib = lib

    def _consume_buffer(self, buf: ArcWeaveBuffer) -> bytes:
        try:
            payload = ctypes.string_at(buf.ptr, buf.len) if buf.ptr and buf.len else b""
            if buf.error_code != 0:
                msg = payload.decode("utf-8", errors="replace") or "unknown FFI failure"
                raise ArcWeaveError(buf.error_code, msg)
            return payload
        finally:
            if buf.ptr:
                self._lib.arcweave_free_buffer(buf)

    def version(self) -> str:
        """Return the crate version string of `arcweave-ffi`."""
        return self._consume_buffer(self._lib.arcweave_version()).decode("utf-8")

    def list_generators(self) -> list[dict[str, Any]]:
        """Return metadata dictionaries for all built-in ArcWeave generators."""
        raw = self._consume_buffer(self._lib.arcweave_list_generators_json())
        return json.loads(raw.decode("utf-8"))

    def import_profile(self, source: bytes | str | os.PathLike[str]) -> dict[str, Any]:
        """Extract a `MachineProfile` + warnings from `.gcode` or `.gcode.3mf` bytes/file."""
        raw_bytes = (
            source
            if isinstance(source, (bytes, bytearray))
            else Path(source).read_bytes()
        )
        c_buf, c_len = _to_c_bytes(bytes(raw_bytes))
        out = self._consume_buffer(self._lib.arcweave_import_profile_json(c_buf, c_len))
        return json.loads(out.decode("utf-8"))

    def generate_gcode(
        self,
        spec: Mapping[str, Any] | str | bytes,
        machine: Mapping[str, Any] | str | bytes,
        materials: Sequence[Mapping[str, Any]] | str | bytes,
    ) -> str:
        """Generate G-code from JSON/dict `ProjectSpec`, `MachineProfile`, and `MaterialProfile`s."""

        def encode_json(obj: Any) -> bytes:
            if isinstance(obj, bytes):
                return obj
            if isinstance(obj, str):
                return obj.encode("utf-8")
            return json.dumps(obj).encode("utf-8")

        spec_buf, spec_len = _to_c_bytes(encode_json(spec))
        machine_buf, machine_len = _to_c_bytes(encode_json(machine))
        mats_buf, mats_len = _to_c_bytes(encode_json(materials))

        out = self._consume_buffer(
            self._lib.arcweave_generate_gcode(
                spec_buf,
                spec_len,
                machine_buf,
                machine_len,
                mats_buf,
                mats_len,
            )
        )
        return out.decode("utf-8")


if __name__ == "__main__":
    aw = ArcWeave()
    print(f"Loaded {aw.lib_path} (ArcWeave v{aw.version()})")
    gens = aw.list_generators()
    print("Generators:", ", ".join(g["id"] for g in gens))
