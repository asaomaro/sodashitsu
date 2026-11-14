# Owned vte 0.15.0

Apache-2.0 OR MIT; both original licenses retained. Archive/version/MSRV are recorded in tools/compat/terminal/attributes-modes-sources.json. Only src/ansi.rs changes: optional xterm_sgr (default false), xterm_soft_reset (default no-op), xterm_c0_linefeed (default false, C0 LF/VT/FF only). Defaults preserve the original attribute/color/linefeed dispatch; IND is separate. No new Attr variants, buffers, workers or host services.

Library source/manifests/README/licenses are retained; upstream standalone example assets are not shipped. Use workspace parser/default/compat tests. Audit vte-sha256.json/vte.patch before upgrading.
