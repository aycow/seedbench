#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

// A cascade of first-order all-pass filters. The overload build deliberately
// exceeds the emulated block window to exercise loss detection.
#ifdef LONG_CASCADE
constexpr size_t stages = 512;
#else
constexpr size_t stages = 24;
#endif
float state[2][stages];

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    for(size_t c = 0; c < 2; ++c)
    {
        for(size_t i = 0; i < frames; ++i)
        {
            float sample = in[c][i];
            for(float& z : state[c])
            {
                const float y = z - 0.5f * sample;
                z = sample + 0.5f * y;
                sample = y;
            }
            out[c][i] = sample;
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
