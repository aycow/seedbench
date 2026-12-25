"""Independent projects. No case metadata is consumed by the emulator."""

from pathlib import Path
import os

ROOT = Path(__file__).resolve().parents[1]
LAB = Path(os.environ.get("DAISY_LAB", ROOT.parent / "IndependentLab")).resolve()
OUT = ROOT / "out/compat"
REPOS = {
    "vintage": ("electro-smith/libDaisy", "3dda55e9ed55a2f8b6bc4fa6aa2c7ae134c317ab"),
    "DaisyDrone": ("cutlasses/DaisyDrone", "0ab23fc9c9dd353133e50238fee1de0b629b2555"),
    "song-naga-takshaka": (
        "wendallsan/song-naga-takshaka",
        "2f36ee61985987a147b92851964b9f433cf97075",
    ),
    "DaisyExamples": (
        "electro-smith/DaisyExamples",
        "728e93d2fa213df4e2b74160fa02f0f146fede87",
    ),
    "HothouseExamples": (
        "clevelandmusicco/HothouseExamples",
        "1df6170b35c9b340e7fa609e5df65a9f28354a64",
    ),
    "FunBox": ("GuitarML/FunBox", "c0409dde8e381027688f3cc212951c605247a18f"),
    "daisy-leslie-effect": (
        "robharper/daisy-leslie-effect",
        "a2d28c190f38bccbf0ccabffc70f7840e6951c3e",
    ),
    "Terrarium": ("PedalPCB/Terrarium", "cd6c80dec6c98a44d88ce1ae44c623a88d95649d"),
    "Phantasmagoria": (
        "FuzzyLotus/Phantasmagoria",
        "9fe6081128b7b01e95e9386c3acac2c3669dffb8",
    ),
    "v7.1.0": ("electro-smith/libDaisy", "15e1dd53368f23c4207ecc4b17ce1a529166fa5a"),
    "v5.4.0": ("electro-smith/libDaisy", "ae9b45e2927aafba5f261f2ff36e3f41ae74d019"),
}
LIB = "DaisyExamples/libDaisy"
DSP = "DaisyExamples/DaisySP"
EX = LIB + "/examples/"
HH = "HothouseExamples/src/"
SEED = "DaisyExamples/seed/"
CASES = {
    "A01": SEED + "Blink",
    "A02": SEED + "bypass",
    "A03": SEED + "Knob",
    "A04": SEED + "Button",
    "A05": "DaisyExamples/pod/Encoder",
    "A06": EX + "uart/DmaReceive-SerialEcho",
    "A07": EX + "TIM_SingleCallback",
    "A08": EX + "SPI/SpiBlockingTransmit",
    **{
        f"B{i:02}": SEED + "DSP/" + s
        for i, s in enumerate(
            "oscillator adenv svf delayline reverbsc chorus compressor overdrive".split(),
            1,
        )
    },
    "C01": HH + "MisterTweedy",
    "C02": HH + "EchoKing",
    "C03": "daisy-leslie-effect",
    "C04": HH + "BasicSynth",
    "C05": "FunBox/software/Experiments/ChorusVerb",
    "D01": SEED + "Ram",
    "D02": HH + "BasicMultiDelay",
    "D03": "DaisyExamples/pod/Looper",
    "E01": EX + "AudioPassthru",
    "E02": EX + "AudioOutput",
    "E03": EX + "BootloaderBlink",
    "X14": EX + "uart/Blocking_Receive",
    "X01": EX + "uart/Blocking_Transmit",
    "X02": EX + "Encoder",
    "X03": "Phantasmagoria",
    "X04": HH + "BasicTremolo",
    "X05": SEED + "Drum",
    "X12": "DaisyDrone",
    "X13": "song-naga-takshaka",
    "X08": "FunBox/software/Experiments/Granular",
    "X09": "FunBox/software/Experiments/FmSynth",
    "X10": HH + "LibreVerb",
    "X11": "FunBox/software/Experiments/SamplerTest",
    "X06": HH + "BasicChorus",
    "X07": HH + "BasicSpringReverb",
}
VARIANTS = {
    "C03-vintage": "C03",
    "X13-includes": "X13",
    "C05-pinned": "C05",
    **{
        "A02-" + o: "A02"
        for o in (
            "O0",
            "O2",
            "O3",
            "Os",
            "stripped",
            "nodebug",
            "v5.4.0",
            "v7.1.0",
            "sram",
            "qspi",
        )
    },
    "B01-v7.1.0": "B01",
    "B01-stripped": "B01",
    "B01-sram": "B01",
    "B01-qspi": "B01",
}


def image(key):
    return OUT / key / "upstream.elf"
