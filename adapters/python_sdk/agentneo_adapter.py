"""
AgentNeo Python Adapter SDK (30-line external stdio/HTTP adapter template).
Implements the language-agnostic protocol/adapter_protocol.json contract.
"""
import json
import sys
import time


class BaseAdapter:
    adapter_id = "custom_python_adapter"
    kind = "custom"
    layer = 7
    trust_level = "internal"
    concepts = ["actor", "state", "ts"]

    def describe_index(self):
        return {
            "adapter_id": self.adapter_id,
            "kind": self.kind,
            "layer": self.layer,
            "trust_level": self.trust_level,
            "concepts": self.concepts,
            "fields": [{"name": c, "data_type": "string", "clearance": "internal"} for c in self.concepts],
            "supports_pushdown": ["filter"],
        }

    def query_slice(self, req):
        t0 = time.time()
        rows = self.fetch(req.get("entity_filter"), req.get("limit", 100))
        return {
            "adapter_id": self.adapter_id,
            "rows": rows,
            "exec_ms": int((time.time() - t0) * 1000),
            "truncated": False,
        }

    def fetch(self, entity_filter, limit):
        return []


if __name__ == "__main__":
    adapter = BaseAdapter()
    for line in sys.stdin:
        msg = json.loads(line)
        method = msg.get("method")
        if method == "describe_index":
            out = adapter.describe_index()
        elif method == "query_slice":
            out = adapter.query_slice(msg.get("params", {}))
        else:
            out = {"status": "ok", "latency_ms": 1}
        print(json.dumps(out), flush=True)
