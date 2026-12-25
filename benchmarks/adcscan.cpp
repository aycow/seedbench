#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

constexpr Pin inputs[] = {seed::A0, seed::A1, seed::A2, seed::A3, seed::A4,
                          seed::A5, seed::A6, seed::A7, seed::A8, seed::A9,
                          seed::A10, seed::A11, seed::A12, seed::A13};
constexpr size_t channels = sizeof(inputs) / sizeof(inputs[0]);

// A repeating 14-step amplitude sequencer driven by the individual inputs.
void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    static size_t step = 0;
    for(size_t i = 0; i < frames; ++i)
    {
        float level = board.adc.GetFloat(step);
        out[0][i] = in[0][i] * level;
        out[1][i] = in[1][i] * level;
        step = (step + 1) % channels;
    }
}

int main()
{
    board.Init();
    AdcChannelConfig config[channels];
    for(size_t i = 0; i < channels; ++i)
        config[i].InitSingle(inputs[i]);
    board.adc.Init(config, channels);
    board.adc.Start();
    board.StartAudio(Process);
    while(true)
        __WFI();
}
