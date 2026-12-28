// SPDX-License-Identifier: Apache-2.0
// This firmware targets the SeedBench virtual board models only.
// No SDK headers, startup objects, or runtime libraries are used.
using Word = unsigned int;
using Half = unsigned short;
static_assert(sizeof(Word) == 4 && sizeof(Half) == 2, "Requires 32-bit ARM");

constexpr Word bit(unsigned n) { return 1u << n; }
inline volatile Word& reg(Word address) {
    return *reinterpret_cast<volatile Word*>(address);
}
constexpr Word rcc = 0x58024400, gpioB = 0x58020400, gpioC = 0x58020800,
               gpioD = 0x58020c00, sai = 0x40015800, adc = 0x40022000,
               dma = 0x40020000, mux = 0x40020800;
constexpr unsigned frames = 48, words = frames * 4;
static volatile Half knobs[2];
static volatile Word rx[words], tx[words];

static void stream(unsigned id, Word trigger, Word peripheral, Word buffer,
                   unsigned count, Word config) {
    const Word base = dma + 0x10 + id * 0x18;
    reg(mux + 4 * id) = trigger;
    reg(base + 4) = count;
    reg(base + 8) = peripheral;
    reg(base + 12) = buffer;
    reg(base) = config | bit(10) | bit(8) | bit(0);  // increment, circular, enable
}

static void controls_init() {
    reg(rcc + 0xe0) |= bit(1) | bit(2) | bit(3);
    reg(rcc + 0xd8) |= bit(5) | bit(0); // ADC12, DMA1
    reg(gpioB) &= ~(3u << 24);          // PB12, D0 bypass
    reg(gpioC) = (reg(gpioC) & ~((0x3ffu << 16) | (3u << 14))) |
                 bit(14) | bit(24) | 3; // PC8..11 inputs, PC7 LED, PC12 pulse, PC0 analog
    reg(gpioD) = (reg(gpioD) & ~(3u << 4)) | bit(4); // PD2, D5 Signal
    stream(2, 9, adc + 0x40, Word(knobs), 2, bit(11) | bit(13));
    reg(adc + 8) = bit(28);                    // regulator
    reg(adc + 0x1c) = bit(10) | bit(15);       // A0 and A1
    reg(adc + 0x30) = 1 | (10 << 6) | (15 << 12);
    reg(adc + 0x0c) = bit(10) | 3;             // rising trigger, circular DMA
    reg(adc + 8) |= bit(0);
    reg(adc + 8) |= bit(2);
}

static void audio_init() {
    reg(rcc + 0xf0) |= bit(22);
    // 16 MHz / 6 * 295 / 16 / 4 / 256 = 48014.3 modeled stereo frames/s.
    reg(rcc + 0x28) = (6u << 20) | (4 << 4) | 2;
    reg(rcc + 0x40) = 294 | (15 << 9);
    reg(rcc + 0x50) = 2;
    reg(rcc) |= bit(16) | bit(28);
    const Word wide = bit(12) | bit(14); // word transfers
    stream(0, 87, sai + 0x20, Word(tx), words, wide | bit(6));
    stream(1, 88, sai + 0x40, Word(rx), words, wide | bit(4) | bit(3));
    reg(0xe000e100) = bit(12); // RX half and complete IRQ
    for (Word block = sai + 4; block <= sai + 0x24; block += 32) {
        reg(block + 8) = bit(17) | bit(16) | (31 << 8) | 63;
        reg(block + 12) = (3 << 16) | bit(8) | bit(7);
    }
    constexpr Word format = (4 << 20) | bit(17) | bit(16) | (6 << 5);
    reg(sai + 0x24) = format | bit(10) | 3; // synchronous receiver
    reg(sai + 4) = format;                   // transmitter, slot clock
}

static inline float knob(unsigned n) {
    return float(knobs[n]) * (1.f / 65536.f);
}

