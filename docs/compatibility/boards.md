# Board profiles

| Profile | Status | What changes |
|---|---|---|
| Daisy Seed3 | Supported for the covered digital workloads | Default desktop project. PD3 and PD4 high select the corresponding initialization branch. |
| Seed2 DFM | Supported for the covered digital workloads | PD4 low selects DFM behavior. Additional modeled D31, D32, A12 and A13 assignments are available. |

Both use an STM32H750 Cortex-M7 model, a digital stereo codec path, internal memory, SDRAM and selected external flash behavior. The same ARM program can take different initialization branches according to the selected board. The default for some command-line fixtures remains DFM. Record the board when comparing results.

Stop execution before changing the profile in Workbench. If a wire uses a contact unavailable on the new board, disconnect that assignment first. Recheck active-low inputs and any assumed pin aliases. The board view helps assign logical signals. It cannot establish safe electrical connections to hardware.

See [firmware layouts](firmware.md), [peripheral coverage](peripherals.md) and [known limits](limitations.md).
