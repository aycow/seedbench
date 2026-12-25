"""Seed2 DFM logical pins. Numbers in PORTS are STM32 pad indices."""
PORTS = ("B12 C11 C10 C9 C8 D2 C12 G10 G11 B4 B5 B8 B9 B6 B7 C0 A3 B1 A7 A6 C1 "
         "C4 A5 A4 A1 A0 D11 G9 A2 B14 B15 C2 C3").split()
PADS = ("D9 E10 E9 E8 E7 E6 E5 B6 B2 B1 B4 B7 B8 B3 B5 C7 C1 C5 C4 C2 C3 C6 "
        "C9 C8 E1 E2 E3 D10 E4 B10 B9 C10 D8").split()
ANALOG = [*range(15, 26), 28, 31, 32]
CHANNELS = [10, 15, 5, 7, 3, 11, 4, 19, 18, 17, 16, 14, 12, 13]
PINS = {f"D{i}": port for i, port in enumerate(PORTS)}
PINS.update({f"A{i}": PORTS[n] for i, n in enumerate(ANALOG)}, LED="C7")


def line(pin):
    port = PINS[pin]
    return 16*(ord(port[0])-65) + int(port[1:])
