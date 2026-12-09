#!/usr/bin/env python3
"""Patch the hbb_common submodule in CI: FinDesk app name + private server."""

import os
import re
import sys

CONFIG = "libs/hbb_common/src/config.rs"
COMMON = "src/common.rs"


def fail(msg: str) -> int:
    print(msg, file=sys.stderr)
    return 1


def patch_api_server(api: str) -> int:
    """Patch get_api_server so the embedded API_SERVER wins over derived http URLs.

    The private get_api_server_ is left intact because it is pinned by a unit test;
    an empty UI value keeps the build-time one, a non-empty UI value still wins.
    """
    with open(COMMON, encoding="utf-8") as f:
        src = f.read()

    block_re = re.compile(
        r"    if api\.is_empty\(\) \{\n"
        r"        // FinDesk: API server embedded at build time[^\n]*\n"
        r'        return "[^"]*"\.to_owned\(\);\n'
        r"    \}\n"
    )

    def block() -> str:
        return (
            "    if api.is_empty() {\n"
            "        // FinDesk: API server embedded at build time (empty disables API).\n"
            f'        return "{api}".to_owned();\n'
            "    }\n"
        )

    src, n = block_re.subn(lambda _: block(), src, count=1)
    if n == 0:
        anchor = "    let mut res = get_api_server_(api, custom);\n"
        if src.count(anchor) != 1:
            return fail("get_api_server anchor not found in src/common.rs")
        src = src.replace(anchor, block() + anchor, 1)

    with open(COMMON, "w", encoding="utf-8") as f:
        f.write(src)
    return 0


def main() -> int:
    server = os.environ.get("RENDEZVOUS_SERVER", "").strip()
    key = os.environ.get("RS_PUB_KEY", "").strip()
    api = os.environ.get("API_SERVER", "").strip()
    server = server.split("://", 1)[-1].rstrip("/")
    if api:
        api = api.rstrip("/")
    if not server or not key:
        return fail("RENDEZVOUS_SERVER and RS_PUB_KEY must be set")
    if any(c in server + key for c in '"\\'):
        return fail("RENDEZVOUS_SERVER/RS_PUB_KEY contain characters unsafe for a Rust string literal")
    if any(c in api for c in '"\\\r\n') or any(c.isspace() for c in api):
        return fail("API_SERVER contains characters unsafe for a Rust string literal")
    if api and not api.startswith(("http://", "https://")):
        return fail("API_SERVER must be empty or start with http:// or https://")

    with open(CONFIG, encoding="utf-8") as f:
        src = f.read()

    src = src.replace('"RustDesk"', '"FinDesk"')

    src, n = re.subn(
        r'(PROD_RENDEZVOUS_SERVER: RwLock<String> = RwLock::new\(")[^"]*("\.to_owned\(\)\))',
        rf"\g<1>{server}\g<2>",
        src,
        count=1,
    )
    if n != 1:
        return fail("PROD_RENDEZVOUS_SERVER pattern not found in hbb_common config.rs")

    src, n = re.subn(
        r'(pub const RENDEZVOUS_SERVERS: &\[&str\] = &\[")[^"]*("\];)',
        rf"\g<1>{server}\g<2>",
        src,
        count=1,
    )
    if n != 1:
        return fail("RENDEZVOUS_SERVERS pattern not found in hbb_common config.rs")

    src, n = re.subn(
        r'(pub const RS_PUB_KEY: &str = ")[^"]*(";)',
        rf"\g<1>{key}\g<2>",
        src,
        count=1,
    )
    if n != 1:
        return fail("RS_PUB_KEY pattern not found in hbb_common config.rs")

    with open(CONFIG, "w", encoding="utf-8") as f:
        f.write(src)
    return patch_api_server(api)


if __name__ == "__main__":
    sys.exit(main())
