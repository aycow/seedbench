# Memory

![Memory workspace displaying the ELF allocation layout](../images/memory.webp)

Load a firmware ELF and open **Memory**. Static inspection is available before running the program.

1. Select a region on the left. Check its capacity and footprint. Compare allocated sections with reserved space.
2. Inspect **Largest symbols**. Tile areas are relative to the displayed symbols. Click a tile or type a name into **Symbol inspection**. Clear the filter to restore the list.
3. For a concrete example, load **delay** and look for `history` in SDRAM. The two 256-sample float buffers occupy 2,048 bytes before any surrounding alignment.
4. To add runtime observations, stop execution and use **Performance → Instruction profile → Capture instruction profile**. Return to Memory to inspect the minimum sampled stack pointer and observed depth.

Static placement does not tell you whether external RAM initialized correctly. CPU observations cover only the captured execution. Sampled stack depth is a lower bound. Neither heap liveness nor free memory at all future times can be inferred.

Missing symbols often indicate a stripped ELF. Use the original symbol-rich build and verify its identity against the program you intended to inspect. For modeled cache and DMA effects see [Performance](performance.md).
