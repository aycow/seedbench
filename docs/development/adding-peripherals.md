# Add a modeled peripheral

Start with a small original firmware example and a specific observation, such as a timer interrupt that should toggle an LED. Keep the compiler, ELF digest, board and initial state fixed between runs.

1. Identify the failing instruction, register address, width and expected side effect. Cite the applicable register description and firmware initialization code. Check for an existing compatible Renode model.
2. Inspect `platforms/seed-common.repl` and the board-specific descriptions. Keep addresses, aliases, IRQ lines, straps and board wiring there. Put reusable register behavior in `peripherals/`. Keep host files and audio conversion in `audio/`.
3. Implement the required reset state, read and write masks, event ordering, enable conditions and IRQ clearing. Account for clock and DMA dependencies. Specify behavior for unsupported accesses.
4. Exercise the real polling loop. Add a timeout, record the first unexpected access and test both the supported and disabled paths. Never patch the ARM image or jump over initialization to obtain a pass.
5. Run the [regressions](testing.md) for both profiles. Include the expected interrupt or sample sequence, image digest and remaining limitations. Verify [coverage](../compatibility/peripherals.md) reflects exactly what was observed.

For timing changes, separate register-level correctness from assumptions about physical latency. Submit only minimal, redistributable source and synthetic inputs.
