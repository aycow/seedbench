#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

// Two feedback combs and an all-pass diffuser per channel.
struct Voice
{
    float a[1153], b[1327], diffuser[223];
    unsigned i, j, k;

    float Tick(float x)
    {
        float first = a[i], second = b[j];
        a[i] = x + 0.73f * first;
        b[j] = x + 0.67f * second;
        i = (i + 1) % 1153;
        j = (j + 1) % 1327;
        float mix = (first + second) * 0.125f;
        float wet = diffuser[k] - 0.5f * mix;
        diffuser[k] = mix + 0.5f * wet;
        k = (k + 1) % 223;
        return 0.5f * x + wet;
    }
};
Voice voices[2];

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    for(size_t c = 0; c < 2; ++c)
        for(size_t i = 0; i < frames; ++i)
            out[c][i] = voices[c].Tick(in[c][i]);
}

int main()
{
    board.Init();
    board.StartAudio(Process);
    while(true)
        __WFI();
}
