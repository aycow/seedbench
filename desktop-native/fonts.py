"""Optional typography setup. Run from a network-enabled prepared checkout."""
from hashlib import sha256
from pathlib import Path
from urllib.request import urlopen

base = "https://raw.githubusercontent.com/JetBrains/JetBrainsMono/v2.304/"
directory = Path(__file__).resolve().parents[1] / ".deps"
directory.mkdir(exist_ok=True)
for source, filename, digest in [
    ("OFL.txt", "JetBrainsMono-OFL.txt", "30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad"),
    ("fonts/ttf/JetBrainsMono-Regular.ttf", "JetBrainsMono-Regular.ttf",
     "a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f"),
]:
    target = directory / filename
    if target.exists() and sha256(target.read_bytes()).hexdigest() == digest:
        continue
    with urlopen(base + source, timeout=45) as response:
        data = response.read()
    if sha256(data).hexdigest() != digest:
        raise ValueError("Unexpected content for " + source)
    target.write_bytes(data)
