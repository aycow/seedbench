#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

// Stable second-order section, direct form II transposed.
float state[2][2];

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    for(size_t c = 0; c < 2; ++c)
    {
        for(size_t i = 0; i < frames; ++i)
        {
            const float x = in[c][i];
            const float y = x * 0.25f + state[c][0];
            state[c][0] = x * 0.5f + state[c][1];
            state[c][1] = (x - y) * 0.25f;
            out[c][i] = y;
        }
    }
}

int main()
{
    board.Init();
    board.StartAudio(Process);
    while(true)
        __WFI();
}
