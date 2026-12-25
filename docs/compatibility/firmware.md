# Firmware compatibility

Use the [loading guide](../getting-started/loading-firmware.md) for compiled ARM ELF files. The loader checks executable segments, architecture and the entry point. A recognized layout alone cannot guarantee support for the peripherals a program needs.

| Layout | Status | Entry contract |
|---|---|---|
| Internal flash | Supported | Entry in 128 KiB flash beginning at `0x08000000`. |
| Daisy SRAM application | Partial | Modeled handoff to stock vectors at `0x24000000`. |
| Daisy QSPI application | Partial | Modeled handoff to stock vectors at `0x90040000`. |
| Full bootloader, USB update, arbitrary custom layouts | Unsupported | No simulated DFU, bootloader execution or loading from raw binary dumps. |
| Stripped ELF | Partial | A valid loadable image can execute. Symbols, attribution and callback detection can be missing. |

The handoff checks stack and Thumb reset vectors and models selected boot information. It uses the unmodified application. SD cards, attached USB devices and other external assumptions still matter. See [peripheral coverage](peripherals.md).

## How to read the independent corpus

The historical compatibility campaign asked **27 functional questions**. Of the original selections, **23 passed directly**. Four required substitutions or another library revision.

| Original obstacle | What demonstrated the function |
|---|---|
| UART echo example waited for USB initialization | Separate blocking transmit and receive examples |
| Rotary effect callback incompatible with the current library | A historical library build and a separate reverb |
| BasicSynth depended on unsupported USB behavior | DaisyDrone for instrument behavior |
| ChorusVerb exceeded SRAM | Phantasmagoria for interactive processing |

The broader inventory included **41 distinct upstream application directories** and **17 additional builds**. **34** applications demonstrated the tested behavior. Some other attempts failed at compile or link time. Examples include missing MIDI members and a missing header. A failed build cannot produce an execution result.

Across both boards, **104 actual execution outcomes** comprised **96 supported and 8 unsupported**. The eight reflect four USB-dependent paths on both boards. **78** outcomes had reference PCM fingerprints. These figures describe a historical corpus, not the number of programs shipped or a success rate for unknown firmware. Community projects are separate from the [original demonstrations](../../examples/README.md).
