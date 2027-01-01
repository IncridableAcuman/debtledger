#!/usr/bin/env python3
"""Check that docs/openapi.yaml documents exactly the routes the Axum backend registers.

Reads the router definitions statically (backend/src/lib.rs `.nest(...)` + each
`routes/*.rs` `.route(...)`), so it needs no running server or database.
Exit code 1 lists undocumented routes and documented routes that do not exist.
"""
import pathlib
import re
import sys

import yaml

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "backend" / "src"
METHODS = ("get", "post", "put", "patch", "delete")


def backend_routes():
    lib = (SRC / "lib.rs").read_text()
    found = set()
    # Inline routes on the api router (e.g. /health).
    api_block = lib[lib.index("let api = Router::new()"):lib.index(";", lib.index("let api = Router::new()"))]
    for path, handlers in re.findall(r'\.route\(\s*"([^"]+)",\s*(.+?)\)\s*$', api_block, re.M):
        for m in METHODS:
            if re.search(rf"\b{m}\(", handlers):
                found.add((m, path))
    for prefix, module in re.findall(r'\.nest\("([^"]+)",\s*routes::(\w+)::router\(\)\)', api_block):
        text = (SRC / "routes" / f"{module}.rs").read_text()
        router = text[text.index("pub fn router()"):]
        router = router[:router.index("\n}\n")]
        for path, handlers in re.findall(r'\.route\(\s*"([^"]+)",\s*((?:[^()]|\([^()]*\))+)\)', router):
            full = prefix if path == "/" else prefix + path
            for m in METHODS:
                if re.search(rf"\b{m}\(", handlers):
                    found.add((m, full))
    return found


def spec_routes():
    spec = yaml.safe_load((ROOT / "docs" / "openapi.yaml").read_text())
    return {(m, p) for p, item in spec["paths"].items() for m in METHODS if m in item}


def main():
    code, spec = backend_routes(), spec_routes()
    missing, extra = sorted(code - spec), sorted(spec - code)
    for m, p in missing:
        print(f"UNDOCUMENTED  {m.upper():6} {p}")
    for m, p in extra:
        print(f"NOT IN CODE   {m.upper():6} {p}")
    print(f"backend routes: {len(code)}, documented operations: {len(spec)}")
    return 1 if missing or extra else 0


if __name__ == "__main__":
    sys.exit(main())
