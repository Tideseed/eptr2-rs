"""Request bodies eptr2 (Python) builds for every call, as a fixture for the Rust client."""
import json, sys, warnings
from types import SimpleNamespace
import eptr2.main as main
from eptr2 import EPTR2
from eptr2.mapping import get_path_map
from eptr2.agentic.schema import build_schema

SAMPLE = {"start_date": "2026-01-05", "end_date": "2026-01-06", "date": "2026-01-05",
    "date_time": "2026-01-05T13:00:00+03:00", "period": "2026-01-01", "se_date": "2026-01-05",
    "period_start_date": "2026-01-01", "period_end_date": "2026-02-01",
    "version_start_date": "2026-01-01", "version_end_date": "2026-02-01",
    "price_type": "MCP", "order_type": "UP_REGULATION", "intl_direction": "TRGR",
    "point_type": "INPUT", "load_type": "Puant", "uevcb_ids": [1, 2], "pp_ids": [3],
    "org_ids": [4], "is_txn_period": True}

schema = build_schema()
seen = {}
def transport(*a, **kw):
    seen["body"] = kw.get("call_body"); seen["method"] = kw.get("call_method")
    return SimpleNamespace(data=b'{"items": []}', status=200)
main.transparency_call = transport
eptr = EPTR2.__new__(EPTR2)
eptr.__dict__.update(custom_aliases={}, path_map_keys=get_path_map(just_call_keys=True),
    root_phrase="https://seffaflik.epias.com.tr", ssl_verify=True, is_test=False, tgt="T",
    tgt_exp=9e9, recycle_tgt=False, postprocess=False, get_raw_response=False,
    transparency_warnings=False, allow_discontinued=True)
eptr.check_renew_tgt = lambda **k: None

def value(name):
    if name in SAMPLE: return SAMPLE[name]
    t = schema["parameters"][name]["type"]
    return {"integer": 7, "string": "abc", "boolean": False}.get(t, "abc")

cases = []
for key, ep in sorted(schema["endpoints"].items()):
    fields = ep["request"]["fields"]
    req = [p for p in ep["required_params"] if p in fields]
    # required parameters with a default left out: the client fills the default in
    no_default = [p for p in req if "default" not in schema["parameters"][p]]
    variants = [("all", list(fields)), ("required", req)]
    if no_default != req:
        variants.append(("defaults", no_default))
    for label, names in variants:
        params = {n: value(n) for n in names}
        seen.clear()
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            eptr.call(key, **params)
        cases.append({"key": key, "case": label, "params": params,
                      "method": seen["method"], "body": seen["body"]})
json.dump({"eptr2_version": schema["eptr2_version"], "cases": cases}, sys.stdout, ensure_ascii=False, indent=1, sort_keys=True)