#if defined(ECHO)
constexpr Word ringSize = 16384;
__attribute__((section(".delay"))) static float ring[2][ringSize];
static Word writeHead;
#endif
#if defined(CONTROLS)
static unsigned trim, phase;
static bool lastA;
static float gain_setting() {
    const Word ports = reg(gpioC + 0x10);
    const bool bypass = !(reg(gpioB + 0x10) & bit(12));
    const bool mute = !(ports & bit(11));
    const bool a = ports & bit(10), b = ports & bit(9);
    if (lastA && !a) {
        if (b && trim) --trim;
        if (!b && trim < 4) ++trim;
    }
    lastA = a;
    if (!(ports & bit(8))) trim = 0;
    float gain = mute ? 0.f : bypass ? 1.f : knob(0) * knob(1) * (0.25f * trim);
    reg(gpioC + 0x14) = (bypass ? bit(7) : 0) | ((phase++ & 2) ? 0 : bit(12));
    reg(gpioD + 0x14) = gain > 0 ? bit(2) : 0;
    return gain;
}
#endif

#ifndef DIAGNOSTIC
__attribute__((noinline, noclone))
void Process(const float* const* input, float** output, unsigned count) {
#if defined(CONTROLS)
    const float gain = gain_setting();
#elif defined(FILTER)
    static float history[2];
    const float coefficient = 0.01f + 0.94f * knob(0);
    const float gain = knob(1);
#elif defined(ECHO)
    const Word lag = 2400 + Word(knob(0) * 12000.f);
    const float feedback = 0.85f * knob(1);
#endif
    for (unsigned i = 0; i < count; ++i) {
        for (unsigned c = 0; c < 2; ++c) {
            const float x = input[c][i];
#if defined(CONTROLS)
            output[c][i] = x * gain;
#elif defined(FILTER)
            history[c] += coefficient * (x - history[c]);
            output[c][i] = history[c] * gain;
#elif defined(ECHO)
            const float delayed = ring[c][(writeHead - lag) & (ringSize - 1)];
            ring[c][writeHead] = x + feedback * delayed;
            output[c][i] = 0.5f * (x + delayed);
#elif defined(PASSTHROUGH)
            output[c][i] = x;
#else
#error Unknown program
#endif
        }
#if defined(ECHO)
        writeHead = (writeHead + 1) & (ringSize - 1);
#endif
    }
}
#endif

extern "C" void DMA1_Stream1_IRQHandler() {
#ifndef DIAGNOSTIC
    Word flags = reg(dma) & (3u << 10);
    reg(dma + 8) = flags;
    if (!flags) return;
    const unsigned base = (flags & bit(10)) ? 0 : frames * 2;
    float in[2][frames], out[2][frames];
    const float* src[2] = {in[0], in[1]};
    float* dst[2] = {out[0], out[1]};
    for (unsigned i = 0; i < frames; ++i)
        for (unsigned c = 0; c < 2; ++c) {
            int sample = int(rx[base + 2 * i + c] << 8) >> 8;
            in[c][i] = sample * (1.f / 8388608.f);
        }
    Process(src, dst, frames);
    for (unsigned i = 0; i < frames; ++i)
        for (unsigned c = 0; c < 2; ++c) {
            float x = out[c][i];
            x = x < -1.f ? -1.f : (x >= 1.f ? 8388607.f / 8388608.f : x);
            tx[base + 2 * i + c] = Word(int(x * 8388608.f)) & 0xffffff;
        }
#endif
}

extern "C" int main() {
    controls_init();
#ifdef CONTROLS
    trim = 2;
    lastA = true;
#endif
#ifdef ECHO
    // The virtual profiles map SDRAM directly. Clear it before using either delay line.
    for (unsigned i = 0; i < ringSize; ++i)
        ring[0][i] = ring[1][i] = 0.f;
#endif
#ifdef DIAGNOSTIC
    while (true) {
        reg(gpioC + 0x14) = knobs[0] >= 32768 ? bit(7) : 0;
        reg(gpioD + 0x14) = knobs[1] >= 32768 ? bit(2) : 0;
        for (volatile unsigned n = 0; n < 12000; ++n) {}
    }
#else
    audio_init();
    while (true) asm volatile ("wfi");
#endif
}

