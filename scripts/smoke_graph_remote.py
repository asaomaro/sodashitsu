#!/usr/bin/env python3
"""Formal E2E smoke for T8.18.graph-remote: A-owned cross-machine graph over OpenSSH + Vue + sodactl."""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import smoke_machine_ssh as ssh_smoke  # noqa: E402
from native_ws import WebSocket  # noqa: E402


def wait_until(pred, timeout: float = 15.0, desc: str = "condition"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = pred()
        if val:
            return val
        time.sleep(0.15)
    raise AssertionError(f"timed out waiting for {desc}")


def run_browser_graph_check(
    aurl: str,
    atoken: str,
    remote_label: str,
    a_pane: str,
    b_machine_id: str,
    b_pane: str,
    link_id: str,
) -> dict:
    script = r"""
import { chromium } from '@playwright/test';

const url = process.env.SODA_URL;
const token = process.env.SODA_TOKEN;
const remoteLabel = process.env.REMOTE_LABEL;
const aPane = process.env.A_PANE;
const bMachineId = process.env.B_MACHINE_ID;
const bPane = process.env.B_PANE;
const linkId = process.env.LINK_ID;

const browser = await chromium.launch({ headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
const page = await context.newPage();
const pageErrors = [];
page.on('pageerror', err => pageErrors.push(String(err)));

await page.goto(url, { waitUntil: 'domcontentloaded' });
const tokenInput = page.locator('input[type="password"], input[name="token"]').first();
await tokenInput.waitFor({ state: 'visible', timeout: 15000 });
await tokenInput.fill(token);
await page.locator('button[type="submit"]').first().click();
await page.locator('.xterm-screen').first().waitFor({ state: 'visible', timeout: 15000 });

// Open the A-owned Agent Graph view
const graphBtn = page.locator('button[aria-label*="グラフ"], button[title*="グラフ"], button:has-text("グラフ")').first();
await graphBtn.waitFor({ state: 'visible', timeout: 10000 });
await graphBtn.click();

const graphView = page.locator('[data-graph-view]');
await graphView.waitFor({ state: 'visible', timeout: 10000 });

const localNode = graphView.locator(`.graph-node[data-node-key="local:${aPane}"]`);
const remoteNode = graphView.locator(`.graph-node[data-node-key="${bMachineId}:${bPane}"]`);
const crossEdge = graphView.locator(`.graph-edge[data-link-id="${linkId}"]`);

await localNode.waitFor({ state: 'visible', timeout: 10000 });
await remoteNode.waitFor({ state: 'visible', timeout: 10000 });
await crossEdge.waitFor({ state: 'visible', timeout: 10000 });

const localNodeVisible = await localNode.isVisible();
const remoteNodeVisible = await remoteNode.isVisible();
const remoteNodeText = await remoteNode.innerText();
const hasRemoteLabel = remoteNodeText.includes(remoteLabel);
const crossEdgeCount = await crossEdge.count();
const nodeCount = await graphView.locator('.graph-node').count();

await browser.close();
console.log(JSON.stringify({ localNodeVisible, remoteNodeVisible, hasRemoteLabel, crossEdgeCount, nodeCount, pageErrors }));
if (!localNodeVisible || !remoteNodeVisible || !hasRemoteLabel || crossEdgeCount !== 1 || pageErrors.length !== 0) {
  process.exit(1);
}
"""
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.environ.get("HOME", "/root"),
        "NODE_PATH": str(ROOT / "web/node_modules"),
        "SODA_URL": aurl,
        "SODA_TOKEN": atoken,
        "REMOTE_LABEL": remote_label,
        "A_PANE": a_pane,
        "B_MACHINE_ID": b_machine_id,
        "B_PANE": b_pane,
        "LINK_ID": link_id,
    }
    proc = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=str(ROOT / "web"),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=90,
    )
    if proc.returncode != 0:
        raise AssertionError(f"browser graph check failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}")
    return json.loads(proc.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="E2E smoke for T8.18.graph-remote")
    parser.add_argument("--soda", default=str(ROOT / "target/release/soda"))
    parser.add_argument("--sodactl", default=str(ROOT / "target/release/sodactl"))
    args = parser.parse_args()

    os.umask(0o077)
    soda_bin = str(Path(args.soda).resolve(strict=True))
    cli_bin = str(Path(args.sodactl).resolve(strict=True))
    ssh_smoke.binary = soda_bin
    ssh_smoke.cli_binary = cli_bin

    with tempfile.TemporaryDirectory(prefix="soda-graph-remote-") as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        b_dir = root / "b-work"
        a_dir = root / "a-work"
        b_dir.mkdir(mode=0o700)
        a_dir.mkdir(mode=0o700)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TERM": "xterm-256color"}

        bstate = root / "B"
        bstate.mkdir(mode=0o700)
        with ssh_smoke.server(bstate, env, b_dir) as (_b, burl, btoken):
            code, bh, _ = ssh_smoke.http(burl, "POST", "/api/v1/login", {"token": btoken})
            assert code == 200
            bcookie = bh["set-cookie"].split(";")[0]
            code, _, b_ws = ssh_smoke.http(
                burl, "POST", "/api/v1/workspaces", {"cwd": str(b_dir), "shell": "/bin/sh"}, bcookie
            )
            assert code == 201, (code, b_ws)
            b_pane = b_ws["pane_id"]
            b_instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]

            peer = ssh_smoke.Peer(root, bstate, b_instance)
            try:
                aenv = ssh_smoke.ssh_environment(root, env, peer)
                astate = root / "A"
                catalog_raw = json.loads(ssh_smoke.catalog(astate, bstate))
                b_machine_id = catalog_raw["machines"][0]["id"]
                b_label = catalog_raw["machines"][0]["label"]

                with ssh_smoke.server(astate, aenv, a_dir) as (_a, aurl, atoken):
                    ssh_smoke.until(lambda: any(t.roundtrip for t in peer.traces) or peer.errors, 22)
                    assert not peer.errors and peer.traces and peer.traces[0].hello and peer.traces[0].roundtrip

                    code, ah, _ = ssh_smoke.http(aurl, "POST", "/api/v1/login", {"token": atoken})
                    assert code == 200
                    acookie = ah["set-cookie"].split(";")[0]
                    asession = acookie.split("=", 1)[1]
                    code, _, a_ws = ssh_smoke.http(
                        aurl, "POST", "/api/v1/workspaces", {"cwd": str(a_dir), "shell": "/bin/sh"}, acookie
                    )
                    assert code == 201, (code, a_ws)
                    a_pane = a_ws["pane_id"]

                    # 1. Boundary: B-side SSH bridge channel must reject direct graph_links_get with authentication_required
                    aboot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
                    ac_mgmt, _, scope, _, conn_id = ssh_smoke.check_management(aurl, atoken, aboot, b_instance)
                    mgmt_session = ac_mgmt.split("=", 1)[1]
                    b_ws_ch = WebSocket(aurl, mgmt_session, path=f"/api/v1/machine-channels/{scope}/ws/{conn_id}")
                    try:
                        b_graph_err = b_ws_ch.request(1, "graph_links_get", None)
                        assert b_graph_err.get("error", {}).get("code") == "authentication_required", b_graph_err
                    finally:
                        b_ws_ch.close()

                    # 2. A-owned normal management WS: start graph_settings_watch (activates remote catalog demand) -> sees B's real pane
                    ws = WebSocket(aurl, asession)
                    try:
                        watch_res = ws.request(9, "graph_settings_watch", None)
                        assert "result" in watch_res, watch_res
                        last_cat = None

                        def has_b_pane_in_catalog():
                            nonlocal last_cat
                            res = ws.request(10, "graph_remote_catalog_get", None)
                            last_cat = res
                            machines = (res.get("result") or {}).get("machines") or []
                            for m in machines:
                                if m.get("machine_id") == b_machine_id and m.get("available") is True:
                                    for p in m.get("panes") or []:
                                        if p.get("pane_id") == b_pane:
                                            return m
                            return None

                        try:
                            cat_b = wait_until(has_b_pane_in_catalog, 12.0, "live B pane in graph_remote_catalog_get")
                        except AssertionError as exc:
                            raise AssertionError(f"{exc}; last={last_cat!r}") from exc
                        assert cat_b["label"] == b_label, cat_b

                        # 3. Add remote node, move it, add A -> B cross-machine trigger link, pause & resume link
                        g0 = ws.request(11, "graph_links_get", None)["result"]
                        rev = g0["revision"]
                        remote_key = {"machine_id": b_machine_id, "pane_id": b_pane}

                        g1 = ws.request(
                            12,
                            "graph_links_update",
                            {
                                "base_revision": rev,
                                "operations": [
                                    {"op": "add_node", "key": remote_key, "x": 360.0, "y": 140.0},
                                    {"op": "move_remote_node", "key": remote_key, "x": 420.0, "y": 180.0},
                                    {
                                        "op": "add",
                                        "from": a_pane,
                                        "to": remote_key,
                                        "rule": {
                                            "kind": "trigger",
                                            "on": "done",
                                            "prompt": "remote ping",
                                            "output_lines": None,
                                            "when_busy": "wait",
                                        },
                                        "limit": 5,
                                    },
                                ],
                            },
                        )
                        assert "result" in g1, g1
                        g1_res = g1["result"]
                        assert len(g1_res.get("remote_nodes", [])) == 1, g1_res
                        rn = g1_res["remote_nodes"][0]
                        assert rn.get("x") == 420.0 and rn.get("y") == 180.0, rn
                        assert len(g1_res.get("links", [])) == 1, g1_res
                        link_id = g1_res["links"][0]["id"]
                        assert g1_res["links"][0]["from"] == a_pane and g1_res["links"][0]["to"] == remote_key, g1_res
                        rev = g1_res["revision"]

                        g2 = ws.request(
                            13,
                            "graph_links_update",
                            {"base_revision": rev, "operations": [{"op": "pause_link", "id": link_id, "paused": True}]},
                        )["result"]
                        assert g2["links"][0]["paused"] is True, g2
                        rev = g2["revision"]

                        g3 = ws.request(
                            14,
                            "graph_links_update",
                            {"base_revision": rev, "operations": [{"op": "pause_link", "id": link_id, "paused": False}]},
                        )["result"]
                        assert g3["links"][0]["paused"] is False, g3
                        rev = g3["revision"]

                        # 4. sodactl graph show --json and text mode succeed without decode error while remote nodes/links exist
                        cli_env = {**env, "SODA_SESSION": asession}
                        cli_json = subprocess.run(
                            [cli_bin, "graph", "show", "--json", "--url", aurl],
                            env=cli_env,
                            stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE,
                            text=True,
                            timeout=15,
                        )
                        assert cli_json.returncode == 0, (cli_json.returncode, cli_json.stderr)
                        cli_data = json.loads(cli_json.stdout)
                        assert len(cli_data.get("remote_nodes", [])) == 1, cli_data
                        assert len(cli_data.get("links", [])) == 1 and cli_data["links"][0]["to"] == remote_key, cli_data

                        cli_text = subprocess.run(
                            [cli_bin, "graph", "show", "--url", aurl],
                            env=cli_env,
                            stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE,
                            text=True,
                            timeout=15,
                        )
                        assert cli_text.returncode == 0, (cli_text.returncode, cli_text.stderr)
                        assert f"{b_machine_id[:8]}:{b_pane[:8]}" in cli_text.stdout, cli_text.stdout

                        # 5. Real Chromium adopted Vue renders remote B node & SVG edge with 0 pageErrors
                        vue_res = run_browser_graph_check(aurl, atoken, b_label, a_pane, b_machine_id, b_pane, link_id)

                        # 6. Physical SSH transport drop -> A retains remote_nodes/links -> Reconnect SSH -> catalog re-fetched -> remove link & node
                        execs_before = peer.executions
                        peer.transports[-1].close()

                        def b_unavailable():
                            machines = (ws.request(15, "graph_remote_catalog_get", None).get("result") or {}).get("machines") or []
                            matched = [m for m in machines if m.get("machine_id") == b_machine_id]
                            return len(matched) == 1 and matched[0].get("available") is False

                        wait_until(b_unavailable, 15.0, "B unavailable after SSH transport drop")
                        g_after_disc = ws.request(16, "graph_links_get", None)["result"]
                        assert g_after_disc["revision"] >= rev and len(g_after_disc["remote_nodes"]) == 1 and len(g_after_disc["links"]) == 1, g_after_disc
                        rev = g_after_disc["revision"]

                        reconn = subprocess.run(
                            [cli_bin, "machine", "reconnect", b_machine_id, "--url", aurl],
                            env=cli_env,
                            stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE,
                            text=True,
                            timeout=20,
                        )
                        assert reconn.returncode == 0, (reconn.returncode, reconn.stdout, reconn.stderr)
                    finally:
                        ws.close()

                    # Wait for machine B to return online over a fresh OpenSSH session
                    def machine_online():
                        if peer.executions <= execs_before:
                            return False
                        r = subprocess.run(
                            [cli_bin, "machine", "list", "--url", aurl],
                            env=cli_env,
                            stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE,
                            text=True,
                            timeout=10,
                        )
                        if r.returncode != 0:
                            return False
                        for m in json.loads(r.stdout).get("machines", []):
                            if m.get("id") == b_machine_id and m.get("status") == "online":
                                return True
                        return False

                    wait_until(machine_online, 25.0, "machine B online after SSH reconnect")

                    # Open a fresh graph watcher after reconnect so catalog demand probes B immediately
                    ws2 = WebSocket(aurl, asession)
                    try:
                        watch2 = ws2.request(20, "graph_settings_watch", None)
                        assert "result" in watch2, watch2

                        def has_b_pane_after_reconnect():
                            res = ws2.request(21, "graph_remote_catalog_get", None)
                            for m in (res.get("result") or {}).get("machines") or []:
                                if m.get("machine_id") == b_machine_id and m.get("available") is True:
                                    for p in m.get("panes") or []:
                                        if p.get("pane_id") == b_pane:
                                            return m
                            return None

                        wait_until(has_b_pane_after_reconnect, 25.0, "B pane in catalog after SSH reconnect")

                        g_clean = ws2.request(
                            22,
                            "graph_links_update",
                            {
                                "base_revision": rev,
                                "operations": [
                                    {"op": "remove", "id": link_id},
                                    {"op": "remove_node", "key": remote_key},
                                ],
                            },
                        )["result"]
                        assert g_clean.get("links") == [] and g_clean.get("remote_nodes", []) == [], g_clean
                    finally:
                        ws2.close()
            finally:
                peer.close()
            assert not peer.errors, peer.errors

    print(
        json.dumps(
            {
                "ok": True,
                "b_bridge_graph_rejected": True,
                "remote_catalog_and_crud_ok": True,
                "sodactl_graph_show_remote_ok": True,
                "vue_remote_graph": vue_res,
                "disconnect_persist_reconnect_cleanup_ok": True,
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
