#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;
volatile uint32_t fixedState[256];
volatile uint32_t DSY_SDRAM_BSS externalState[4096];
volatile uint32_t initialValue = 19;

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    volatile uint32_t scratch[512];
    for(size_t i = 0; i < 512; ++i)
        scratch[i] = initialValue + i;
    for(size_t i = 0; i < frames; ++i)
    {
        fixedState[i] = scratch[i];
        externalState[i] = fixedState[i];
        out[0][i] = in[0][i];
        out[1][i] = in[1][i];
    }
}

int main()
{
    board.Init();
    board.StartAudio(Process);
    while(true)
        __WFI();
}
