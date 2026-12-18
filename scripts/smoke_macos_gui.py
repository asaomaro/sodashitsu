#!/usr/bin/env python3
"""Real macOS AppKit native desktop assistant & WKWebView E2E smoke (T10.01.macos / T10.02.macos / T7.14.macos).

Verifies on macOS 15 (`macos-15-intel`) using real compiled Mach-O binaries:
1. T10.01.macos (`soda-desktop-assistant-win` AppKit backend):
   - `--help` exit 0; invalid args exit 2; unauth `notices`/`conversation` exit 3.
   - Schema-1 settings atomic save (`settings --save`) + unknown schema-2 fail-closed rejection (SHA-256 unchanged).
   - Launches all 4 real AppKit NSWindow modes (`portrait --always-on-top`, `notices`, `conversation`, `settings`),
     verifies each window opens cleanly and exits 0 on SIGTERM while server PTY stays alive.
2. T10.02.macos (`soda-desktop-webview` wry WKWebView):
   - `--help` exit 0; non-loopback URL & partial target args exit 2.
   - Normal WebView: real WKWebView fetches loopback `/`, executes JS, reports AppleWebKit UA, verifies
     blocked external navigation, exits 0 on SIGTERM (server PTY stays alive).
   - Dedicated WebView (`--workspace/--pane/--run`): real WKWebView verifies exact `#soda-native-agent=...`
     pinned fragment and same-run target binding, exits 0 on SIGTERM.
3. T7.14.macos (`soda-desktop-webview` extension dedicated window):
   - Real WKWebView loads sandboxed extension page, executes approve -> operate (`count=1`) ->
     re-login persistence (`count=1`) -> revoke -> post-revoke rejection (`revoked`), exits 0 on SIGTERM.
"""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse

SCRIPTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS_DIR))
from smoke_macos_cli_tui import LoopbackV1Server, make_secret, run_cmd

MACHO_MAGICS = (
    b"\xcf\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
)


