#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

constexpr size_t taps = 256;
float DSY_SDRAM_BSS history[2][taps];
size_t cursor;

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    for(size_t i = 0; i < frames; ++i)
    {
        for(size_t c = 0; c < 2; ++c)
        {
            out[c][i] = history[c][cursor];
            history[c][cursor] = in[c][i];
        }
        cursor = (cursor + 1) % taps;
    }
}

int main()
{
    board.Init();
    for(auto& channel : history)
        for(auto& sample : channel)
            sample = 0.f;
    board.StartAudio(Process);
    while(true)
        __WFI();
}
