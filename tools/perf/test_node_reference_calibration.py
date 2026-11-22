#!/usr/bin/env python3
import argparse
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import MagicMock, patch

import linux_node_idle as node_idle
import linux_tab_idle as common
import node_reference_artifact as artifact


class NodeCalibrationFailureTests(unittest.TestCase):
    def test_broken_setup_input_does_not_leave_either_process_running(self):
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            addon = source / "packages/server/node_modules/node-pty/prebuilds/linux-x64/pty.node"
            addon.parent.mkdir(parents=True)
            addon.touch()
            server = MagicMock()
            server.poll.return_value = None
            setup = MagicMock()
            setup.stdin.flush.side_effect = BrokenPipeError("flush failed")
            setup.stdin.close.side_effect = BrokenPipeError("close failed")

            def process(argv, **kwargs):
                if argv[2] == "serve":
                    kwargs["stdout"].write(b"soda: open http://127.0.0.1/#token=isolated\n"
                                           b"soda: (token rendered)\n")
                    return server
                return setup

            settings = {"columns": 132, "rows": 43, "scrollback": 5000}
            with patch.object(node_idle.subprocess, "Popen", side_effect=process):
                with self.assertRaisesRegex(BrokenPipeError, "flush failed"):
                    with node_idle.observed_node_tab(Path("/bin/false"), 1, settings, source=source):
                        self.fail("broken size owner must prevent sampling")

            setup.wait.assert_called_once()
            setup.stdout.close.assert_called_once()
            server.terminate.assert_called_once()
            server.wait.assert_called_once()

    def test_non_object_package_metadata_at_end_preserves_raw_samples(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            source.mkdir()
            addon = source / "packages/server/node_modules/node-pty/prebuilds/linux-x64/pty.node"
            addon.parent.mkdir(parents=True)
            addon.touch()
            (addon.parents[2] / "package.json").write_text('{"version": "1"}')
            compiler = source / "node_modules/typescript/package.json"
            compiler.parent.mkdir(parents=True)
            compiler.write_text('{"version": "1"}')
            package = source / "package.json"
            package.write_text('{"packageManager": "pnpm@1"}')
            (source / "pnpm-lock.yaml").touch()
            for tree in artifact.BUILT_TREES:
                folder = source / tree
                folder.mkdir(parents=True)
                (folder / "output").touch()
            archive = root / "reference-source.tar"
            archive.touch()
            binary = root / "node"
            binary.touch()
            output = root / "result.json"
            args = argparse.Namespace(binary=binary, commit=artifact.REFERENCE, quick=True, out=output)

            def identify(candidate):
                record = artifact.identify(archive, source, candidate)
                return record["node"]["sha256"]

            def take_trial(_binary, _settings, panes, _index, _samples, _warmup, *, observe):
                package.write_text("null")
                return {"panes": panes, "failure": None, "collector": {"trial": {"samples": [1, 2]}}}

            def command(argv, **_kwargs):
                if argv[0] == "git":
                    return artifact.REFERENCE + "\n"
                return '{"version": "1", "abi": "1"}'

            with patch.object(artifact.subprocess, "check_output", side_effect=command):
                with patch.object(common, "take_trial", side_effect=take_trial):
                    with patch.object(common, "print", create=True):
                        self.assertEqual(common.calibration(args, identify=identify), 3)

            result = json.loads(output.read_text())
            self.assertEqual(result["artifactIntegrityFailure"], "artifact unreadable at the end of calibration")
            self.assertIsNone(result["artifactChanged"])
            self.assertTrue(all(row["samples"] == 0 for row in result["summary"]))
            self.assertEqual(result["trials"][0]["collector"]["trial"]["samples"], [1, 2])


if __name__ == "__main__":
    unittest.main()
