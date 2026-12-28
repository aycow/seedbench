# Peripheral and audio coverage

**Supported** refers to the specified operations on the two modeled profiles. **Partial** means that important paths remain outside the model. **Experimental** features need independent validation. **Unverified** means there is insufficient evidence.

| Capability | Status | Scope |
|---|---|---|
| Internal flash, SRAM | Supported | Selected executable images and data placement. [Startup layouts](firmware.md) |
| QSPI | Partial | Stock application handoff and selected external flash initialization. No bootloader or general flash qualification. |
| SDRAM | Supported | Modeled 64 MiB region. Delay, RAM integrity and selected larger workloads. Timing and electrical behavior are unverified. |
| GPIO | Partial | Digital input, LED output, toggles, buttons and encoder transitions using selected pin aliases. |
| ADC | Partial | Normalized values on modeled inputs. No analog circuit or noise model. |
| DMA and DMAMUX | Partial | Selected stream and request behavior, including SAI TX and RX, half/full interrupts and circular buffers. |
| SAI | Partial | SAI1 stereo, selected 24-bit digital slot configuration. No claim about analog codec fidelity. |
| SPI | Partial | SPI1 blocking transmit exercised. Arbitrary attached devices remain unverified. |
| USART | Partial | Selected USART1 blocking TX and RX. Firmware waiting for a USB bridge can stall. |
| I2C | Unverified | I2C1 uses an approximate model. There is no general transaction qualification. |
| Timers | Partial | TIM2 and selected TIM5 interrupt behavior. No exact timer frequency claim. |
| USB host, device workflows and DFU | Unsupported | No simulated host enumeration or device flashing. |
| Desktop audio | Supported | Offline 48 kHz stereo, signed 16-bit PCM WAV, up to 120 seconds. |
| Fixed firmware blocks | Supported in reference matrix | The headless stereo matrix covers 4, 8, 16, 32, 48, 64 and 128 frames at 48 and 96 kHz. These 14 cases do not extend desktop import formats. |
| 44.1 kHz desktop input | Unsupported | Convert a copy to 48 kHz before importing. |
| Buffered file streaming | Experimental | Scheduling gaps and underruns can occur, particularly during startup. |
| Pipeline, cache and bus estimation | Experimental | [Calibrated callback estimates](../development/timing-model.md#seed3-hardware-validation) for selected Seed3 internal-memory paths. External SDRAM timing remains unverified. |

See [board selection](boards.md) and [execution architecture](../development/architecture.md).
