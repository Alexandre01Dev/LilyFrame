"""Writes src/vtables.rs: the members of CEF 127's C API structures this library makes or calls into, in their order,
read from the headers (include/capi). Each structure is a base (cef_base_ref_counted_t, 40 bytes) then one function
pointer per member, so a member's slot is its index.

Run from the crate: py -I tools/vtables.py <cef include dir> src/vtables.rs
"""
import os
import re
import sys

WANT = [
    ("cef_browser_capi.h", "cef_browser_t"),
    ("cef_browser_capi.h", "cef_browser_host_t"),
    ("cef_frame_capi.h", "cef_frame_t"),
    ("cef_client_capi.h", "cef_client_t"),
    ("cef_life_span_handler_capi.h", "cef_life_span_handler_t"),
    ("cef_load_handler_capi.h", "cef_load_handler_t"),
    ("cef_render_handler_capi.h", "cef_render_handler_t"),
    ("cef_display_handler_capi.h", "cef_display_handler_t"),
    ("cef_process_message_capi.h", "cef_process_message_t"),
    ("cef_values_capi.h", "cef_list_value_t"),
    ("cef_scheme_capi.h", "cef_scheme_handler_factory_t"),
    ("cef_resource_handler_capi.h", "cef_resource_handler_t"),
    ("cef_resource_handler_capi.h", "cef_resource_read_callback_t"),
    ("cef_callback_capi.h", "cef_callback_t"),
    ("cef_request_capi.h", "cef_request_t"),
    ("cef_response_capi.h", "cef_response_t"),
    ("cef_stream_capi.h", "cef_stream_reader_t"),
]


def main(inc, out_path):
    out = [
        "//! Written by tools/vtables.py from CEF 127's headers (include/capi, commit 2b7d20b8): do not edit.",
        "//! Each list is a structure's members after its base, in order; `*_FLOAT` names those returning a double.",
        "",
    ]
    for header, name in WANT:
        with open(os.path.join(inc, "capi", header), encoding="utf-8") as f:
            text = re.sub(r"//.*", "", f.read())
        m = re.search(r"typedef struct _%s \{(.*?)\} %s;" % (name, name), text, re.S)
        if not m:
            raise SystemExit("not found: " + name)
        members = re.findall(r"([\w\s\*]+?)\(\s*CEF_CALLBACK\s*\*\s*(\w+)\s*\)", m.group(1))
        names = [n for _, n in members]
        floats = [n for ret, n in members if ret.split()[-1] in ("double", "float")]
        const = name[4:-2].upper()
        out.append("pub const %s: &[&str] = &[%s];" % (const, ", ".join('"%s"' % n for n in names)))
        out.append("pub const %s_FLOAT: &[&str] = &[%s];" % (const, ", ".join('"%s"' % n for n in floats)))
        out.append("")
    with open(out_path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
