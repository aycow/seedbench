# Add a Workbench component

First decide whether the part drives an input or observes an output. Choose a matching existing pin role before adding a new signal kind.

1. Define the logical behavior in `hardware/board.py` and the panel schema in `hardware/config.schema.json`. Document defaults, ranges, polarity, pin ownership and the event sequence. Reject aliases that would occupy the same pad twice.
2. Update `desktop-native/src/model.rs` for project serialization, validation and panel generation. Keep old project files readable. Avoid emitting a partly wired component.
3. Review `workbench.rs`, `hardware.rs` and `routes.rs` in that directory. Align terminal hit targets with the artwork. Give interactive state a keyboard alternative, a visible value and a clear reset. Test drag, zoom, selection, wiring, undo and save/reopen.
4. Runtime textures belong under `desktop-native/assets/hardware`. The editable scene recipes are in `hardware-assets/scripts`. Use the [artwork guide](../../hardware-assets/README.md) for regeneration and validation. Preserve original source and attribution. No Blender install is needed to run the app.
5. Add a small firmware test that reads or drives the chosen pin. Check that the same pin changes in Debug, replay the control sequence and compare deterministic output where applicable. Run the [asset and desktop checks](testing.md).

Avoid adding a decorative component that appears to change the board but has no firmware-visible effect.
