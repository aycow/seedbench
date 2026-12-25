#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
#ifdef HALF_GAIN
    constexpr float gain = 0.5f;
#else
    constexpr float gain = 1.f;
#endif
    for(size_t channel = 0; channel < 2; ++channel)
        for(size_t i = 0; i < frames; ++i)
            out[channel][i] = gain * in[channel][i];
}

int main()
{
    board.Init();
    board.StartAudio(Process);
    while(true)
        __WFI();
}