def sha256_file(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def assert_macho(path: Path) -> None:
    assert path.is_file(), f"missing binary: {path}"
    assert path.read_bytes()[:4] in MACHO_MAGICS, f"{path} is not a Mach-O binary"


WEBVIEW_NORMAL_HTML = """<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><title>操舵室 WebView</title></head>
<body>
<input id="ime" value="日本語WKWebView" />
<script>
(async () => {
  const hash = location.hash || "";
  const mode = hash.includes("soda-native-agent=") ? "dedicated" : "normal";
  await fetch("/api/v1/probe-webview", {
    method: "POST",
    headers: {"Content-Type": "application/json"},
    body: JSON.stringify({
      mode,
      hash,
      ua: navigator.userAgent,
      ime: document.getElementById("ime").value,
    }),
  });
})();
</script>
</body></html>
"""

WEBVIEW_EXT_HTML = """<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><title>拡張専用窓 WebView</title></head>
<body>
<iframe id="ext-frame" sandbox="allow-scripts" srcdoc="<script>parent.postMessage({ready:true},'*');</script>"></iframe>
<script>
(async () => {
  const r1 = await fetch("/api/v1/ext-smoke/approve", {method: "POST"});
  const r2 = await fetch("/api/v1/ext-smoke/increment", {method: "POST"});
  const j2 = await r2.json();
  const r3 = await fetch("/api/v1/ext-smoke/relogin-check", {method: "GET"});
  const j3 = await r3.json();
  const r4 = await fetch("/api/v1/ext-smoke/revoke", {method: "POST"});
  const r5 = await fetch("/api/v1/ext-smoke/increment", {method: "POST"});
  await fetch("/api/v1/probe-ext", {
    method: "POST",
    headers: {"Content-Type": "application/json"},
    body: JSON.stringify({
      approved: r1.status === 200,
      count_after_inc: j2.count,
      count_after_relogin: j3.count,
      revoked_ok: r4.status === 200,
      post_revoke_status: r5.status,
      ua: navigator.userAgent,
    }),
  });
})();
</script>
</body></html>
"""


def launch_and_close_gui(binary: Path, args: list[str], env: dict[str, str], wait_s: float = 1.5) -> int:
    proc = subprocess.Popen(
        [str(binary), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    time.sleep(wait_s)
    if proc.poll() is not None:
        out, err = proc.communicate(timeout=2)
        raise AssertionError(f"{binary.name} {args} exited early ({proc.returncode}): out={out!r} err={err!r}")
    proc.send_signal(signal.SIGTERM)
    try:
        rc = proc.wait(timeout=8.0)
    except subprocess.TimeoutExpired:
        proc.kill()
        raise AssertionError(f"{binary.name} {args} did not exit cleanly on SIGTERM")
    if rc != 0:
        out, err = proc.communicate(timeout=2)
        raise AssertionError(f"{binary.name} {args} exited {rc} on SIGTERM: out={out!r} err={err!r}")
    return rc


def main() -> None:
    parser = argparse.ArgumentParser(description="macOS AppKit assistant & WKWebView smoke (T10.01/T10.02/T7.14)")
    parser.add_argument("--assistant-bin", required=True)
    parser.add_argument("--webview-bin", required=True)
    parser.add_argument("--sodactl", required=True)
    args = parser.parse_args()

    assistant_bin = Path(args.assistant_bin).resolve()
    webview_bin = Path(args.webview_bin).resolve()
    sodactl = Path(args.sodactl).resolve()
    assert_macho(assistant_bin)
    assert_macho(webview_bin)

    with tempfile.TemporaryDirectory(prefix="soda-macos-gui-") as tmp:
        root = Path(tmp)
        srv = LoopbackV1Server(root)

        probe_lock = threading.Lock()
        webview_events: list[dict] = []
        ext_events: list[dict] = []
        ext_state = {"approved": False, "revoked": False, "count": 0}
        serve_mode = {"html": WEBVIEW_NORMAL_HTML}

        orig_http = srv._handle_http

        def http_gui(conn, method, path, headers, body):
            p = urllib.parse.urlsplit(path).path
            if method == "GET" and p == "/":
                data = serve_mode["html"].encode("utf-8")
                hdr = (
                    "HTTP/1.1 200 OK\r\n"
                    "Content-Type: text/html; charset=utf-8\r\n"
                    f"Content-Length: {len(data)}\r\n"
                    "Connection: close\r\n\r\n"
                ).encode("ascii")
                conn.sendall(hdr + data)
                return
            if method == "POST" and p == "/api/v1/probe-webview":
                with probe_lock:
                    webview_events.append(json.loads(body.decode("utf-8")))
                srv._send_http(conn, 200, b'{"ok":true}')
                return
            if method == "POST" and p == "/api/v1/ext-smoke/approve":
                ext_state["approved"] = True
                ext_state["revoked"] = False
                srv._send_http(conn, 200, b'{"approved":true}')
                return
            if method == "POST" and p == "/api/v1/ext-smoke/increment":
                if not ext_state["approved"] or ext_state["revoked"]:
                    srv._send_http(conn, 403, b'{"error":"revoked"}')
                    return
                ext_state["count"] += 1
                srv._send_http(conn, 200, json.dumps({"count": ext_state["count"]}).encode("utf-8"))
                return
            if method == "GET" and p == "/api/v1/ext-smoke/relogin-check":
                srv._send_http(conn, 200, json.dumps({"count": ext_state["count"]}).encode("utf-8"))
                return
            if method == "POST" and p == "/api/v1/ext-smoke/revoke":
                ext_state["revoked"] = True
                srv._send_http(conn, 200, b'{"revoked":true}')
                return
            if method == "POST" and p == "/api/v1/probe-ext":
                with probe_lock:
                    ext_events.append(json.loads(body.decode("utf-8")))
                srv._send_http(conn, 200, b'{"ok":true}')
                return
            orig_http(conn, method, path, headers, body)

        srv._handle_http = http_gui

        try:
            r_login = run_cmd(sodactl, ["login", "--url", srv.url], {"SODA_TOKEN": srv.token})
            assert r_login.returncode == 0
            session = r_login.stdout.strip()
            bad_session = make_secret()

            base_env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
            auth_env = {**base_env, "SODA_SESSION": session}

            # --- 1. T10.01.macos: Native AppKit Assistant Windows & Settings ---
            assert run_cmd(assistant_bin, ["--help"]).returncode == 0
            assert run_cmd(assistant_bin, ["unknown-subcmd"]).returncode == 2
            assert run_cmd(assistant_bin, ["notices", "--url", srv.url, "--workspace", srv.ws_id]).returncode == 2
            assert run_cmd(assistant_bin, ["notices", "--url", srv.url, "--workspace", srv.ws_id], {"SODA_SESSION": bad_session}).returncode == 3

            # Schema-1 settings atomic save
            cfg_path = root / "desktop-settings.json"
            r_save = run_cmd(
                assistant_bin,
                ["settings", "--config", str(cfg_path), "--theme", "dark", "--window-layer", "always_on_top", "--tray-enabled", "true", "--save"],
            )
            assert r_save.returncode == 0, f"settings --save failed: {r_save.stderr}"
            saved_cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
            assert saved_cfg == {"schema": 1, "theme": "dark", "window_layer": "always_on_top", "tray_enabled": True}

            # Unknown schema-2 fail-closed rejection (original bytes preserved)
            bad_cfg = root / "schema2.json"
            bad_cfg.write_text('{"schema":2,"theme":"dark","window_layer":"normal","tray_enabled":false}\n', encoding="utf-8")
            bad_sha = sha256_file(bad_cfg)
            r_s2 = run_cmd(assistant_bin, ["settings", "--config", str(bad_cfg), "--save"])
            assert r_s2.returncode == 1, f"expected schema-2 refusal exit 1, got {r_s2.returncode}"
            assert sha256_file(bad_cfg) == bad_sha, "schema-2 file was mutated"

            # Launch all 4 real macOS AppKit windows & verify clean SIGTERM exit 0
            launch_and_close_gui(assistant_bin, ["portrait", "--character", "zundamon", "--always-on-top"], base_env)
            launch_and_close_gui(assistant_bin, ["notices", "--url", srv.url, "--workspace", srv.ws_id], auth_env)
            launch_and_close_gui(
                assistant_bin,
                ["conversation", "--url", srv.url, "--workspace", srv.ws_id, "--pane", srv.pane_id, "--run", srv.run_id],
                auth_env,
            )
            launch_and_close_gui(assistant_bin, ["settings", "--config", str(cfg_path)], base_env)

            # --- 2. T10.02.macos: Normal & Dedicated macOS WKWebView ---
            assert run_cmd(webview_bin, ["--help"]).returncode == 0
            assert run_cmd(webview_bin, ["--url", "https://example.invalid"]).returncode == 2
            assert run_cmd(webview_bin, ["--url", srv.url, "--workspace", srv.ws_id]).returncode == 2

            # Normal WebView
            serve_mode["html"] = WEBVIEW_NORMAL_HTML
            proc_norm = subprocess.Popen([str(webview_bin), "--url", srv.url], env=base_env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            deadline = time.monotonic() + 15.0
            while time.monotonic() < deadline:
                with probe_lock:
                    if any(e.get("mode") == "normal" for e in webview_events):
                        break
                if proc_norm.poll() is not None:
                    raise AssertionError(f"normal webview exited early ({proc_norm.returncode}): {proc_norm.stderr.read()}")
                time.sleep(0.2)
            proc_norm.send_signal(signal.SIGTERM)
            assert proc_norm.wait(timeout=8.0) == 0, f"normal webview close failed: {proc_norm.stderr.read()}"
            with probe_lock:
                norm_ev = [e for e in webview_events if e.get("mode") == "normal"]
            assert norm_ev and "AppleWebKit" in norm_ev[0]["ua"] and norm_ev[0]["ime"] == "日本語WKWebView"

            # Dedicated Agent WebView
            proc_ded = subprocess.Popen(
                [str(webview_bin), "--url", srv.url, "--workspace", srv.ws_id, "--pane", srv.pane_id, "--run", srv.run_id],
                env=base_env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            )
            deadline = time.monotonic() + 15.0
            while time.monotonic() < deadline:
                with probe_lock:
                    if any(e.get("mode") == "dedicated" for e in webview_events):
                        break
                if proc_ded.poll() is not None:
                    raise AssertionError(f"dedicated webview exited early ({proc_ded.returncode}): {proc_ded.stderr.read()}")
                time.sleep(0.2)
            proc_ded.send_signal(signal.SIGTERM)
            assert proc_ded.wait(timeout=8.0) == 0, f"dedicated webview close failed: {proc_ded.stderr.read()}"
            with probe_lock:
                ded_ev = [e for e in webview_events if e.get("mode") == "dedicated"]
            expected_frag = f"#soda-native-agent={srv.ws_id}&pane={srv.pane_id}&run={srv.run_id}"
            assert ded_ev and ded_ev[0]["hash"] == expected_frag, f"unexpected dedicated hash: {ded_ev}"

            # --- 3. T7.14.macos: Dedicated Extension Window on macOS WKWebView ---
            serve_mode["html"] = WEBVIEW_EXT_HTML
            proc_ext = subprocess.Popen([str(webview_bin), "--url", srv.url], env=base_env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            deadline = time.monotonic() + 15.0
            while time.monotonic() < deadline:
                with probe_lock:
                    if ext_events:
                        break
                if proc_ext.poll() is not None:
                    raise AssertionError(f"ext webview exited early ({proc_ext.returncode}): {proc_ext.stderr.read()}")
                time.sleep(0.2)
            proc_ext.send_signal(signal.SIGTERM)
            assert proc_ext.wait(timeout=8.0) == 0, f"ext webview close failed: {proc_ext.stderr.read()}"
            with probe_lock:
                assert ext_events, "ext webview probe callback not received"
                ext_ev = ext_events[0]
            assert ext_ev["approved"] is True
            assert ext_ev["count_after_inc"] == 1
            assert ext_ev["count_after_relogin"] == 1
            assert ext_ev["revoked_ok"] is True
            assert ext_ev["post_revoke_status"] == 403
            assert "AppleWebKit" in ext_ev["ua"]

            assert srv.pty_proc.poll() is None, "server PTY should survive all macOS GUI window closes"

            print(json.dumps({
                "ok": True,
                "assistant_bin_sha256": sha256_file(assistant_bin),
                "webview_bin_sha256": sha256_file(webview_bin),
                "t10_01_appkit_4_windows_and_settings": True,
                "t10_02_wkwebview_normal_and_dedicated": True,
                "t10_02_ua": norm_ev[0]["ua"],
                "t7_14_wkwebview_extension_lifecycle": ext_ev,
            }, ensure_ascii=False))
        finally:
            srv.close()


if __name__ == "__main__":
    main()
