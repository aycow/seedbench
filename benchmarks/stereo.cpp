#include "daisy_seed.h"

using namespace daisy;
DaisySeed board;

void Process(AudioHandle::InputBuffer in, AudioHandle::OutputBuffer out, size_t frames)
{
    for(size_t c = 0; c < 2; ++c)
        for(size_t i = 0; i < frames; ++i)
            out[c][i] = in[c][i];
}

int main()
{
    static_assert(AUDIO_RATE == 48000 || AUDIO_RATE == 96000);
    board.Init();
    using Rate = SaiHandle::Config::SampleRate;
    board.SetAudioSampleRate(AUDIO_RATE == 96000 ? Rate::SAI_96KHZ : Rate::SAI_48KHZ);
    board.SetAudioBlockSize(FRAMES);
    board.StartAudio(Process);
    while(true)
        __WFI();
}
