from unittest import TestCase
from unittest.mock import Mock, patch

from linux_direct_viewer import verify_connections

URL = "http://127.0.0.1:4096"
SERVER = "0100007F:1000"
TUI = "0100007F:8421"
OWNER = "0100007F:8422"
RELAY = "0100007F:8423"


class DirectConnections(TestCase):
    def trace(self, upstream, tui=None, owner=OWNER):
        sockets = {101: [(SERVER, client) for client in upstream],
                   102: [(TUI, SERVER if tui is None else tui)], 103: [(owner, SERVER)]}
        with patch("linux_direct_viewer.established", side_effect=sockets.__getitem__):
            verify_connections(URL, 101, 102, 103)

    def test_only_the_owned_direct_connections_match(self):
        self.trace([TUI, OWNER])

    def test_test_relay_does_not_count_as_the_tui(self):
        with self.assertRaisesRegex(ValueError, "did not connect directly"):
            self.trace([RELAY, OWNER], tui=RELAY)

    def test_missing_duplicate_and_extra_connections_fail(self):
        for connections in ([TUI], [TUI, OWNER, RELAY], [TUI, TUI]):
            with self.subTest(connections=connections), self.assertRaisesRegex(ValueError, "directly"):
                self.trace(connections)
        with self.assertRaisesRegex(ValueError, "separate PIDs"):
            verify_connections(URL, 101, 102, 102)

    def test_authenticated_rpc_extra_is_verified_even_when_it_shares_the_owner_pid(self):
        sockets = {101: [(SERVER, TUI), (SERVER, OWNER), (SERVER, RELAY)],
                   102: [(TUI, SERVER)], 103: [(OWNER, SERVER), (RELAY, SERVER)]}
        probe = Mock()
        probe.getsockname.return_value = ("127.0.0.1", 0x8423)
        probe.getpeername.return_value = ("127.0.0.1", 4096)
        with (patch("linux_direct_viewer.established", side_effect=sockets.__getitem__),
              patch("linux_direct_viewer.os.getpid", return_value=103)):
            verify_connections(URL, 101, 102, 103, extra=probe)
            probe.getpeername.return_value = ("127.0.0.1", 9000)
            with self.assertRaisesRegex(ValueError, "RPC probe did not connect directly"):
                verify_connections(URL, 101, 102, 103, extra=probe)
