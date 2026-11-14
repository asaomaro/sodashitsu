# Owned vte 0.15.0

License: Apache-2.0 OR MIT; both original licenses retained. Source archive/version/MSRV are recorded in tools/compat/terminal/attributes-modes-sources.json. Only src/ansi.rs differs: optional Handler::xterm_sgr (default false) before each outer SGR parameter dispatch, optional Handler::xterm_soft_reset (default no-op) for CSI ! p. The original color iterator and default Attr dispatch remain intact. No new Attr variants, queues, timers or host services.

The library source and manifests/README/licenses are copied; upstream standalone example assets are not shipped here. Use the workspace facade's parser/default/compatibility tests. Audit vte-sha256.json and vte.patch before upgrading.
