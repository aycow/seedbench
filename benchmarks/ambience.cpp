#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

// Two feedback combs and an all-pass diffuser per channel.
struct Voice
{
    float a[1153], b[1327], diffuser[223];
    unsigned i, j, k;

    float Tick(float x, float blend, float decay)
    {
        float first = a[i], second = b[j];
        a[i] = x + decay * first;
        b[j] = x + 0.9f * decay * second;
        i = (i + 1) % 1153;
        j = (j + 1) % 1327;
        float mix = (first + second) * 0.125f;
        float wet = diffuser[k] - 0.5f * mix;
        diffuser[k] = mix + 0.5f * wet;
        k = (k + 1) % 223;
        return (1.f - blend) * x + blend * wet;
    }
};
Voice voices[2];

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    const float blend = board.adc.GetFloat(0);
    const float decay = 0.12f + 0.72f * board.adc.GetFloat(1);
    for(size_t c = 0; c < 2; ++c)
        for(size_t i = 0; i < frames; ++i)
            out[c][i] = voices[c].Tick(in[c][i], blend, decay);
}

int main()
{
    board.Init();
    AdcChannelConfig config[2];
    config[0].InitSingle(seed::A0);
    config[1].InitSingle(seed::A1);
    board.adc.Init(config, 2);
    board.adc.Start();
    board.StartAudio(Process);
    while(true)
        __WFI();
}

