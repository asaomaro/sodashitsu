# Owned vte 0.15.0

Apache-2.0 OR MIT; original licenses/manifests retained. Additional xterm parameter-contract notice is in LICENSE-xterm. Archive/version/MSRV are recorded in tools/compat/terminal/attributes-modes-sources.json and query-metadata-sources.json.

Original opt-in SGR/DECSTR/C0 hooks remain. std-only Processor::new_xterm/Parser::new_xterm adds fixed independent u32 main32/sub32 parameters, raw OSC delimiters/success, selected DCS UTF8 payload/success, and CSI/ESC callbacks. The default constructor/handler dispatch and no-std build retain native semantics. Optional callbacks default false/no-op. Opt-in DCS consumes UTF8 bytes, so callers normalize Unicode C1 controls before parsing rather than interpreting continuation bytes as C1.

Only selected DCS retains a body, bounded by 10000000 UTF16 units. OSC raw storage is still subject to the finite facade's cumulative input admission; this is not an indefinite live parser or exact RSS bound. No workers or host services are added. Modified upstream files are src/lib.rs and src/ansi.rs; src/xterm_params.rs is owned implementation. Other imported source remains pinned. Audit vte-sha256.json/vte.patch and default/opt-in/fragment/cfg tests before upgrading.
