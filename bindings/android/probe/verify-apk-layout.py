"""Check the probe's actual ZIP entries and ELF identities independently."""
import struct
import sys
import zipfile

ABI_MACHINES = {"arm64-v8a": 183, "x86_64": 62}
LIBRARIES = ("libgibson.so", "libgibson_android_probe.so")
PAGE = 16_384


def verify(path):
    expected = {
        f"lib/{abi}/{library}": machine
        for abi, machine in ABI_MACHINES.items()
        for library in LIBRARIES
    }
    with open(path, "rb") as raw, zipfile.ZipFile(path) as apk:
        libs = [entry for entry in apk.infolist() if entry.filename.startswith("lib/")]
        if sorted(entry.filename for entry in libs) != sorted(expected):
            raise ValueError("incorrect native entry set")
        for entry in libs:
            if entry.compress_type != zipfile.ZIP_STORED:
                raise ValueError(f"compressed native entry: {entry.filename}")
            raw.seek(entry.header_offset)
            header = raw.read(30)
            if not header.startswith(b"PK\x03\x04"):
                raise ValueError(f"invalid local header: {entry.filename}")
            name_len, extra_len = struct.unpack_from("<HH", header, 26)
            payload = entry.header_offset + 30 + name_len + extra_len
            if payload % PAGE:
                raise ValueError(f"unaligned native entry: {entry.filename}")
            with apk.open(entry) as library:
                ident = library.read(20)
            if ident[:6] != b"\x7fELF\x02\x01" or len(ident) < 20:
                raise ValueError(f"invalid ELF64 little-endian header: {entry.filename}")
            if struct.unpack_from("<H", ident, 18)[0] != expected[entry.filename]:
                raise ValueError(f"wrong ELF machine: {entry.filename}")


if __name__ == "__main__":
    try:
        verify(sys.argv[1])
    except ValueError as error:
        raise SystemExit(str(error))
    print("APK native entries: four stored 16 KiB aligned ELFs with exact ABI mapping")
