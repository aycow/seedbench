#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;
Switch bypass, mute;
Encoder dial;
GPIO indicator, pulse;
int steps = 2;

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    bypass.Debounce();
    mute.Debounce();
    dial.Debounce();
    steps += dial.Increment();
    if(steps < 0 || dial.Pressed()) steps = 0;
    if(steps > 4) steps = 4;
    const float gain = mute.Pressed() ? 0.f : bypass.Pressed() ? 1.f
        : board.adc.GetFloat(0) * board.adc.GetFloat(1) * (steps * 0.25f);
    board.SetLed(bypass.Pressed());
    indicator.Write(gain > 0.f);
    static unsigned phase = 0;
    pulse.Write((phase++ & 3) < 2);
    for(size_t c = 0; c < 2; ++c)
        for(size_t i = 0; i < frames; ++i)
            out[c][i] = in[c][i] * gain;
}

int main()
{
    board.Init();
    bypass.Init(seed::D0);
    mute.Init(seed::D1);
    dial.Init(seed::D2, seed::D3, seed::D4);
    indicator.Init(seed::D5, GPIO::Mode::OUTPUT);
    pulse.Init(seed::D6, GPIO::Mode::OUTPUT);
    AdcChannelConfig config[2];
    config[0].InitSingle(seed::A0);
    config[1].InitSingle(seed::A1);
    board.adc.Init(config, 2);
    board.adc.Start();
    board.StartAudio(Process);
    while(true)
        __WFI();
}
