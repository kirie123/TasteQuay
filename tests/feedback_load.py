"""Disposable MCP write/read test. Pass a release binary and optional dataset size."""
import json
import sys
import subprocess
import tempfile
import statistics
import time
from pathlib import Path

binary = str(Path(sys.argv[1]).resolve())
count = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
assert 32 <= count <= 50000
cost = {}
peak = 0
counter = 0
with tempfile.TemporaryDirectory() as tmp:
    cli = [binary, "--home", tmp]
    # Only this synthetic library is opted in. Never enable an existing project.
    subprocess.run(cli + ["capture", "synthetic", "feedback"], check=True)
    proc = subprocess.Popen(cli + ["mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            encoding="utf-8", errors="strict")
    def request(name, args):
        global counter, peak
        counter += 1
        packet = {"jsonrpc":"2.0", "id":counter,"method":name,"params":args}
        proc.stdin.write(json.dumps(packet)+"\n")
        proc.stdin.flush()
        response = json.loads(proc.stdout.readline())
        assert response["id"] == counter
        result = response["result"]
        if name == "initialize":
            return result
        assert not result["isError"], result
        body = result["content"][0]["text"]
        size = len(body.encode())
        peak = max(size,peak)
        assert size <= 2048
        return json.loads(body)
    def call(op,args):
        start = time.perf_counter()
        if op == "taste_recall":
            value = request("tools/call", {"name":op,"arguments":args})
        else:
            value = request("tools/call", {"name":"taste_action","arguments":{"op":op,"args":args}})
        cost.setdefault(op,[]).append((time.perf_counter()-start)*1000)
        return value
    try:
        request("initialize",{"protocolVersion":"2025-11-25","capabilities":{}})
        q={"project":"synthetic","artifact_type":"web/home"}
        for i in range(count):
            reply = call("observe",{**q,"user_reply":f"请核对 {i}","aspect":f"type-{i%16}","event_id":str(i)})
            call("revise",{"observation_id":reply["observation_id"],"change":"updated title"})
            if i%2 == 0:
                vector = [(i+1)*k%103 for k in range(1,257)]
                vector[0] = 1
                ref=call("collect",{**q,"title":f"draft {i}","artifact":{"text":f"v{i}"},
                    "embedding":{"model":"synthetic-v1","values":vector}})
        for i in range(150):
            row=call("taste_recall",{**q,"include_observations":True,"byte_budget":512})
            assert row["preferences"] == [] and row["observations"][0]["status"] == "unconfirmed"
            assert len(json.dumps(row,ensure_ascii=False,separators=(",",":")).encode())<=512
            groups=call("distill",{**q,"limit":4})
            assert groups["items"][0]["count"]>=count//16
            sims=call("reference_manage",{**q,"action":"similar","reference_id":ref["reference_id"]})
            assert len(sims["items"])==5
        proc.stdin.close()
        assert proc.wait(timeout=20)==0
        state=json.loads(subprocess.check_output(cli+["doctor","--deep"]))
        assert state["integrity"]=="ok"
        stats=state["stats"]
        assert stats["observations"]==count and stats["embeddings"]==(count+1)//2
        print(json.dumps({"calls":counter,"maxBytes":peak,"health":stats,"p95_ms":{
            k:round(statistics.quantiles(v,n=20)[18],3) for k,v in cost.items()}}))
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
