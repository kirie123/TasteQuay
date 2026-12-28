"""Install a local wheel in a clean venv and exercise its actual packaged server."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import venv
import zipfile
from email.parser import BytesParser


def check(directory, version):
    wheel, = Path(directory).glob("*.whl")
    with zipfile.ZipFile(wheel) as files:
        metadata, = [name for name in files.namelist() if name.endswith(".dist-info/METADATA")]
        info = BytesParser().parsebytes(files.read(metadata))
        assert info["Name"] == "tastequay" and info["Version"] == version
        assert not info["Requires-Dist"]
        assert all(name.startswith(f"tastequay-{version}.dist-info/") or
                   name.startswith(f"tastequay-{version}.data/scripts/") for name in files.namelist())
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        venv.create(root / "env", with_pip=True)
        windows = os.name == "nt"
        scripts = root / "env" / ("Scripts" if windows else "bin")
        python = scripts / ("python.exe" if windows else "python")
        binary = scripts / ("tastequay.exe" if windows else "tastequay")
        subprocess.run([python, "-m", "pip", "install", "--no-index", "--no-deps", wheel.resolve()], check=True)
        home = root / "Local library"
        def run(*args):
            return subprocess.check_output([binary, "--home", home, *args], timeout=30, encoding="utf-8").strip()
        assert run("--version") == f"tastequay {version}"
        package = json.loads(run("package"))
        plugin = Path(package["marketplace"]) / "plugins" / "tastequay"
        for host in [".codex-plugin", ".claude-plugin"]:
            assert json.loads((plugin / host / "plugin.json").read_text(encoding="utf-8"))["version"] == version
        assert (plugin / "skills" / "tastequay" / "SKILL.md").is_file()
        server = json.loads((plugin / ".mcp.json").read_text(encoding="utf-8"))["mcpServers"]["tastequay"]
        init = {"protocolVersion": "2025-11-25", "clientInfo": {"name": "check", "version": "1"}, "capabilities": {}}
        events = [("initialize", init), ("tools/list", {}), ("tools/call", {
            "name": "taste_recall", "arguments": {"project": "wheel", "artifact_type": "poster"}})]
        payload = "".join(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": args}) + "\n"
                          for i, (method, args) in enumerate(events, start=1))
        data = subprocess.check_output([server["command"], *server["args"]], input=payload, encoding="utf-8", timeout=30)
        first, tools, result = [json.loads(line)["result"] for line in data.splitlines()]
        assert first["serverInfo"]["version"] == version
        assert [t["name"] for t in tools["tools"]] == ["taste_recall", "taste_open", "taste_action"]
        assert json.loads(result["content"][0]["text"])["miss"]["reason"] == "no_scoped_material"
        assert json.loads(run("doctor", "--deep"))["integrity"] == "ok"
    print(f"{wheel.name} installed offline, plugin manifests and stdio MCP verified")


if __name__ == "__main__":
    check(*sys.argv[1:])
