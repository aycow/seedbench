// SPDX-License-Identifier: Apache-2.0
// Exercise the real mixer without opening any endpoint.
#include "device.cpp"
#include <cassert>
#include <cstdio>
int main() {
    Config config{};
    config.frames = 128;
    config.target = 768;
    auto dev = std::make_unique<Device>(config, L"", L"", Mix{1,1,0.25f,1,0});
    int previous = 0;
    auto block = [&](const char* name, float level, float dry, int wet, bool restart=false) {
        if (restart) dev->quiet();
        dev->mix.set(Mix{0,1,level,1,dry});
        int delta = 0;
        int16_t samples[960];
        for (int i=0; i<960; ++i) {
            dev->wet[i] = wet;
            dev->dry[i] = -5400;
        }
        assert(dev->protect(samples,480) == S_OK);
        for(int i=0;i<960;i+=2) {
            assert(samples[i] == samples[i+1]);
            assert(std::abs(samples[i])<=3276);
            delta=std::max(delta,std::abs(samples[i]-previous));
            previous=samples[i];
        }
        printf("%s peak adjacent change %d LSB\n",name,delta);
        assert(delta<=40);
    };
    block("start",.25f,0,7200,true);
    block("level",.45f,0,7200);
    block("blend",.45f,.8f,7200);
    block("fade to stop",0,.8f,7200);
    assert(!previous);
    block("new firmware",.38f,.8f,-4800,true);
    // Safety silence and buffer discard take precedence over fading a fault.
    printf("forced mute boundary %d LSB\n",std::abs(previous));
    previous=0;
    block("unmute",.4f,.8f,-4800,true);
    previous=0;
    block("stream recovery",.4f,.8f,-4800,true);
}
