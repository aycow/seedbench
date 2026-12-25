"""Separate transport, callback instruction costs and theoretical cycle budgets."""
from statistics import mean

from audio import wavcheck as wav


def sample_rate(clock, sai):
    # HSE to integer PLL3P, SAI master divider and oversampling ratio.
    source, pll, cr = clock["pll_source"], clock["pll3"], sai["a_cr1"]
    m, n, p = (source >> 20) & 63, (pll & 511) + 1, ((pll >> 9) & 127) + 1
    if not (m and source & 3 == 2 and clock["sai_selector"] & 7 == 2 and sai["slot_hz"]):
        return None
    return 16_000_000 * n / m / p / max(1, (cr >> 20) & 63) / (512 if cr & (1 << 26) else 256)


def analyze(cpu, devices, cpi=None):
    sai, dma, clock = (devices[k] for k in ("sai", "dma", "clock"))
    channels = ((sai["a_slot"] >> 8) & 15) + 1
    rate = sample_rate(clock, sai)
    frames, remainder = divmod(dma["rx_length"], 2 * channels)
    if remainder:
        frames = 0
    nominal = min((8000, 16000, 32000, 48000, 96000), key=lambda r: abs(r - rate)) if rate else None
    if nominal and abs(nominal - rate) > nominal * 0.01:
        nominal = None
    budget = clock["core_hz"] * frames / rate if frames and rate else None
    expected = dma["rx_words"] // (frames * channels) if frames else None
    samples = cpu["callbacks"]
    costs = [s["instructions"] for s in samples if s["instructions"] is not None]
    tracked = cpu["callback_address"] is not None
    block_ns = frames * 1e9 / rate if rate and frames else None
    # A last boundary can precede the ISR at the stop instant. Only count
    # a missed start once its entire following block period has elapsed.
    missing = max(0, expected - len(samples) - 1) if expected is not None and tracked else None
    gaps = [i for i in range(1, len(samples)) if block_ns and
            samples[i]["start_ns"] - samples[i-1]["start_ns"] > 1.5 * block_ns]
    errors = []
    if not frames or not rate or not sai["slots"]:
        errors.append("audio configuration inactive or unsupported")
    if dma["tx_errors"] or dma["rx_errors"]:
        errors.append("DMA transfer error")
    if dma["rx_length"] != dma["tx_length"]:
        errors.append("asymmetric stream lengths")
    if "dmamux" in devices:
        mux = devices["dmamux"]
        if (mux["c0cr"], mux["c1cr"]) != (87, 88):
            errors.append("unexpected DMAMUX routing or unsupported synchronization")
    if frames and "rx_wraps" in dma:
        for channel, key in enumerate(("tx", "rx")):
            length = dma[key+"_length"]
            words = dma[key+"_words"]
            if (not length or dma[key+"_wraps"] != words // length
                    or dma[f"s{channel}_ndtr"] != length - words % length):
                errors.append(f"{key} reload or NDTR discrepancy")
    if sai["underruns"] or sai["overruns"]:
        errors.append("SAI FIFO discontinuity")
    if sai["slots"] and (dma["tx_words"] != sai["slots"] + 1 or dma["rx_words"] != sai["slots"]):
        errors.append("slot/transfer discontinuity")
    if gaps or missing:
        errors.append("callback interval or count deficit")
    if any(s["frames"] != frames for s in samples):
        errors.append("callback argument disagrees with DMA geometry")
    if tracked and expected is not None and len(samples) > expected:
        errors.append("extra callback starts")
    stats = dict(min=min(costs), mean=mean(costs), max=max(costs)) if costs else None
    estimated = {k: v * cpi for k, v in stats.items()} if stats and cpi else None
    # Renode 1.17.1 BaseClockSource rounds each deadline up and clears
    # the fractional residual on firing a period-one ClockEntry.
    slot_hz = sai["slot_hz"]
    slot_ns = (10**9 + slot_hz - 1) // slot_hz if slot_hz else None
    return dict(configured_hz=rate, nominal_hz=nominal, simulated_hz=slot_hz / channels,
                scheduled_hz=1e9 / (slot_ns * channels) if slot_ns else None,
                frames_per_block=frames or None, theoretical_cycles_per_block=budget,
                nominal_cycles_per_block=clock["core_hz"] * frames / nominal if nominal and frames else None,
                block_period_ns=block_ns, callback_instructions=stats, assumed_cpi=cpi,
                estimated_callback_cycles=estimated, completed=len(costs), started=len(samples),
                rx_boundaries=expected, missed_starts_lower_bound=missing,
                late_start_indices=gaps, issues=errors)


def verify_samples(reference, capture, latency):
    rate = wav.sample_rate(capture)
    expected = wav.read(reference, rate)
    actual = wav.read(capture, rate)
    first, mismatches, peak = None, 0, 0
    for i, (a, b) in enumerate(zip(expected, actual[latency:])):
        err = max(abs(a[0] - b[0]), abs(a[1] - b[1]))
        if err:
            if first is None:
                first = i
            mismatches += 1
        peak = max(err, peak)
    delta = len(actual) - latency - len(expected)
    prefix = any(any(f) for f in actual[:latency])
    return dict(first_difference=first, mismatched_frames=mismatches, peak_lsb=peak,
                length_delta=delta, nonzero_prefix=prefix, latency_frames=latency,
                passed=not (mismatches or delta or prefix))


def summary(audio):
    print("Audio nominal / PLL / timer setting / scheduled Hz", audio["nominal_hz"],
          audio["configured_hz"], audio["simulated_hz"], audio["scheduled_hz"],
          "frames/block", audio["frames_per_block"])
    print("Theoretical cycle budget per block", audio["theoretical_cycles_per_block"])
    print("Completed callbacks", audio["completed"], "instruction counts", audio["callback_instructions"])
    if audio["assumed_cpi"]:
        print("Estimated cycles assuming CPI", audio["assumed_cpi"], audio["estimated_callback_cycles"])
    print("Missed starts (lower bound)", audio["missed_starts_lower_bound"], "issues", audio["issues"])
    if "comparison" in audio:
        print("Reference comparison", audio["comparison"])
    print("Renode timing is simulated. Cycle estimates do not measure hardware.")
