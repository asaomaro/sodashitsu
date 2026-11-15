# Owned vte 0.15.0

Apache-2.0 OR MIT; original licenses/manifests retained. The root recorded pinned upstream source identity in .aidev/works/20261115-native-terminal-engine/research-upstream.json. Unused old oracle/hash/patch inventories and the notice for the removed xterm Params have been deleted. Original VTE licenses remain.

There is one native Params/UTF8 parser path. XtermParams, new_xterm, raw callbacks, UTF16 limits and optional compatibility hooks have been removed. Modified upstream source is lib.rs and ansi.rs. Normal Handler/Event extensions cover bounded complete DECRQSS, cwd/progress, private status, cell metrics and soft reset; SGR blink/overline are normal attributes.

OSC is bounded to 64KiB with std and the existing const capacity without std, with at most 16 fields. Overflow discards the entire message. OSC commits at BEL or complete ST (ESC-backslash); DCS waits for complete ST before committing; CAN/SUB/invalid ESC cancels. DECRQSS keys are at most 16 ASCII bytes; invalid/overflow bodies are ignored. Pending parser state survives fragmented input and Session journal replay. No workers or host services are added. Native hand-authored parser tests and isolated no_std+ansi compilation replace old source-oracle equality acceptance.
