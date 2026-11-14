# Owned alacritty_terminal 0.26.0

Apache-2.0; original license/manifests retained. Archive identity is in tools/compat/terminal/sources.json. Changes are restricted to Cargo.toml (owned sibling vte), src/event.rs, src/term/{mod,cell,query}.rs and src/grid/{row,storage}.rs; all other source remains pinned. Audit kernel-sha256.json/kernel.patch.

Initial hooks: original-width callback, readonly inactive grid, opt-in non-reflow resize/pending-wrap clipping. Additional enable_xterm_compatibility is monotonic and survives RIS; default parsing/state semantics stay native. The opt-in supplies blink/overline/SGR21/DECSTR/reverse-wrap/cursor restore restrictions. Canonical wrapped-from-previous is fixed Row metadata independent of mutable end cells; EXPLICIT_SPACE distinguishes printed U+0020 from null blanks. Clone/move/resize/reset and erase/newline lifetimes follow the declared source contract. No side maps or new workers. Cell flags and diagnostic native_flags are u32; native binary serde/ABI is not a product persistence/wire format.

The finite facade does not invoke PTY/GUI/clipboard services. Full xterm/OS/live/ANSI compatibility and resource savings are not implied by these hooks. Re-run both width profiles, row lifecycle/default dispatch, budgets, checkpoint and compatibility matrix on every update.

Row storage uses safe Vec::swap rather than an upstream fixed-size swap. On the tested Linux ABI Cell is 24 bytes and Row is 40 bytes; these sizes are not an RSS estimate. Optional serde omits false row metadata and accepts older JSON with the field absent.

Mirror queries are separately enabled before input with Processor::new_xterm. event.rs/term/query.rs add synchronous borrowed controls and fixed snapshots; default listener is a no-op. Source mouse protocol/encoding and cursor/convertEol options have distinct lifetimes. Protected uses a cell flag for cursor/save/reset copies; selective erase is not completed. No query-side host services live in the kernel. Mode conversions reuse VTE's existing mapping.

A 16-byte provenance-preserving Cell storage candidate is independently tested in src/term/cell/storage.rs, currently behind cfg(test). Native Color values remain inline, rare data uses an Arc with guarded COW, and logical flag31 is separate from the private storage tag. Pointer integers and physical serde are not used. The production Cell is still 24 bytes until the semantic/accessor activation step.
