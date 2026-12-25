# Virtual hardware

## Wire a signal indicator

1. Open **controls** from the project menu and stop the run. The example also drives D6, a pulse output that is initially unwired.
2. Press **A** to show the component library. Add a **Status LED** in an empty area. In Select mode, select it and name it Pulse.
3. Press **W**. Start at the part's small terminal and finish on the highlighted **D6** board contact. Hover to confirm the pin. Escape cancels a pending connection.
4. Return to **Interact**, then **Run**. Look in **Debug** for the indicator. D6 toggles every two callbacks. The desktop samples levels much more slowly and may miss transitions. Use the steady Signal LED on D5 to check the wiring approach.

## Choose the right kind of part

| Part | Connection and gesture |
|---|---|
| Potentiometer, expression pedal, ADC source | Assign a compatible analog input. Drag vertically, use Shift for fine adjustment or double-click to enter a value. |
| Toggle or digital input | Assign a digital input. Click to change the held state. Check active-low behavior in the firmware. |
| Push button | Hold the pointer down through the debounce interval. Release to open the switch. |
| Encoder | Connect A, B and push to distinct inputs. Drag or use the wheel for detents and click for push. Swap A and B if the direction is reversed. |
| LED, digital out, PWM monitor | Observe a pin that firmware drives. A sampled indicator cannot establish a physical frequency or electrical level. |

Each wire maps a logical signal. Power and ground are implicit. The editor checks compatible contacts and occupied aliases. An incompletely connected component is omitted from the runtime panel. Disconnect incompatible assignments before switching [boards](../compatibility/boards.md).

In **controls**, A0 is Gain, A1 is Expression, D0 is Bypass, D1 is Mute, D2/D3/D4 are encoder A/B/push and D5 is Signal. The board LED follows Bypass. In **Ambience**, A0 and A1 become Mix and Decay.
