#include "daisy_seed.h"

using namespace daisy;

DaisySeed board;
Switch force, inhibit;
Encoder threshold;
GPIO indicator, heartbeat;
TimerHandle polling;
volatile uint32_t ticks = 0;

void Tick(void*)
{
    ++ticks;
}

int main()
{
    board.Init();
    force.Init(seed::D0);
    inhibit.Init(seed::D1);
    threshold.Init(seed::D2, seed::D3, seed::D4);
    indicator.Init(seed::D5, GPIO::Mode::OUTPUT);
    heartbeat.Init(seed::D6, GPIO::Mode::OUTPUT);

    AdcChannelConfig adc[2];
    adc[0].InitSingle(seed::A0);
    adc[1].InitSingle(seed::A1);
    board.adc.Init(adc, 2);
    board.adc.Start();

    TimerHandle::Config timer;
    timer.periph = TimerHandle::Config::Peripheral::TIM_5;
    timer.period = 199999;
    timer.enable_irq = true;
    polling.Init(timer);
    polling.SetCallback(Tick);
    polling.Start();

    uint32_t last = 0;
    int tenths = 5;
    while(true)
    {
        __WFI();
        const uint32_t now = ticks;
        if(now == last)
            continue;
        last = now;

        force.Debounce();
        inhibit.Debounce();
        threshold.Debounce();
        tenths += threshold.Increment();
        if(tenths < 1)
            tenths = 1;
        if(tenths > 9)
            tenths = 9;
        if(threshold.Pressed())
            tenths = 5;

        const float scaled = board.adc.GetFloat(0) * board.adc.GetFloat(1);
        const bool over = scaled > tenths * 0.1f;
        indicator.Write(!inhibit.Pressed() && (force.Pressed() || over));
        board.SetLed(force.Pressed());
        heartbeat.Write((now & 64u) != 0);
    }
}
